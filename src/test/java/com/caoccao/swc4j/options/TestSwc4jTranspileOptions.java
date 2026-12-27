/*
 * Copyright (c) 2024-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.options;

import com.caoccao.javet.exceptions.JavetExecutionException;
import com.caoccao.javet.interop.V8Host;
import com.caoccao.javet.interop.V8Runtime;
import com.caoccao.swc4j.BaseTestSuite;
import com.caoccao.swc4j.comments.Swc4jComment;
import com.caoccao.swc4j.comments.Swc4jCommentKind;
import com.caoccao.swc4j.enums.Swc4jImportsNotUsedAsValues;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jModuleKind;
import com.caoccao.swc4j.enums.Swc4jParseMode;
import com.caoccao.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.outputs.Swc4jTranspileOutput;
import com.caoccao.swc4j.tokens.Swc4jToken;
import com.caoccao.swc4j.tokens.Swc4jTokenType;
import com.caoccao.swc4j.utils.SimpleMap;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import java.net.MalformedURLException;
import java.net.URI;
import java.net.URL;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;
import java.util.stream.IntStream;
import java.util.stream.Stream;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;


public class TestSwc4jTranspileOptions extends BaseTestSuite {
    private void assertCommonJsResults(List<List<String>> rows) throws Exception {
        assertCommonJsResults(new Swc4jTranspileOptions(), rows);
    }

    private void assertCommonJsResults(Swc4jTranspileOptions options, List<List<String>> rows) throws Exception {
        options.setMediaType(Swc4jMediaType.TypeScript).setModuleKind(Swc4jModuleKind.Cjs)
                .setSourceMap(Swc4jSourceMapOption.None);
        for (var row : rows) {
            String js = swc4j.transpile(row.get(0), options).getCode();
            try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
                runtime.getGlobalObject().set("Record", 42);
                String result = runtime.getExecutor("const exports = {}, module = { exports }; " + js
                        + "\nJSON.stringify(module.exports)").executeString();
                assertThat(result).as(js).isEqualTo(row.get(1));
                if (row.size() == 3) {
                    assertThat(runtime.getExecutor("module.exports === exports").executeBoolean()).as(js)
                            .isEqualTo(Boolean.parseBoolean(row.get(2)));
                }
            }
        }
    }

    private void assertDecoratorResults(Swc4jTranspileOptions options, Map<String, String> codes) throws Exception {
        options.setSourceMap(Swc4jSourceMapOption.None);
        String prefix = "const log = [], l = (text, value = text) => { log.push(String(text)); return value; }; const d = () => {}; "
                + "const attempt = f => { try { return f(); } catch (e) { return e.name; } }; "
                + "const drain = (i, value) => { let r; do { r = i.next(value); } while (!r.done); return r.value; };\n";
        for (var entry : codes.entrySet()) {
            String js = swc4j.transpile(prefix + entry.getKey(), options).getCode();
            try (V8Runtime v8Runtime = V8Host.getV8Instance().createV8Runtime()) {
                v8Runtime.getGlobalObject().set("code", js);
                v8Runtime.getExecutor("globalThis.result = (0, eval)(code);").executeVoid();
                v8Runtime.await();
                String result = v8Runtime.getExecutor("JSON.stringify([result]).replace(/[\"\\[\\] ]/g, '')").executeString();
                assertThat(result).as(js).isEqualTo(entry.getValue());
            }
        }
    }

    private void assertEcmaDecoratorResults(Map<String, String> codes) throws Exception {
        assertDecoratorResults(new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.JavaScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.Ecma()), codes);
    }

    @Test
    public void testAliasesWithLibraryTypesAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setModuleKind(Swc4jModuleKind.Cjs).setSourceMap(Swc4jSourceMapOption.None);
        for (boolean scopeAnalysis : List.of(false, true)) {
            for (var row : List.of(
                    List.of("'Date' extends keyof typeof globalThis", "42"),
                    List.of("['unit'] extends Parameters<typeof Intl.supportedValuesOf>", "42"),
                    List.of("[string] extends Parameters<typeof globalThis.Intl.supportedValuesOf>", "{}"),
                    List.of("((number | undefined) & {}) & {} extends object", "42"),
                    List.of("typeof D extends NewableFunction", "42"),
                    List.of("typeof D extends () => string", "{}"),
                    List.of("number[][never] extends never", "{}"))) {
                String source = "class D extends Date {} const k: " + row.get(0) + " ? 'x' : string = 'x'; "
                        + "class F { static [k]() { return 42 } } namespace F { export interface x {} } import V = F.x; export = V;";
                String js = swc4j.transpile(source, options.setScopeAnalysis(scopeAnalysis)).getCode();
                try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
                    String result = runtime.getExecutor("const exports = {}, module = { exports }; " + js
                            + "\nJSON.stringify(typeof module.exports === 'function' ? module.exports() : module.exports)")
                            .executeString();
                    assertThat(result).as(js).isEqualTo(row.get(1));
                }
            }
        }
    }

    @Test
    public void testAliasesWithUnknownNamesAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setModuleKind(Swc4jModuleKind.Cjs).setSourceMap(Swc4jSourceMapOption.None);
        String nested = "namespace A { export class F { static [m.k] = 1 } export namespace F { export interface x {} } } "
                + "const F = A.F; let count = 0; "
                + "Object.defineProperty(A, 'F', { get() { if (++count > 1) throw Error('twice'); return F } }); ";
        String types = "namespace F { export interface x {} export interface name {} export interface length {} } ";
        String empty = "class F { static [m.k] = undefined } " + types;
        String frozen = "class F { static [m.k] = 5 } Object.freeze(F); " + types;
        String method = "class F { constructor(a: any, b = 1) {} static [m.k]() {} } " + types;
        String pollution = "Object.defineProperty(Object.prototype, 'get', { get() { throw Error('inherited') } }); ";
        String proxy = "class F { static [m.k] = 42 } namespace F { export interface x {} } (F as any) = new Proxy(F, { "
                + "getOwnPropertyDescriptor(t, p) { (F as any) = class { static x = 77 }; "
                + "return Reflect.getOwnPropertyDescriptor(t, p) } }); ";
        String ambient = "declare class F { static [m.k]: number } namespace F { export interface x {} } ";
        String chain = "class F { static [m.k] = undefined } namespace F { export interface x {} } "
                + "namespace N { export import V = F.x; export import W = V } export = Object.keys(N).join();";
        // Each row has the name of the member, the code, and either the new value or the names of the exports.
        for (List<String> row : List.of(
                // The object is read once, whether it has the property or not.
                List.of("x", nested + "import V = A.F.x; export = V;", "value 1"),
                List.of("z", nested + "import V = A.F.x; export = V;", "exports "),
                List.of("x", nested + "namespace N { export import V = A.F.x } export = N;", "value [object Object]"),
                // The property counts, not its value.
                List.of("x", empty + "import V = F.x; export = V;", "value undefined"),
                List.of("z", empty + "import V = F.x; export = V;", "exports "),
                List.of("x", empty + "export import V = F.x;", "exports V"),
                List.of("z", empty + "export import V = F.x;", "exports "),
                List.of("z", empty + "namespace N { export import V = F.x } import W = N.V; export = W;", "exports "),
                List.of("x", empty + "namespace N { export import V = F.x } export import W = N.V;", "exports W"),
                // Each function has a name and a length of its own.
                List.of("name", frozen + "import V = F.name; export = V;", "value 5"),
                List.of("length", frozen + "import V = F.length; export = V;", "value 5"),
                List.of("z", method + "import V = F.name; export = V;", "exports "),
                List.of("z", method + "import V = F.length; export = V;", "exports "),
                List.of("z", method + pollution + "import V = F.name; export = V;", "exports "),
                // Looking for the property can replace the class.
                List.of("x", proxy + "import V = F.x; export = V;", "value 42"),
                // An alias of an alias only exists if the first one does.
                List.of("x", chain, "value V,W"),
                List.of("z", chain, "value "),
                List.of("z", "class F { static [m.k] = 1 } namespace F { export interface x {} } import V = F.x; "
                        + "namespace N { export import W = V; export const own = Object.hasOwn(N, 'W') } export = N.own;", "value false"),
                // The class is only declared, or comes later.
                List.of("x", ambient + "import V = F.x; export = V;", "exports "),
                List.of("z", "import V = F.x; class F { static [m.k] = 1 } namespace F { export interface x {} } export = V;",
                        "exports "))) {
            for (boolean scopeAnalysis : List.of(false, true)) {
                String js = swc4j.transpile("import m = require('./m'); " + row.get(1),
                        options.setScopeAnalysis(scopeAnalysis)).getCode();
                try (V8Runtime v8Runtime = V8Host.getV8Instance().createV8Runtime()) {
                    String result = v8Runtime.getExecutor("const exports = {}, module = { exports };"
                            + "(function(exports, module, require) {" + js + "\n})(exports, module, () => ({ k: '"
                            + row.get(0) + "' }));"
                            + "module.exports === exports ? 'exports ' + Object.keys(exports) : 'value ' + module.exports")
                            .executeString();
                    assertThat(result).as(js).isEqualTo(row.get(2));
                }
            }
        }
    }

    @Test
    public void testChangedObjectsWithEcmaDecorators() throws Exception {
        String bases = "class B { static x = 1; } class D { static x = 2; } ";
        assertEcmaDecoratorResults(SimpleMap.of(
                // A static member cannot have this key. The class fails where it is, before any decorator runs.
                "const e = () => l('d'); try { class C { @e static [Symbol.iterator]() {} static ['prototype']() {} [l('k')]() {} } } catch (e) { l(e.name); } log;",
                "TypeError",
                "const e = () => l('d'); try { @e class C { static ['prototype'] = l('v'); [l('k')]() {} } } catch (e) { l(e.name); } log;",
                "TypeError",
                "try { @d class C { static [(l('a'), `prototype`)] = l('v'); static [l('b')] = 1; } } catch (e) { l(e.name); } log;",
                "a,TypeError",
                "class C { @d static [Symbol.iterator]() {} ['prototype']() { return 1; } @d ['prototype2'] = 2; } [C.prototype.prototype(), new C().prototype2];",
                "1,2",
                // Each reference to `super` finds the base class of its time.
                bases + "@d class C extends B { static y = super.x; static z = Object.setPrototypeOf(C, D) && super.x; } [C.y, C.z];",
                "1,2",
                bases + "@d class C extends B { static f = () => super.x; } const f = C.f; Object.setPrototypeOf(C, D); [f.name, f()];",
                "f,2",
                // An `eval()` next to it changes nothing.
                "class B { static f(...a) { return [this.n, ...a]; } static get g() { return this.n; } } "
                        + "@d class C extends B { static n = 1; static y = [eval('2'), ...super.f(3, ...[4]), super.f?.(5)[1], super.g, super['f']`6`[1][0], super.z = 7, this.z]; } C.y;",
                "2,1,3,4,5,1,6,7,7",
                // Other code can change symbols.
                "Symbol.prototype.constructor = undefined; class C { @d m() { return 1; } [Symbol.iterator]() { return 2; } @d #p() { return 3; } q() { return this.#p(); } } "
                        + "[new C().m(), new C()[Symbol.iterator](), new C().q()];",
                "1,2,3",
                "Object.defineProperty(Symbol.prototype, 'description', { get() { throw 1; } }); "
                        + "class C { @d m() {} [Symbol.iterator]() {} get [Symbol('')]() {} static x = { [Symbol('a')]: @d class {} }; } "
                        + "const o = C.prototype; [o[Symbol.iterator].name, C.x[Object.getOwnPropertySymbols(C.x)[0]].name, "
                        + "Object.getOwnPropertyDescriptor(o, Object.getOwnPropertySymbols(o)[1]).get.name];",
                "Symbol.iterator,a,get",
                // The temporary key of a method is not the one of another one.
                "const k = '_method', j = '_method1'; class C { @d #a() { return 1; } [k]() { return 2; } @d [j]() { return 3; } _method2() { return 4; } b() { return this.#a(); } } "
                        + "const o = new C(); [o.b(), o._method(), o._method1(), o._method2(), Object.getOwnPropertyNames(C.prototype)];",
                "1,2,3,4,constructor,_method,_method1,_method2,b",
                "const k = '_host'; class C { static [k]() { return 1; } @(this, d) x = 2; } [C._host(), new C().x, Object.getOwnPropertyNames(C)];",
                "1,2,length,name,prototype,_host",
                // An `eval()` finds none of the generated names.
                "class C { @d x = 42; m() { eval(`\\x5finit_x.push(() => 0)`); } } attempt(() => new C().m()); new C().x;",
                "42",
                "class C { @d x = 42; m() { eval('\\\\u005finit_x.push(() => 0)'); } } attempt(() => new C().m()); new C().x;",
                "42",
                "class C { @d x = 42; m() { return eval('this.#_init'); } } attempt(() => new C().m());",
                "SyntaxError",
                "class C { @d accessor x = 42; #y = 1; m() { return eval('this.#y'); } n() { return eval('this.#_x'); } } [new C().m(), attempt(() => new C().n())];",
                "1,SyntaxError"));
    }

    @Test
    public void testClassEvaluationWithEcmaDecorators() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.JavaScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.Ecma()).setSourceMap(Swc4jSourceMapOption.None);
        String prefix = "const log = [], l = (text, value = text) => { log.push(text); return value; }; "
                + "const d = (value, context) => { log.push('@' + String(context.name)); }, e = text => l(text, d); "
                + "const key = text => ({ toString() { return l('to ' + text, text); } });\n";
        // Without decorators, the output behaves like the source, even if another class has some.
        for (String code : List.of(
                "const make = key => class { [key.toUpperCase()]() {} }; make('x').prototype.X.name;",
                "class C { inner = class { [this.value()]() {} }; value() { return 'x'; } } Object.getOwnPropertyNames(new C().inner.prototype);",
                "let count = 0; const C = false && class { [++count]() {} }; count;",
                "let count = 0; const f = (C = class { [++count]() {} }) => count; [f(1), f(), f()];",
                "class C extends l('base', Object) { [l('key')]() {} } log;",
                "let x = 0; class C { [x]() {} [++x]() {} } Object.getOwnPropertyNames(C.prototype);",
                "class C { [key('a')]() {} static [key('b')] = 1; [key('c')] = 1; } new C(); log;",
                "class A { #x; test() { class B { #x; [(#x in this) ? 'yes' : 'no']() {} } return 'yes' in B.prototype; } } new A().test();",
                "class C { #p; [(#p in {}) ? 'yes' : 'no']() {} } 'no' in C.prototype;",
                "let name; try { const D = class X { [typeof X]() {} }; } catch (e) { name = e.name; } name;",
                "let name; try { const D = class X extends (typeof X, Object) {}; } catch (e) { name = e.name; } name;",
                "var X = 1, get, set, name; const D = class X extends (get = function () { return X; }, "
                        + "set = function () { X = null; }, Object) {}; try { set(); } catch (e) { name = e.name; } [get() === D, name];",
                "let result; (() => async k => class { [await k]() {} })()('x').then(C => { result = C; }); typeof result;")) {
            for (String other : List.of("", "class Other { @d m() {} accessor a = 1; } log.length = 0;\n")) {
                String js = swc4j.transpile(prefix + other + code, options).getCode();
                try (V8Runtime source = V8Host.getV8Instance().createV8Runtime();
                     V8Runtime output = V8Host.getV8Instance().createV8Runtime()) {
                    assertThat(output.getExecutor(js).executeObject().toString()).as(js)
                            .isEqualTo(source.getExecutor(prefix + code).executeObject().toString());
                }
            }
        }
        Map<String, String> codes = SimpleMap.of(
                // The base class comes first, and then the decorators and the key of each member.
                "@e('class') class C extends l('base', Object) { @e('1') a() {} @e('2') [key('b')]() {} [l('c')]() {} @e('3') #p; }",
                "class,base,1,2,to b,c,3,@a,@b,@#p,@C",
                "@d class C { @e('1') static [key('a')] = 1; @e('2') static #p = 1; [l('b')]() {} static c = l('c'); }",
                "1,to a,2,b,@a,@#p,@C,c",
                // Without a public member, the evaluation leaves no trace.
                "class C { @e('1') #p; } l(Object.getOwnPropertyNames(C).join());",
                "1,@#p,length,name,prototype",
                "class C { accessor [key('a')] = 1; } const c = new C(); c.a = 2; l(String(c.a));",
                "to a,2",
                // A class that the program does not reach evaluates nothing.
                "const C = false && @e('no') class { @e('no') [l('no')]() {} }; l('end');",
                "end",
                // Each evaluation has its own decorators.
                "const add = text => (_, c) => c.addInitializer(() => l(text)); "
                        + "const make = text => class { @(add(text)) m() {} }; const A = make('a'), B = make('b'); new A(); new B(); new A();",
                "a,b,a",
                "const add = text => (_, c) => c.addInitializer(() => l(text)); const all = []; "
                        + "for (const text of ['a', 'b']) { class C { @(add(text)) m() {} } all.push(C); } all.forEach(C => new C());",
                "a,b",
                "class A { value = 'x'; inner = class { @(e(this.value)) [this.value]() {} }; } l(new A().inner.name);",
                "x,@x,inner",
                // Names stay, and a class sees its own name.
                "const X = @d class { @d static a = () => 1; b = () => 1; @d c() {} }; l(X.name); l(new X().b.name);",
                "@c,@a,@X,X,b",
                "let f; const X = @d class Y { [(f = () => Y, 'a')]() {} }; l(String(f() === X));",
                "@Y,true",
                "@d class C { static inner = @d class { @d m() {} }; } l(C.inner.name);",
                "@C,@m,@inner,inner");
        for (var entry : codes.entrySet()) {
            String js = swc4j.transpile(prefix + entry.getKey(), options).getCode();
            try (V8Runtime v8Runtime = V8Host.getV8Instance().createV8Runtime()) {
                assertThat(v8Runtime.getExecutor(js + "\nlog.join()").executeString()).as(js).isEqualTo(entry.getValue());
            }
        }
    }

    @Test
    public void testAnonymousAssignmentNames() throws Exception {
        assertCommonJsResults(List.of(
                List.of("let X:any; (X)=(()=>1); const first=X.name; (X as any)=function(){}; export = [first,X.name]", "[\"\",\"X\"]"),
                List.of("let X:any; [(X)=()=>0]=[]; const first=X.name; ({a:(X as any)=class {}}={}); export = [first,X.name]", "[\"\",\"X\"]"),
                List.of("let X:any; for ([(X)=function*(){}] of [[]]) {} export = X.name", "\"\""),
                List.of("let X:any; function f(x=((X)??=function*(){})){return x.name} export = f()", "\"\"")));
    }

    @Test
    public void testAnonymousDecoratedClassNames() throws Exception {
        String prefix = "let seen = ''; function d(v:any,c:ClassDecoratorContext){seen=c.name?.toUpperCase() ?? 'missing'} ";
        assertCommonJsResults(new Swc4jTranspileOptions().setDecorators(Swc4jDecoratorsTranspileOption.Ecma()), List.of(
                List.of(prefix + "const k=Symbol('tag'); let n=0; const o={[(++n,k)]:@d class {}}; export=[seen,o[k].name,n]", "[\"[TAG]\",\"[tag]\",1]"),
                List.of(prefix + "const k=Symbol(''); class C { static [k]=@d class {} } export=[seen,C[k].name]", "[\"\",\"\"]"),
                List.of(prefix + "const k=Symbol(); class C { [k]=@d class {} } const x=new C(); export=[seen,x[k].name]", "[\"\",\"\"]"),
                List.of(prefix + "const k=Symbol('tag'); let same=false; function m(v:any,c:any){same=c.name===k} const o={[k]:@d class { @m [k](){} }}; export=[seen,same]", "[\"[TAG]\",true]"),
                List.of(prefix + "let X:any; X=@d class {}; export=[seen,X.name]", "[\"X\",\"X\"]"),
                List.of(prefix + "let X:any; (X)=@d class {}; export=[seen,X.name]", "[\"\",\"\"]"),
                List.of(prefix + "let X:any; X! ??= @d class {}; export=[seen,X.name]", "[\"\",\"\"]"),
                List.of(prefix + "let X:any; (X as any) ||= @d class {}; export=[seen,X.name]", "[\"\",\"\"]"),
                List.of("let X:any=1; function m(){} (X) &&= class { @m f(){} }; export=X.name", "\"\"")));
    }

    @Test
    public void testCommonJsAliasResolutionAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setModuleKind(Swc4jModuleKind.Cjs).setSourceMap(Swc4jSourceMapOption.None);
        for (var row : List.of(
                List.of("declare global { class X {} }; namespace global { export type X = string }; import V = global.X; export = V", "{}"),
                List.of("declare global { var X: number }; namespace global { export const y=1; export interface X {} }; import V = global.X; export = V", "{}"),
                List.of("declare global { interface X {} }; export = X", "{}"),
                List.of("declare global { namespace X { export type a=string } }; import V = X.a; export = V", "{}"),
                List.of("declare global { namespace X { export type a=string } }; export import V = X.a", "{}"),
                List.of("export = Record", "{}"),
                List.of("import V = globalThis.Record; export = V", "{}"),
                List.of("import G=globalThis; import H=G; import V=H.Record; export=V", "{}"),
                List.of("import V=globalThis.Intl.CollatorOptions; export=V", "{}"),
                List.of("declare global {namespace N {type T=string}} export import V=globalThis.N.T", "{}"),
                List.of("namespace Intl {export const CollatorOptions=42} import G=Intl; import V=G.CollatorOptions; export=V", "42"),
                List.of("declare const enum E { A=42 }; export = E", "{}"),
                List.of("declare const enum E { A=42 }; import V=E; export=V.A", "42"),
                List.of("declare namespace N {const enum E { A=42 }}; import V=N.E; export=V.A", "42"),
                List.of("namespace N {export const enum E {A=42}}; import V=N.E; export=V", "{}"),
                List.of("const enum E {A=42}; export = E", "{}"),
                List.of("import V = Intl.DateTimeFormatOptions; export = V", "{}"),
                List.of("const Record = 42; export = Record", "42"),
                List.of("declare const enum E { A=40, B, C }; import V=E; import W=V; export=W.C", "42"),
                List.of("enum E { A=42 }; export = E.A", "42"))) {
            String js = swc4j.transpile(row.get(0), options).getCode();
            try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
                String result = runtime.getExecutor("const exports = {}, module = { exports }; "
                        + "Object.defineProperty(globalThis, 'Record', {get() {throw Error('type read')}}); "
                        + js + "\nJSON.stringify(module.exports)").executeString();
                assertThat(result).as(js).isEqualTo(row.get(1));
            }
        }
    }

    @Test
    public void testCommonJsConstantEnumsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("const enum E{A='use strict'} function f(x=42){E.A;return x} export=f()", "42"),
                List.of("const enum E{A='foo'} function f(...x:number[]){E.A;'use strict';return x[0]} export=f(42)", "42"),
                List.of("const enum E{A='use strict'} function f({x}:{x:number}){E.A;return x} export=f({x:42})", "42"),
                List.of("namespace N {export const enum E{A=42}} import V=N.E; export=[V.A,V?.A,V?.['A']]", "[42,42,42]"),
                List.of("namespace N {export const enum E{A=42} export const live=1} export=[N['E'].A,N[`E`]?.A,N.live]", "[42,42,1]"),
                List.of("declare const enum E {A='abc'} export=E?.A.toUpperCase()", "\"ABC\""),
                List.of("const enum E{A=42} export=E[`\\u0041`]", "42"),
                List.of("declare const enum E{A='\\ud800'} import V=E.A; export=[V.length,V.charCodeAt(0)]", "[1,55296]"),
                List.of("declare const enum E{A=42} import V=E.A; const enum Z{A=V+1} export=Z.A", "43"),
                List.of("const enum E{A=-0,B=0/-1} export=[Object.is(E.A,-0),Object.is(E.B,-0),Object.is(-0,-0)]", "[false,false,true]"),
                List.of("namespace N {export const enum E{A=42}} export=N", "{}", "true"),
                List.of("const enum E{A=42} namespace N {export import V=E} export import W=N", "{\"W\":{}}"),
                List.of("const enum E{A=42} namespace N {export import V=E} export=N", "{}", "false"),
                List.of("declare global {namespace N {const enum E{A=42}}} namespace N{export type X=string} export=[N.E.A,N?.E.A]", "[42,42]"),
                List.of("declare global {namespace N {const enum E{A=42}}} const N={E:{A:7}}; export=N.E.A", "7"),
                List.of("const enum E{A=42} function f(){const enum E{A=-0} return Object.is(E.A,-0)} export=[E.A,f(),Object.is(-0,-0)]", "[42,false,true]"),
                List.of("namespace N{export const k=40} import v=N.k; const enum E{A=v,B=E?.A+2} export=E.B", "42"),
                List.of("const key='E'; namespace N {export const enum E {A=42}} export=N[key]?.A", "42"),
                List.of("let i=0; function key():'E'{i++;return 'E'} namespace N{export const enum E{A=42}} export=[N[key()].A,i]", "[42,0]"),
                List.of("namespace K{export const k='E'} namespace N{export const enum E{A=42}} export=N?.[K.k]?.A", "42"),
                List.of("namespace N {export const enum E {A=42}} function f(){const k='E' as const; return N[k].A} export=f()", "42"),
                List.of("namespace N {export const enum E {A='abc'}} export=N.E.A.length", "3"),
                List.of("let i=0; namespace N{export const E={A:42}} const enum K{A=1} export=[N[(++i,'E')].A,i,K.A]", "[42,1,1]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} let k:'E'|'F'='E'; const x=N[k].A; k='F'; export=[x,N[k].A]", "[42,7]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} function f(k:'E'|'F'){return k==='E'?N[k].A:N[k].A+1} export=[f('E'),f('F')]", "[42,8]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} function f(k:'E'|'F'){switch(k){case 'E':return N[k].A;default:return N[k].A}} export=[f('E'),f('F')]", "[42,7]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} function f(k:'E',b=true){if(b)throw Error('unexpected');return k} export=N[f('E')].A", "42"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} function f<T extends 'E'>(k:T){return N[k].A} export=f('E')", "42"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} const a=['E'] as const; const f=()=>a[0]; export=N[f()].A", "42"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} type R=Promise<'E'> extends Promise<infer V>?V:never; function key():R{throw Error('unexpected')} export=N[key()].A", "42"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} type R=((x:'F')=>string) extends (...args:infer V)=>string?V:never; function key():R{throw Error('unexpected')} export=N[key()[0]].A", "7"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} type R='preE' extends `pre${infer V}`?V:never; function key():R{throw Error('unexpected')} export=N[key()].A", "42"),
                List.of("namespace N {export const enum E{A=42} export const F={get A(){throw Error('unexpected')}}} const key='F' as 'E'; export=[N[key].A,N[key!].A]", "[42,42]"),
                List.of("declare global {namespace N {const enum E{A=42}}} import G=globalThis; export=[globalThis.globalThis.N.E.A,G.globalThis.N['E'].A]", "[42,42]"),
                List.of("const enum Unused {A} const a=[0]; export=a[a[a[a[a[a[a[a[a[a[a[a[a[a[a[a[0]]]]]]]]]]]]]]]]", "0"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} class C{#n=N; f(){return this.#n.E.A} static g(o:C){return o.#n.F.A}} export=[new C().f(),C.g(new C())]", "[42,7]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} class B{get n(){return N} static m(){return N}} class C extends B{f(){return super.n.E.A} static g(){return super.m().F.A}} export=[new C().f(),C.g()]", "[42,7]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} const load=()=>N; const o:{load?():typeof N}={}; export=[load?.().E.A,o.load?.()?.E.A]", "[42,42]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} const o={n:N,f(){return this.n.E.A},get v(){return this.n.F.A}}; export=[o.f(),o.v]", "[42,7]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} class C{n; static m; constructor(){this.n=N} static{this.m=N} f(){return this.n.E.A} static g(){return C.m.F.A}} export=[new C().f(),C.g()]", "[42,7]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} const l=[]; l.push(N); export=l[0].E.A", "42"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} function f(k:'E'|'F'[]){return Array.isArray(k)?0:N[k].A} export=[f('E'),f(['F'])]", "[42,0]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} type U={t:1,k:'E'}|{t:2,k:'F'}; function f({t,k}:U){return t===1?N[k].A:N[k].A} export=[f({t:1,k:'E'}),f({t:2,k:'F'})]", "[42,7]"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} const o=Object.fromEntries([['n',N]]); export=o.n.E.A", "42"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} class C{n=N; static make<T>(this:new()=>T){return new this()}} export=C.make().n.F.A", "7"),
                List.of("namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} const o:any={n:{E:{A:1}}}; export=o.n.E.A", "1"),
                List.of("declare const enum E{A=42} namespace N {export import V=E} const x=N.V.A", "{}"),
                List.of("declare global {namespace N {const enum E{A=42}}} import V=globalThis.N.E; export=[globalThis.N.E.A,V.A]", "[42,42]"),
                List.of("const globalThis={N:{E:{A:7}}}; declare global {namespace N {const enum E{A=42}}} export=globalThis.N.E.A", "7"),
                List.of("declare global {var Record:number} import V=globalThis.Record; export=V", "42"),
                List.of("declare global {var Record:number} export import V=globalThis.Record", "{\"V\":42}"),
                List.of("namespace N {export const enum E {A = 42}} const z = Object.fromEntries([['E', {A: 7}]]); const v = z.E.A; export = typeof N", "\"undefined\""),
                List.of("namespace N {export const v = 1;} Object.freeze(N); namespace N {export const enum E {A = 42}} const z = Object.fromEntries([['E', {A: 7}]]); export = z.E.A", "7"),
                List.of("namespace N {export const enum F {X = 41} export const enum E {A = F.X + 1} export const v = 1;} const z = Object.fromEntries([['E', {A: 7}]]); export = z.E.A", "7"),
                List.of("namespace N {export const enum F {X = 41} export const enum E {A = F.X + 1} export const v = 1;} const o = Object.fromEntries([['n', N]]); export = o.n.E.A", "42"),
                List.of("namespace N {export const enum E {X = 41} export const enum E {A = X + 1} export const v = 1;} const o = Object.fromEntries([['n', N]]); export = o.n.E.A", "42"),
                List.of("namespace N {export const enum E {X = 41} export const enum E {A = E.X + 1} export const v = 1;} const o = Object.fromEntries([['n', N]]); export = o.n.E.A", "42"),
                List.of("namespace N {export const enum E {A = 42} export import Alias = E; export const v = 1;} const o = Object.fromEntries([['n', N]]); export = o.n.Alias.A", "42"),
                List.of("namespace N {export const enum E {A = 42} export const v = 1;} namespace M {export import Alias = N.E; export const v = 2;} const o = Object.fromEntries([['n', M]]); export = o.n.Alias.A", "42"),
                List.of("namespace N {export declare const enum E {A = 42} export const v = 1;} const o = Object.fromEntries([['n', N]]); export = o.n.E.A", "42"),
                List.of("namespace N {export const v = 1;} namespace N {export declare const enum E {A = 42}} const o = Object.fromEntries([['n', N]]); export = o.n.E.A", "42")));
    }

    @Test
    public void testCommonJsConstantEnumsOfCallsAtRuntime() throws Exception {
        String prefix = "namespace N {export const enum E {A = 42} export const enum G {A = 7}} ";
        assertCommonJsResults(Stream.of(
                "export = N[Object.fromEntries([['k', 'E' as const]]).k].A",
                "export = N[Object.fromEntries<'E'>([['k', 'E']]).k].A",
                "function g<T>(v: unknown): v is T {return v === 'E';} function f(k: 'E' | 'G') {if (!g<'E'>(k)) {throw 1;} return N[k].A;} export = f('E')",
                "function is<T = 'G'>(x: unknown): x is T {return x === 'E';} const a: ('E' | 'G')[] = ['E']; export = N[a.find((x) => is<'E'>(x))!].A",
                "function g<T>(v: unknown, key: T): asserts v is T {if (v !== key) {throw 1;}} function f(k: 'E' | 'G') {g(k, 'E' as const); return N[k].A;} export = f('E')",
                "function g<T>(v: unknown): asserts v is T {if (v !== 'E') {throw 1;}} function f(k: 'E' | 'G') {g<'E'>(k); return N[k].A;} export = f('E')",
                "function g(): 'G'; function g<T>(): T; function g() {return 'E';} export = N[g<'E'>()].A",
                "function g<T extends string>(): 'G'; function g<T extends number>(): 'E'; function g() {return 'E';} export = N[g<1>()].A",
                "class C {x = 2 as const; g(this: {x: 1;}): 'G'; g(this: {x: 2;}): 'E'; g() {return 'E';}} export = N[new C().g()].A",
                "function g(this: Date): 'G'; function g(this: void): 'E'; function g() {return 'E';} export = N[g()].A",
                "function g<T>(this: {k: T;}): T {return this.k;} const o = {k: 'E' as const, g}; export = N[o.g()].A",
                "class X {k = 'E' as const; g<T = 'G'>(this: {k: T;}) {return this.k;}} export = N[new X().g()].A",
                "function g(a: {a: 1;}): 'G'; function g(a: {a: 1; b: 2;}): 'E'; function g(a: any) {return 'E';} export = N[g({a: 1, b: 2})].A",
                "function g(a: {x: 1;}): 'G'; function g(a: {x: 1; y?: 2;}): 'E'; function g(a: any) {return 'E';} export = N[g({x: 1, y: 2} as const)].A",
                "function g<T>(v: T): T {return v;} const b = true as boolean; const h = b ? g : <U>(u: U) => u; export = N[h<'E'>('E')].A",
                "function g<T>(v: T): T {return v;} const b = true as boolean; const h = b ? g : <U>(u: U) => u; export = N[h('E')].A",
                "function g(v: string): 'E'; function g(v: number): 'G'; function g(v: any) {return 'E';} const a = ['k'] as const; export = N[g(...a)].A",
                "function g(v: 1): 'E'; function g(v: 2): 'G'; function g(v: number) {return 'E';} export = N[g(1 as any)].A",
                "function g(a: string): 'G'; function g(a: any): 'E'; function g(a: any) {return 'E';} export = N[g('a' as any)].A",
                "function g(x: (v: string) => 'a'): 'G'; function g(x: (v: string) => string): 'E'; function g(x: any) {return 'E';} export = N[g((v) => v)].A",
                "function g(x: number): 'E' {return 'E';} export = N[g.call(null, 1)].A",
                "function die(): never | never {throw 1;} function f(k: 'E' | 'G') {if (k === 'G') {die();} return N[k].A;} export = f('E')",
                "function die(): never {throw 1;} function f(k: 'E' | 'G') {if (k === 'G') {die?.();} return N[k].A;} export = f('E')",
                "class C {die(): never {throw 1;}} const c: C = new C(); function f(k: 'E' | 'G') {if (k === 'G') {c?.die();} return N[k].A;} export = f('E')",
                "class X {readonly k: 'E' | 'G' = 'E'; f() {const ok = this.k === 'E'; if (ok) {return N[this.k].A;} return 0;}} export = new X().f()",
                "class X {readonly k: 'E' | 'G' = 'E'; f() {const ok = this.k !== 'G'; if (ok) {return N[this.k].A;} return 0;}} export = new X().f()",
                "class Base {#k = 'G' as const;} class X extends Base {#k = 'E' as const; f() {return N[this.#k].A;}} export = new X().f()",
                "class Base {#key() {return 'G' as const;}} class Reader extends Base {#key() {return 'E' as const;} f() {return N[this.#key()].A;}} export = new Reader().f()",
                "const a: ('E' | 'G')[] = ['E']; if (!a.every((x) => x === 'E')) {throw 0;} export = N[a[0]].A",
                "const a: ('E' | 'G')[] = ['E']; if (!a.every((x): x is 'E' => x === 'E')) {throw 0;} export = N[a[0]].A",
                "const a = ['E'] as const; export = N[a.entries().next().value![1]].A",
                "const a: 'E'[] = ['E']; export = N[a.values().next().value!].A",
                "const s = {k: 'E' as const}; export = N[Object.entries<'E'>(s)[0][1]].A",
                "const s = {k: 'E' as const}; export = N[Object.getOwnPropertyDescriptors(s).k.value!].A",
                "function g(x: number): 'E' {return 'E';} export = N[Reflect.apply(g, null, [1])].A",
                "function id<T>(v: Readonly<T>) {return v;} export = N[id({k: 'E'} as const).k].A",
                "function id<T extends {k: 'E' | 'G';}>(v: Partial<T>): T['k'] {return v.k!;} export = N[id({k: 'E'})].A",
                "function id<T>(v: T & string) {return v;} export = N[id('E')].A",
                "function id<T>(v: T & string): T {return v;} export = N[id('E' as const)].A",
                "class C {k = 'E' as const; self() {return this;}} export = N[new C().self().k].A",
                "class C {k = 'E' as const; wrap() {return {self: this};}} export = N[new C().wrap().self.k].A")
                .map(code -> List.of(prefix + code, "42")).toList());
    }

    @Test
    public void testCommonJsConstantEnumsOfChangedBuiltInsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } const s=N; WeakMap.prototype.get=function(){throw Error()}; function read(o:Box){return o.get?.().E.A} export=read({n:{E:{A:9}},get(){return this.n}})", "9"),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } const s=N; Reflect.apply=()=>{throw Error()}; function read(o:Box){return o.get?.().E.A} export=read({n:{E:{A:9}},get(){return this.n}})", "9"),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } const s=N; Object.defineProperty(Reflect,\"apply\",{value:0}); function read(o:Box){return o.get?.().E.A} export=read({n:{E:{A:9}},get(){return this.n}})", "9"),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } const s=N; WeakMap.prototype.set=function(){throw Error()}; function read(o:Box){return o.get?.().E.A} export=read({n:{E:{A:9}},get(){return this.n}})", "9")));
    }

    @Test
    public void testCommonJsConstantEnumsOfComparedTypesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const k: NoInfer<\"E\">; export = N[k].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function choose<T extends \"E\" | \"G\">(k: T, backup: NoInfer<T>): T; export = N[choose(\"E\", \"E\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } export = N[([\"E\"] as const).flat(0)[0]].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } export = N[([[[\"E\"]]] as const).flat(2)[0]].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } function make<T>(x: T) { return (a = x) => a } export = N[make(\"E\" as const)()].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } function make<T>(x: T) { return (a = x) => x } export = N[make(\"E\" as const)()].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A<in out T> { x: T } export = N[null! as (A<1> extends A<number> ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A<in T> { f(x: T): void } export = N[null! as (A<1> extends A<number> ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A<T> { x: T extends string ? 1 : 2 } export = N[null! as (A<1> extends A<2> ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A<T> { x: keyof T } export = N[null! as (A<1> extends A<2> ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } class A<T> { get() { return null! as T } } class B<T> { get() { return null! as T } } export = N[null! as (A<A<A<1>>> extends B<B<B<2>>> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } class A<T> { get() { return null! as T } } class B<T> { get() { return null! as T } } export = N[null! as (A<A<A<A<1>>>> extends B<B<B<B<2>>>> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f(p: \"no\"): \"G\"; declare function f(...p: [...unknown[], () => \"a\"]): \"E\"; declare function f(...p: unknown[]): \"G\"; function get() { return f(() => \"a\") } export = N[null! as (ReturnType<typeof get> extends \"E\" ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f(p: \"no\"): \"G\"; declare function f(...p: [...number[], () => \"a\"]): \"E\"; declare function f(...p: unknown[]): \"G\"; export = N[f(() => \"a\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T extends unknown[]>(...p: [...T, (v: T) => T[0]]): \"E\"; declare function f(...a: unknown[]): \"G\"; function get() { return f(1 as const, v => 1) } export = N[null! as (ReturnType<typeof get> extends \"E\" ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T extends unknown[]>(...p: [...T, (v: T) => T[0]]): \"E\"; declare function f(...a: unknown[]): \"G\"; export = N[f(...([1] as const), () => 1)].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const a: number[]; declare function f<T extends unknown[]>(...p: [...T, (v: T) => unknown]): T; function get() { return f(...a, () => 1, v => 1) } export = N[null! as ([...number[], () => number] extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const a: number[]; declare function f<T extends unknown[]>(...p: [...T, (v: T) => unknown]): T; function get() { return f(...a, () => \"x\", v => 1) } export = N[null! as (ReturnType<typeof get> extends [...number[], () => \"x\"] ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: (<T>(x: T) => \"g\") | (<U>() => U); function get() { return f(1) } export = N[null! as (ReturnType<typeof get> extends 1 | \"g\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: (<T>(x: T) => \"g\") | (<U>() => U); function get() { return f(\"x\") } export = N[null! as (ReturnType<typeof get> extends \"x\" | \"g\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { <T>(v: { a: T }): \"g\"; <T>(): T[]; <T>(v: T | undefined): \"g\"; } | ((v: any) => 2); function get() { return f(1) } export = N[null! as (ReturnType<typeof get> extends 2 | \"g\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { <T>(v: { a: T }): \"g\"; <T>(): T[]; <T>(v: T | undefined): \"g\"; } | ((v: any) => 2); function get() { return f(1) } export = N[null! as (ReturnType<typeof get> extends 2 | unknown[] ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: ((v: any) => null) | { <T>(v: () => T): T[]; <T>(v: (x: T) => void): \"g\" }; function get() { return f((x: number) => x) } export = N[null! as (ReturnType<typeof get> extends unknown[] | null ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: ((v: any) => null) | { <T>(v: string): T[]; <T>(v: (x: T) => void): \"g\" }; function get() { return f((x: number) => x) } export = N[null! as (ReturnType<typeof get> extends unknown[] | null ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: ((v: any) => \"r\") | { <T extends string>(...r: number[]): T; <T extends string | number>(): T }; function get() { return f(\"a\") } export = N[null! as (ReturnType<typeof get> extends string ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function id<T>(v: T): T; declare const f: ((v: any) => \"r\") | { <T extends string>(...r: number[]): T; <T extends string | number>(): T }; function get() { return f(id(\"a\")) } export = N[null! as (ReturnType<typeof get> extends string ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function g<T>(v: T): T; declare function f<T>(p: T, q: T | (() => T)): T; declare function f(...args: any[]): \"fallback\"; function get() { return f(() => () => \"x\", () => g(() => \"x\")) } export = N[null! as ((() => () => string) extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: T, q: () => \"no\"): \"fail\"; declare function f<T>(p: T, q: T | (() => T)): T; declare function f(...args: any[]): \"fallback\"; function get() { return f(() => () => \"x\", () => () => \"x\") } export = N[null! as ((() => () => string) extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: T, q: () => \"no\"): \"fail\"; declare function f<T>(p: T, q: T | (() => T)): T; declare function f(...args: any[]): \"fallback\"; function get() { return f(() => \"x\", function() { return \"x\" }) } export = N[null! as ((() => string) extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: T, q: () => \"no\"): \"fail\"; declare function f<T>(p: T, q: T | (() => T)): T; declare function f(...args: any[]): \"fallback\"; function get() { return f(() => { return \"x\" }, function() { return \"x\" }) } export = N[null! as ((() => string) extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: T, q: (v: T) => \"no\"): \"fail\"; declare function f<T>(p: T, q: T | (() => T)): T; function get() { return f(() => true, () => null) } export = N[null! as ([(() => boolean) | null] extends [ReturnType<typeof get>] ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: T, q: (v: T) => \"no\"): \"fail\"; declare function f<T>(p: T, q: T | (() => T)): T; function get() { return f(() => true, () => null) } export = N[null! as ((() => boolean) extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42")));
    }

    @Test
    public void testCommonJsConstantEnumsOfClassInitializers() throws Exception {
        String prefix = "class N {} namespace N {export const enum E {A=42} export const v=1} function read(x:ID<typeof N>){return x.E.A} ";
        String global = "const k=['_','base'].join(''); (globalThis as any)[k]={E:{A:9}}; ";
        assertCommonJsResults(List.of(
                List.of(prefix + "let i=0;function enter(){if(!i++)f();return 'k'} function f(k:any=i?'Z':'X',o={[k]:class extends N {[enter()](){}}}){return [o[k].name,new o[k]() instanceof N]} eval('');export = f()", "[\"X\",true]"),
                List.of(prefix + "const k=['_','fieldKey'].join('');(globalThis as any)[k]=9;function write(name:string){eval(name+'=7')}write(k);class D{[k]=class extends N {}} export = [(globalThis as any)[k],new D()[k].name,read(N)]", "[7,\"_fieldKey\",42]"),
                List.of(prefix + "const a:any[]=[];let k='X';while(a.length<2 && a.push(class D{[k]=class extends N {}})){k='Z'}export = [new a[0]().X.name,new a[1]().Z.name]", "[\"X\",\"Z\"]"),
                List.of(prefix + "const a:any[]=[];let k='X';for(const [D=class {[k]=class extends N {}}] of [[],[]]){a.push(D);k='Z'}export = [new a[0]().X.name,new a[1]().Z.name]", "[\"X\",\"Z\"]"),
                List.of(prefix + "const a:any[]=[];function* g(){let k='X';outer:for(;a.length<2;a.push(class{[k]=class extends N {};[yield k](){}}),k='Z'){continue outer}}const it=g();it.next();it.next('a');it.next('b');export = [new a[0]().X.name,new a[1]().Z.name]", "[\"X\",\"Z\"]"),
                List.of(prefix + "let X:any;function f(v=((X as any)??=class extends N {})){return v.name}export = [f(),read(X),(X={name:'Z'},f())]", "[\"X\",42,\"Z\"]"),
                List.of(prefix + "class D{'\\u0000x'=class extends N {}; static '\\ud800'=class extends N {}}export = [new D()['\\u0000x'].name.length,D['\\ud800'].name.charCodeAt(0)]", "[2,55296]"),
                List.of("class N{} namespace N {export const enum E {'\\u0000x'=42,'\\udc00'=7} export const v=1}function read(x:ID<typeof N>){return [x?.E['\\u0000x'],x.E['\\udc00']]}export = [read(N),read({E:{'\\u0000x':3,'\\udc00':4}} as any)]", "[[42,7],[3,4]]"),
                List.of("let seen='';const O:any=Object; const k=['define','Property'].join('');O[O.key=k](Object.prototype,'1',{set(){seen=typeof E}});enum E{A=1}export = seen", "\"object\""),
                List.of(prefix + global + "function make(code:string){class C extends N {} eval(code);return read(C)} export = [make(k+'.E.A=7'),(globalThis as any)[k].E.A]", "[42,7]"),
                List.of(prefix + global + "function make(code:string){const C=class extends (0 as number,N) {};eval(code);return read(N)} export = [make(k+'.E.A=7'),(globalThis as any)[k].E.A]", "[42,7]"),
                List.of(prefix + "const k=Symbol('key');let calls=0;class D { [(calls++,k)]=class extends N {} } export = [new D()[k].name,new D()[k].name,calls,read(N)]", "[\"[key]\",\"[key]\",1,42]"),
                List.of(prefix + "let calls=0; const k={toString(){++calls;return 'X'}}; function base(){return N} class D { [k as any]=class extends base() {static n=this.name} } export = [new D().X.name,new D().X.n,calls,read(new D().X)]", "[\"X\",\"X\",1,42]"),
                List.of(prefix + "const B=N; const classes:any[]=[]; for(const key of ['A','B']) classes.push(class { [key]=class extends B {} }); export = [new classes[0]().A.name,new classes[1]().B.name,read(N)]", "[\"A\",\"B\",42]"),
                List.of(prefix + "let calls=0;function f(o={[(calls++,'X')]:class extends N {static n=this.name}}){return [o.X.name,o.X.n,calls,read(N)]} export = f()", "[\"X\",\"X\",1,42]"),
                List.of(prefix + "let X:any;function f(x=(X??=class extends (0 as number,N) {static n=this.name})){return x.n} export = [f(),X.name,read(X),(X={n:7},f())]", "[\"X\",\"X\",42,7]"),
                List.of(prefix + "function f(o={__proto__:class extends (0 as number,N) {}}){return [Object.getPrototypeOf(o).name,read(N)]} export = f()", "[\"\",42]")));
    }

    @Test
    public void testCommonJsConstantEnumsOfContextualResults() throws Exception {
        String prefix = "namespace N {export const enum E {A=42} export const enum G {A=7}} ";
        assertCommonJsResults(List.of(
                List.of(prefix + "declare const z:1|null; declare function f<T>(x:(()=>T)[]):T; function get(){return f([(v=z)=>{const a=v;if(a==null)throw 0;return a}])} export = N[null! as (ReturnType<typeof get> extends 1?'E':'G')].A", "42"),
                List.of(prefix + "declare const z:[1]|[]; declare function f<T>(x:(()=>T)[]):T; function get(){return f([([v]=z)=>v])} export = N[null! as (ReturnType<typeof get> extends 1?'E':'G')].A", "7"),
                List.of(prefix + "declare function f<T>(x:(()=>T)[]):T; function get(b:boolean){return f([({v=[1]}=b?{v:[1] as const}:{v:undefined})=>v])} export = N[null! as (ReturnType<typeof get> extends [1]?'E':'G')].A", "42"),
                List.of(prefix + "declare const z:Promise<Promise<1>>; declare function f<T>(x:(()=>T)[]):T; function get(){return f([async function*(){yield z;return z}])} export = N[null! as (ReturnType<typeof get> extends AsyncGenerator<1,1>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:(()=>T)[]):T; function get(){return f([({v=true}={v:true})=>({v})])} export = N[null! as (ReturnType<typeof get> extends {v:true}?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:(()=>T)[]):T; function get(){return f([([...[v=[1]]]=[[1] as const])=>v])} export = N[null! as (number[] extends ReturnType<typeof get>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T[]):T; function get(){return f([async()=>[await (()=>true?(async()=>1)():null)()]])} export = N[null! as (ReturnType<typeof get> extends ()=>Promise<(number|null)[]>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:(()=>T)[]):T; function get(){return f([async function*(){return yield* [(async()=>1)()]}])} export = N[null! as (ReturnType<typeof get> extends AsyncGenerator<number,undefined>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T[]):T; function get(){return f([function*(){yield* [[1]] as const}])} export = N[null! as (ReturnType<typeof get> extends ()=>Generator<number[]>?'E':'G')].A", "7"),
                List.of(prefix + "declare function f<T>(x:(()=>T)[]):T; function get(){return f([([v=1]=[1 as const])=>v])} export = N[null! as (ReturnType<typeof get> extends 1?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T[]):T; function get(){return f([async()=>[await (async()=>1)()]])} export = N[null! as (ReturnType<typeof get> extends ()=>Promise<number[]>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T[]):T; function get(){return f([function*(){return yield* [()=>1]}])} export = N[null! as (ReturnType<typeof get> extends ()=>Generator<()=>1,undefined>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T[]):T; function get(){return f([async()=>[await Promise.resolve<1>(1)]])} export = N[null! as (ReturnType<typeof get> extends ()=>Promise<1[]>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T|(()=>T)):T; function get(){return f((function*(){yield* [()=>1];return ()=>1})())} export = N[null! as (ReturnType<typeof get> extends Generator<()=>number,()=>1>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T[]):T; function get(){return f([({v=1}={})=>v])} export = N[null! as ([{v:2}] extends Parameters<ReturnType<typeof get>>?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T):T; function get(b:boolean){return f([async()=>b?1:1 as const])} export = N[null! as (ReturnType<typeof get> extends (()=>Promise<1>)[]?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T|Iterable<T>):T; function get(){return f((function*(){yield [1]})())} export = N[null! as (ReturnType<typeof get> extends number[]?'E':'G')].A", "42"),
                List.of(prefix + "declare function f<T>(x:T|[T]):T; function get(){return f([(v=1)=>v,()=>1])} export = N[null! as (ReturnType<typeof get>['length'] extends 2?'E':'G')].A", "42")));
    }

    @Test
    public void testCommonJsConstantEnumsOfDerivedClassesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace P { export class N {} export namespace N { export const enum E { A=42 } } } let calls=0; const Base=P.N; Object.defineProperty(P,\"N\",{get(){calls++;return Base}}); class D extends P.N {} function read(x:ID<typeof P.N>){return x.E.A} export = [calls,read(D)].join()", "\"1,42\""),
                List.of("namespace P { export class N {} export namespace N { export const enum E { A=42 } } } let calls=0; const Base=P.N; Object.defineProperty(P,\"N\",{get(){calls++;return Base}}); class D extends P.N {} function read(x:ID<typeof P.N>){return x.E.A} export = calls", "1"),
                List.of("namespace P { export class N {} export namespace N { export const enum E { A=42 } } } let calls=0; const Base=P.N; Object.defineProperty(P,\"N\",{get(){if (++calls > 1) throw Error();return Base}}); class D extends P.N {} function read(x:ID<typeof P.N>){return x.E.A} export = calls", "1"),
                List.of("namespace P { export class N {} export namespace N { export const enum E { A=42 } } } let calls=0; const Base=P.N; Object.defineProperty(P,\"N\",{get(){if (++calls > 1) throw Error();return Base}}); class D extends P.N {} function read(x:ID<typeof P.N>){return x.E.A} export = [calls,read(D)].join()", "\"1,42\""),
                List.of("namespace P { export class N {} export namespace N { export const enum E { A=42 } } } let calls=0; const Base=P.N; Object.defineProperty(P,\"N\",{get(){return ++calls === 1 ? Base : class {}}}); class D extends P.N {} function read(x:ID<typeof P.N>){return x.E.A} export = calls", "1"),
                List.of("namespace P { export class N {} export namespace N { export const enum E { A=42 } } } let calls=0; const Base=P.N; Object.defineProperty(P,\"N\",{get(){return ++calls === 1 ? Base : class {}}}); class D extends P.N {} function read(x:ID<typeof P.N>){return x.E.A} export = [calls,read(D)].join()", "\"1,42\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const B=N; class Sub extends B {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const B=class extends N {}; class Sub extends B {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } let B=N; class Sub extends B {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class Sub extends N {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class B extends N {} class Sub extends B {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class Sub extends (N satisfies typeof N) {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class Sub extends N { static a=read(this) } function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends b {[side()](){}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends b {static [side()](){}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends b {get [side()](){return 1}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends b {set [side()](x:number){}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends (b as any) {[side()](){}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends (b as any) {static [side()](){}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends (b as any) {get [side()](){return 1}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("class N {} namespace N {export const enum E { A=42 } export const v=1} class Q {} namespace Q {export const enum E { A=7 } export const v=1} function make(b:typeof N|typeof Q){function side(){ if(b===N)make(Q);return \"x\" } return class extends (b as any) {set [side()](x:number){}} } function read(x:ID<typeof N>){return x.E.A} export = read(make(N) as any);", "42"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; class N {} namespace N {export const enum E {A=42}} class Q extends N {} namespace Q {export const enum E {A=7} export const w=1} class Z extends Q {} class S {static q=0} function* g(b:Loose):Loose{return class extends b {[(yield 1)](){}}} const get=(x:Loose)=>{try{return x.E.A}catch{return \"no\"}}; const a=g(N),b=g(Q),c2=g(Z),s=g(S); for(const i of [a,b,c2,s])i.next(); for(const i of [b,s,a,c2])log(get((i.next(\"k\") as Loose).value)); log(typeof N); export = out;", "[\"7\",\"no\",\"42\",\"7\",\"function\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; class N {} namespace N {export const enum E {A=42}} class Q extends N {} namespace Q {export const enum E {A=7} export const w=1} class Z extends Q {} class S {static q=0} const get=(x:Loose)=>{try{return x.E.A}catch{return \"no\"}}; const mk=(b:Loose)=>class extends b {}; for(const b of [null,N,Q,class extends N {},function(){},class {}])try{log(get(mk(b)))}catch(e){log((e as Error).name)} for(const b of [5,undefined,()=>1,{}])try{log(get(mk(b)))}catch(e){log((e as Error).name)} log(get(mk(Q)),typeof N); export = out;", "[\"no\",\"42\",\"7\",\"42\",\"no\",\"no\",\"TypeError\",\"TypeError\",\"TypeError\",\"TypeError\",\"7,function\"]")));
    }

    @Test
    public void testCommonJsConstantEnumsOfHiddenPropertiesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } function N() {} namespace N { export const enum name { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return new Box(o).get()[key].A; } function label(o: { name: unknown }) { return o.name } export = label(N)", "\"N\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } class N {} namespace N { export const enum length { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return new Box(o).get()[key].A; } function arity(o: { length: unknown }) { return typeof o.length } export = arity(N)", "\"number\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } function N() {} namespace N { export const enum call { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return new Box(o).get()[key].A; } function run(f: () => void) { f.call(null); return 1 } export = run(N)", "1"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } function N() {} namespace N { export const enum bind { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return new Box(o).get()[key].A; } function bind(f: () => void) { return f.bind(null) } export = typeof bind(N)", "\"function\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const x = 1 } namespace N { export const enum toString { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return new Box(o).get()[key].A; } export = String(N)", "\"[object Object]\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } class N {} namespace N { export const enum E { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return new Box(o).get()[key].A; } export = \"E\" in N", "false"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } function N() {} namespace N { export const enum E { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return new Box(o).get()[key].A; } export = Object.hasOwn(N, \"E\")", "false"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } Reflect.deleteProperty(N, \"E\"); export = new Box(N).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } Object.assign(N, { E: { A: 9 } }); export = new Box(N).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } Object.defineProperty(N, \"E\", { get() { throw Error() } }); export = new Box(N).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } Object.assign(Object.prototype, { get() { return 1 } }); namespace N { export const enum E { A = 42 } export const x = 1 } function unused() { return new Box(N).get().E.A } export = Object.keys(N).join(\",\")", "\"x\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } Object.assign(Object.prototype, { enumerable: true }); namespace N { export const enum E { A = 42 } export const x = 1 } function unused() { return new Box(N).get().E.A } export = Object.keys(N).join(\",\")", "\"x\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } Object.assign(Object.prototype, { set() {} }); namespace N { export const enum E { A = 42 } export const x = 1 } function unused() { return new Box(N).get().E.A } export = Object.keys(N).join(\",\")", "\"x\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } class N { static { Object.freeze(this) } } namespace N { export const enum E { A = 42 } } export = new Box(N).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } class N { static { Object.preventExtensions(this) } } namespace N { export const enum E { A = 42 } } export = new Box(N).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } class N { static { Object.defineProperty(this, \"E\", { value: { A: 9 } }) } } namespace N { export const enum E { A = 42 } } export = new Box(N).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } const Reflect = 0, globalThis = 0; class N { static { Object.freeze(this) } } namespace N { export const enum E { A = 42 } } function unused() { return new Box(N).get().E.A } export = 1", "1"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } function read(n: typeof N): number { return new Box(n).get().E.A } class N { static v = read(this) } namespace N { export const enum E { A = 42 } } export = N.v", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } let r = 0; function read(n: typeof N): number { return new Box(n).get().E.A } class N { static { r = read(N) } } namespace N { export const enum E { A = 42 } } export = r", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } const Object = { keys(n: typeof N) { return new Box(n).get().E.A } }; export = Object.keys(N)", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } function call() { const JSON = { stringify(n: typeof N) { return new Box(n).get().E.A } }; return JSON.stringify(N) } export = call()", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } const Reflect = { ownKeys(n: typeof N) { return new Box(n).get().E.A } }; export = Reflect.ownKeys(N)", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } let r = 0; const Object = { freeze(n: typeof N) { r = new Box(n).get().E.A } }; Object.freeze(N); export = r", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } let r = 0; JSON.stringify(N, (k, v: typeof N) => { if (k === \"\") r = new Box(v).get().E.A; return v; }); export = r", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } let r = 0; namespace N { export const enum E { A = 42 } export function toJSON(this: typeof N): number { return new Box(this).get().E.A } } export = JSON.stringify(N)", "\"42\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export function m(this: typeof N) { return new Box(this).get().E.A } } export = (N.m!)()", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export function m(this: typeof N) { return new Box(this).get().E.A } } export = (N.m as typeof N.m)()", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export function m(this: typeof N) { return new Box(this).get().E.A } } export = (N.m satisfies typeof N.m)()", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export function valueOf(this: typeof N): number { return new Box(this).get().E.A } } export = +N", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export function valueOf(this: typeof N): number { return new Box(this).get().E.A } } export = ~N", "-43"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export function valueOf(this: typeof N): number { return new Box(this).get().E.A } } export = N == (1 as any)", "false"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } namespace N { export const enum G { A = 7 } } export = N[new Box(\"G\" as \"E\").get()].A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } namespace N { export const enum G { A = 7 } } export = N[new Box(\"E\" as \"G\").get()].A", "7"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } export = new Box({ ...N }).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } export = new Box(Object.assign({}, N)).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } let calls = 0; const o = { get n() { calls++; return N } }; export = [new Box(o.n).get().E.A, calls].join(\",\")", "\"42,0\""),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } const p = new Proxy(N, { get() { throw Error() } }); export = new Box(p).get().E.A", "42"),
                List.of("class Box<T> { constructor(public x: T) {} get() { return this.x } } namespace N { export const enum E { A = 42 } export const x = 1 } let calls = 0; function make() { ++calls; return N } export = [new Box(make()).get().E.A, calls].join(\",\")", "\"42,0\""),
                List.of("function u(o: any): Unknown { return o } function N() {} namespace N { export const enum name { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return u(o)[key].A; } function label(o: { name: unknown }) { return o.name } export = label(N)", "\"N\""),
                List.of("function u(o: any): Unknown { return o } class N {} namespace N { export const enum length { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return u(o)[key].A; } function arity(o: { length: unknown }) { return typeof o.length } export = arity(N)", "\"number\""),
                List.of("function u(o: any): Unknown { return o } function N() {} namespace N { export const enum call { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return u(o)[key].A; } function run(f: () => void) { f.call(null); return 1 } export = run(N)", "1"),
                List.of("function u(o: any): Unknown { return o } function N() {} namespace N { export const enum bind { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return u(o)[key].A; } function bind(f: () => void) { return f.bind(null) } export = typeof bind(N)", "\"function\""),
                List.of("function u(o: any): Unknown { return o } namespace N { export const x = 1 } namespace N { export const enum toString { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return u(o)[key].A; } export = String(N)", "\"[object Object]\""),
                List.of("function u(o: any): Unknown { return o } class N {} namespace N { export const enum E { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return u(o)[key].A; } export = \"E\" in N", "false"),
                List.of("function u(o: any): Unknown { return o } function N() {} namespace N { export const enum E { A = 42 } } function unused(o: { p: { A: number } }) { const key = \"p\"; return u(o)[key].A; } export = Object.hasOwn(N, \"E\")", "false"),
                List.of("function u(o: any): Unknown { return o } Object.assign(Object.prototype, { get() { return 1 } }); namespace N { export const enum E { A = 42 } export const x = 1 } function unused() { return u(N).E.A } export = Object.keys(N).join(\",\")", "\"x\""),
                List.of("function u(o: any): Unknown { return o } Object.assign(Object.prototype, { enumerable: true }); namespace N { export const enum E { A = 42 } export const x = 1 } function unused() { return u(N).E.A } export = Object.keys(N).join(\",\")", "\"x\""),
                List.of("function u(o: any): Unknown { return o } Object.assign(Object.prototype, { set() {} }); namespace N { export const enum E { A = 42 } export const x = 1 } function unused() { return u(N).E.A } export = Object.keys(N).join(\",\")", "\"x\""),
                List.of("function u(o: any): Unknown { return o } class N { static { Object.freeze(this) } } namespace N { export const enum E { A = 42 } } export = u(N).E.A", "42"),
                List.of("function u(o: any): Unknown { return o } class N { static { Object.preventExtensions(this) } } namespace N { export const enum E { A = 42 } } export = u(N).E.A", "42"),
                List.of("function u(o: any): Unknown { return o } const Reflect = 0, globalThis = 0; class N { static { Object.freeze(this) } } namespace N { export const enum E { A = 42 } } function unused() { return u(N).E.A } export = 1", "1"),
                List.of("function u(o: any): Unknown { return o } function read(n: typeof N): number { return u(n).E.A } class N { static v = read(this) } namespace N { export const enum E { A = 42 } } export = N.v", "42"),
                List.of("function u(o: any): Unknown { return o } let r = 0; function read(n: typeof N): number { return u(n).E.A } class N { static { r = read(N) } } namespace N { export const enum E { A = 42 } } export = r", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export const x = 1 } const Object = { keys(n: typeof N) { return u(n).E.A } }; export = Object.keys(N)", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export const x = 1 } function call() { const JSON = { stringify(n: typeof N) { return u(n).E.A } }; return JSON.stringify(N) } export = call()", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export const x = 1 } const Reflect = { ownKeys(n: typeof N) { return u(n).E.A } }; export = Reflect.ownKeys(N)", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export const x = 1 } let r = 0; const Object = { freeze(n: typeof N) { r = u(n).E.A } }; Object.freeze(N); export = r", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export const x = 1 } let r = 0; JSON.stringify(N, (k, v: typeof N) => { if (k === \"\") r = u(v).E.A; return v; }); export = r", "42"),
                List.of("function u(o: any): Unknown { return o } let r = 0; namespace N { export const enum E { A = 42 } export function toJSON(this: typeof N): number { return u(this).E.A } } export = JSON.stringify(N)", "\"42\""),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export function m(this: typeof N) { return u(this).E.A } } export = (N.m!)()", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export function m(this: typeof N) { return u(this).E.A } } export = (N.m as typeof N.m)()", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export function m(this: typeof N) { return u(this).E.A } } export = (N.m satisfies typeof N.m)()", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export function valueOf(this: typeof N): number { return u(this).E.A } } export = +N", "42"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export function valueOf(this: typeof N): number { return u(this).E.A } } export = ~N", "-43"),
                List.of("function u(o: any): Unknown { return o } namespace N { export const enum E { A = 42 } export function valueOf(this: typeof N): number { return u(this).E.A } } export = N == (1 as any)", "false")));
    }

    @Test
    public void testCommonJsConstantEnumsOfInferredTypesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const xs: number[]; declare function f(...p: [...number[], \"a\"]): \"E\"; declare function f(...args: any[]): \"G\"; export = N[f(...xs, \"a\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const xs: number[]; declare function f(...p: [...number[], true]): \"E\"; declare function f(...args: any[]): \"G\"; export = N[f(...xs, true)].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const xs: number[]; declare function f(...p: [...number[], (x: \"a\") => string]): \"E\"; declare function f(...args: any[]): \"G\"; export = N[f(1, x => x)].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const xs: number[]; declare function f(...p: [...number[], (x: \"a\") => string]): \"E\"; declare function f(...args: any[]): \"G\"; export = N[f(...xs, x => x)].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T extends unknown[]>(...args: [...T, (v: T) => number]): T; function get() { return f(1, v => v[0]) } export = N[null! as (ReturnType<typeof get> extends [number] ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T extends unknown[]>(...args: [...T, (v: T) => number]): T; function get() { return f(1, v => 1) } export = N[null! as (number extends ReturnType<typeof get>[\"length\"] ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { (x: string): \"E\"; (x: \"a\"): \"G\" } | { (x: string): \"E\"; (x: \"a\"): \"G\" }; export = N[f(\"a\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { (x: string): \"E\"; (x: \"a\"): \"G\" } | { (x: \"a\"): \"G\"; (x: string): \"E\" }; export = N[f(\"a\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { <T>(x: T): \"G\"; (x: string): \"E\" } | { <T>(x: T): \"G\"; (x: string): \"E\" }; export = N[f(1)].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { <T>(x: T[]): \"G\"; (x: string): \"E\" } | { <T>(x: T[]): \"G\"; (x: string): \"E\" }; export = N[f([1])].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { (x: \"a\"): \"G\"; (x: string): \"E\" } | { (x: string): \"E\" }; function get() { return f(\"a\") } export = N[null! as (ReturnType<typeof get> extends \"E\" ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: { (x: \"a\"): \"G\"; (x: string): \"E\" } | { (x: unknown): \"E\" }; function get() { return f(\"a\") } export = N[null! as (ReturnType<typeof get> extends \"E\" ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: (<T>(x: T) => T) | ((x: () => \"a\") => never); function get() { return f(() => \"a\") } export = N[null! as (unknown extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const f: (<T>(x?: T) => T) | ((x: () => \"a\") => never); function get() { return f(() => \"a\") } export = N[null! as (unknown extends ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const xs: string[] | number[]; function get() { return xs.map((v, i) => i) } export = N[null! as (ReturnType<typeof get> extends number[] ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const xs: string[] | number[]; function get() { return xs.filter(v => typeof v === \"string\") } export = N[null! as (ReturnType<typeof get> extends string[] ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } function get() { return Array.from(Array.from(Array.from(Array.from([1], (v, i) => i), (v, i) => i), (v, i) => i), (v, i) => i) } export = N[null! as (ReturnType<typeof get> extends number[] ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } function get() { return Array.from(Array.from(Array.from(Array.from(Array.from([1], (v, i) => i), (v, i) => i), (v, i) => i), (v, i) => i), (v, i) => i) } export = N[null! as (ReturnType<typeof get> extends number[] ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A { m?(): this } interface B extends A { x: 1 } declare const b: B; function get() { return (b.m as A[\"m\"])!() } export = N[null! as (ReturnType<typeof get> extends B ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A { m?: () => this } interface B extends A { x: 1 } declare const b: B; function get() { return (b.m as A[\"m\"])!() } export = N[null! as (ReturnType<typeof get> extends B ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A { m?(): this } interface B extends A { x: 1 } declare const b: B; function get() { return b.m!.call(b) } export = N[null! as (ReturnType<typeof get> extends B ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } interface A { m?(): this } interface B extends A { x: 1 } declare const b: B; function get() { return b.m!.bind(b)() } export = N[null! as (ReturnType<typeof get> extends B ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: (keyof T)[]): T; function get() { return f([\"a\"]) } export = N[null! as (\"a\" extends keyof ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: [keyof T]): T; function get() { return f([\"a\"]) } export = N[null! as (\"a\" extends keyof ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: Partial<T>[]): T; function get() { return f([{ a: 1 }]) } export = N[null! as (ReturnType<typeof get> extends { a: number } ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: Readonly<T>[]): T; function get() { return f([{ a: 1 }]) } export = N[null! as (ReturnType<typeof get> extends { a: number } ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: Pick<T, keyof T>): T; function get() { return f({ a: 1 }) } export = N[null! as (\"a\" extends keyof ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: Pick<T, keyof T>): T; function get() { return f({ a: 1, b: \"x\" }) } export = N[null! as (\"a\" extends keyof ReturnType<typeof get> ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function g<T>(t: T): T; declare function f<T>(p: () => T, q: T): T; function get() { return f(() => g(() => \"x\"), () => \"x\") } export = N[null! as (ReturnType<typeof get> extends () => \"x\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function g<T>(t: T): T; declare function f<T>(p: () => T, q: T): T; function get() { return f(() => g(() => \"x\"), function() { return \"x\" }) } export = N[null! as (ReturnType<typeof get> extends () => \"x\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const b: boolean; declare function g<T>(t: T): T; declare function f<T>(p: () => T, q: () => T): T; declare function f(...args: unknown[]): \"G\"; function get() { return f(() => b ? \"x\" : 1, () => g(\"x\")) } export = N[null! as (ReturnType<typeof get> extends \"G\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: T, q: \"no\"): \"G\"; declare function f<T>(p: () => T, q: () => T): T; function get() { return f(() => null, () => () => \"x\") } export = N[null! as (ReturnType<typeof get> extends (() => \"x\") | null ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const c: \"x\"; declare function f<T>(x: T, y: T | (() => T)): T; declare function f(...args: unknown[]): \"G\"; function get() { return f(() => c, function() { return \"x\" }) } export = N[null! as (ReturnType<typeof get> extends () => \"x\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const b: boolean; declare function f<T>(x: T, y: T | (() => T)): T; declare function f(...args: unknown[]): \"G\"; function get() { return f(() => b ? \"x\" : \"z\", function() { return \"x\" }) } export = N[null! as (ReturnType<typeof get> extends () => \"x\" | \"z\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare const c: \"x\"; declare function f<T extends string>(x: T, y: T): \"G\"; declare function f<T extends () => unknown>(x: T, y: T): T; declare function f(...args: unknown[]): \"G\"; function get() { return f(() => c, function() { return \"x\" }) } export = N[null! as (ReturnType<typeof get> extends () => \"x\" ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: T | T[], y: T): T; declare function f(...args: unknown[]): \"G\"; function get() { return f([], { a: () => \"x\" }) } export = N[null! as (ReturnType<typeof get> extends { a: () => \"x\" } ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(x: T | T[], y: T): { r: T }; declare function f(...args: unknown[]): \"G\"; function get() { return f([], { a: () => \"x\" }) } export = N[null! as (ReturnType<typeof get> extends { r: { a: () => \"x\" } } ? \"E\" : \"G\")].A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: Partial<T>, q: T & {}): T; function get() { return f({ a: () => 1 }, { a: () => 1 }) } export = N[null! as (ReturnType<typeof get> extends { a: () => 1 } ? \"E\" : \"G\")].A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const enum G { A = 7 } } declare function f<T>(p: Partial<T>, q: T): T; function get() { return f({ a: () => 1 }, { a: () => 1 }) } export = N[null! as (ReturnType<typeof get> extends { a: () => 1 } ? \"E\" : \"G\")].A", "7")));
    }

    @Test
    public void testCommonJsConstantEnumsOfKeysAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained=N; function key(){return \"E\" as const} function read(x: Loose) { return x?.[enumKey].A } let result=read(null); const enumKey=\"E\"; export = [result]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained=N; function key(){return \"E\" as const} function read(x: Loose) { return x?.n?.[enumKey].A } let result=read(null); const enumKey=\"E\"; export = [result]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained=N; function key(){return \"E\" as const} function read(x: Loose) { return x?.[key()].A } let result=read(null); const enumKey=\"E\"; export = [result]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained=N; function key(){return \"E\" as const} function read(x: Loose) { return x?.n[enumKey].A } let result=read(null); const enumKey=\"E\"; export = [result]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; let n=0; Object.defineProperty(globalThis, \"enumKey\", {get(){n++;return \"E\"}}); function read(x:Loose) { return x?.[enumKey].A } export = [read(null),n].join()", "\",0\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; function key() { return \"E\" as const } function read(x: Loose) { return x?.[enumKey].A } export = [read(null)]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; function key() { return \"E\" as const } function read(x: Loose) { return x?.[enumKey]?.A } export = [read(null)]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; function key() { return \"E\" as const } function read(x: Loose) { return x?.n?.[enumKey].A } export = [read(null)]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; function key() { return \"E\" as const } function read(x: Loose) { return x?.n[enumKey].A } export = [read(null)]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; function key() { return \"E\" as const } function read(x: Loose) { return x?.[key()].A } export = [read(null)]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; let count=0; Object.defineProperty(globalThis, \"enumKey\", { get() { ++count; return count === 1 ? \"E\" : \"G\" } }); function read(x: Foreign) { return x[enumKey].A } export = [read(other),count].join()", "\"9,1\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; let count=0; Object.defineProperty(globalThis, \"enumKey\", { get() { ++count; return count === 1 ? \"E\" : \"G\" } }); function read(x: Foreign) { return x?.[enumKey].A } export = [read(other),count].join()", "\"9,1\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; let count=0; Object.defineProperty(globalThis, \"enumKey\", { get() { ++count; return count === 1 ? \"E\" : \"G\" } }); function read(x: Foreign) { return x[enumKey]?.A } export = [read(other),count].join()", "\"9,1\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; let count=0; Object.defineProperty(globalThis, \"enumKey\", { get() { ++count; return count === 1 ? \"E\" : \"G\" } }); function read(x: Foreign) { return x?.[enumKey]?.A } export = [read(other),count].join()", "\"9,1\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; let count=0; Object.defineProperty(globalThis, \"enumKey\", { get() { ++count; return count === 1 ? \"E\" : \"G\" } }); function read(x: Foreign) { return x[enumKey].A.toString() } export = [read(other),count].join()", "\"9,1\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; let count=0; Object.defineProperty(globalThis, \"enumKey\", { get() { ++count; return count === 1 ? \"E\" : \"G\" } }); function read(x: Foreign) { return x.E.A } export = [read(other),count].join()", "\"9,0\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; return \"G\"} }; function read(o:Loose, k:Loose) {return o[k].A} export = [read(N,key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; return \"G\"} }; function read(o:Loose, k:Loose) {return o[k()].A} export = [read(N,()=>key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; return \"G\"} }; function read(o:Loose, k:Loose) {return o?.[k()].A} export = [read(N,()=>key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; return n===1?\"G\":\"E\"} }; function read(o:Loose, k:Loose) {return o[k].A} export = [read(N,key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; return n===1?\"G\":\"E\"} }; function read(o:Loose, k:Loose) {return o[k()].A} export = [read(N,()=>key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; return n===1?\"G\":\"E\"} }; function read(o:Loose, k:Loose) {return o?.[k()].A} export = [read(N,()=>key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; if(n>1) throw Error();return \"G\"} }; function read(o:Loose, k:Loose) {return o[k].A} export = [read(N,key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; if(n>1) throw Error();return \"G\"} }; function read(o:Loose, k:Loose) {return o[k()].A} export = [read(N,()=>key),n].join()", "\"9,1\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } let n=0; const key={ [Symbol.toPrimitive](){n++; if(n>1) throw Error();return \"G\"} }; function read(o:Loose, k:Loose) {return o?.[k()].A} export = [read(N,()=>key),n].join()", "\"9,1\"")));
    }

    @Test
    public void testCommonJsConstantEnumsOfMethodsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; const o = { n: other, get() { return this.n } }; function read(x: Box) { return (x?.n.E.A.toString)?.() } export = read(o)", "\"9\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; const o = { n: other, get() { return this.n } }; function read(x: Box) { return (x?.n.E.A.toString)() } export = read(o)", "\"9\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; const o = { n: other, get() { return this.n } }; function read(x: Box) { return x?.n.E.A.toString() } export = read(o)", "\"9\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return (x?.n.E.A.toString)() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return (x?.n.E.A.toString)?.() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return (x?.n.E.A.toString)!() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return (x?.n.E.A.toString as ()=>string)() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return (x?.n.E.A.toString as ()=>string)?.() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return (x?.n.E.A.toString)`` } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return x?.n.E.A.toString() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return x?.n?.E.A.toString() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return x?.n.E?.A.toString() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return x?.n.E.A?.toString() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return x?.n.E.A!.toString() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function read(x: Loose) { return x?.n.E.A.toString?.() } export = read({n:{E:{A:{ v:9, toString(){return this.v} }}}})", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function f(o:Box){return (o?.n.E.A.toString)?.()} export = f({ n:{ E:{A:9}},get(){return this.n} })", "\"9\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function f(o:Box){return (o?.n.E.A.toString)!()} export = f({ n:{ E:{A:9}},get(){return this.n} })", "\"9\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function f(o:Box){return (o?.n.E.A.toString)() + \"\"} export = f({ n:{ E:{A:9}},get(){return this.n} })", "\"9\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; function f(o:Box){return (o?.n.E.A.toString as ()=>string)()} export = f({ n:{ E:{A:9}},get(){return this.n} })", "\"9\""),
                List.of("class N {static G={A:9}} namespace N { export const enum E { A = 42 } } const s=N; function read(o:Loose){return (o?.n.E.A.toString)?.()} export=read({n:{E:{A:9}},get(){return this.n}})", "\"9\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class B { #get(i?:number): ID<typeof N> { return N } f() { return this.#get?.().E.A } } export = new B().f()", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class B { #get(i?:number): ID<typeof N> { return N } f() { return this.#get?.().E?.A } } export = new B().f()", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class B { #get(i?:number): ID<typeof N> { return N } f() { return this.#get?.(N.E.A).E.A } } export = new B().f()", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } class B { #get(i?:number): ID<typeof N> { return N } f() { return this.#get?.().E.A.toString() } } export = new B().f()", "\"42\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function f(x:ID<{n:typeof N, get():typeof N}>) { return (x?.get)?.().E.A } export = f({ n:N, get(){return N} })", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function f(x:ID<{n:typeof N, get():typeof N}>) { return x?.get().E.A } export = f({ n:N, get(){return N} })", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function f(x:ID<{n:typeof N, get():typeof N}>) { return x?.get?.().E.A } export = f({ n:N, get(){return N} })", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; class B { get(): Foreign { return other } } Object.defineProperty(B.prototype.get, \"call\", {value:0}); class D extends B { f() { return super.get?.().E.A } } export = new D().f()", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; class B { get(): Foreign { return other } } Object.defineProperty(B.prototype.get, \"call\", {value:0}); class D extends B { f() { return super[\"get\"]?.().E.A } } export = new D().f()", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; class B { get(): Foreign { return other } } Object.defineProperty(B.prototype.get, \"call\", {value:0}); class D extends B { f() { return super.get?.().E?.A } } export = new D().f()", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; class B { get(): Foreign { return other } } Object.defineProperty(B.prototype.get, \"call\", {value:0}); class D extends B { f() { return (super.get)?.().E.A } } export = new D().f()", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const retained = N; const other = { E: { A: 9 } }; class B { get(): Foreign { return other } } Object.defineProperty(B.prototype.get, \"call\", {value:0}); class D extends B { f() { return this.get?.().E.A } } export = new D().f()", "9"),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(1).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(1).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(...[]).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(...[]).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(...[\"x\"]).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(...[\"x\"]).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(1,2).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x.m?.(1,2).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(1).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(1).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(...[]).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(...[]).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(...[\"x\"]).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(...[\"x\"]).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(1,2).E.A} const o={get m(){try {read({get m(){throw Error()}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("namespace N {export const enum E { A=42 } export const v=1} read({m(){return N}}); function read(x:Loose){return x[\"m\"]?.(1,2).E.A} const o={get m(){try {read({get m(){throw 1}})} catch{} return ()=>undefined}}; let r:Loose; try{r=read(o)}catch(e){r=(e as Error).name} export = r;", "\"TypeError\""),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } class A {m(...a:Loose[]){log(a.length);return N as Loose} static m(){return N as Loose}} class B extends A {f(){return super.m?.().E.A} g(){return super.m?.(1).E.A} h(k:Loose){return super[k as \"m\"]?.(1,2).E.A} static s=super.m?.().E.A; static async t(){return super.m?.(await 1).E.A} #p(){return N as Loose} q(){return this.#p?.().E.A} r(){return this.#p?.(1).E.A} async s(){return this.#p?.(await 1).E.A}} const b=new B; log(b.f(),b.g(),b.h(\"m\"),b.h(\"zz\"),B.s,b.q(),b.r()); B.t().then(v=>log(v)); b.s().then(v=>log(v)); log(typeof N); export = out;", "[\"0\",\"1\",\"2\",\"42,42,42,undefined,42,42,42\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.().E.A} const o={get m():Loose{try{read({get m(){throw Error()}})}catch{} return ()=>undefined}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"TypeError\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.().E.A} const o={get m():Loose{try{read({get m(){return undefined}})}catch{} return ()=>N}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"v,42\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.().E.A} const o={get m():Loose{try{read({get m(){return ()=>undefined}})}catch{} return ()=>undefined}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"TypeError\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.().E.A} const o={get m():Loose{try{read({get m(){return ()=>N}})}catch{} return ()=>N}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"v,42\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.(1).E.A} const o={get m():Loose{try{read({get m(){return undefined}})}catch{} return ()=>undefined}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"TypeError\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.(1).E.A} const o={get m():Loose{try{read({get m(){return ()=>{throw Error()}}})}catch{} return ()=>N}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"v,42\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.(1).E.A} const o={get m():Loose{try{read({get m(){return ()=>N}})}catch{} return ()=>undefined}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"TypeError\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.(...[]).E.A} const o={get m():Loose{try{read({get m(){throw Error()}})}catch{} return ()=>N}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"v,42\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.(...[]).E.A} const o={get m():Loose{try{read({get m(){return ()=>{throw Error()}}})}catch{} return ()=>undefined}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"TypeError\",\"object\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; namespace N { export const enum E { A=42, B=\"b\" } export const v=1 } function read(x:Loose):Loose{return x.m?.(...[]).E.A} const o={get m():Loose{try{read({get m(){return ()=>undefined}})}catch{} return ()=>N}}; try{log(\"v\",read(o))}catch(e){log((e as Error).name)}; log(typeof N); export = out;", "[\"v,42\",\"object\"]")));
    }

    @Test
    public void testCommonJsConstantEnumsOfOptionalCallArguments() throws Exception {
        String prefix = "namespace N {export const enum E {A=42} export const v=1} let count=0; function f(x:Loose,y=x.m?.(eval('++count')).E.A){return y} ";
        assertCommonJsResults(List.of(
                List.of(prefix + "(Number.prototype as any).m={call(){return N}}; let result; try{f(1)}catch(e){result=e.name} export = [result,count,f({}),count]", "[\"TypeError\",1,null,1]"),
                List.of(prefix + "const m=Object.assign(function(this:number){return {E:{A:this}}},{call(){return N}}); (Number.prototype as any).m=m; export = [f(9),count]", "[9,1]"),
                List.of(prefix + "const it=Object.getPrototypeOf([][Symbol.iterator]()); const next=it.next; it.next=()=>{throw Error()}; const r=f({m(...args:any[]){return {E:{A:args.length}}}}); it.next=next; export = [r,count,N.v]", "[1,1,1]")));
    }

    @Test
    public void testCommonJsConstantEnumsOfOptionalChainsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n!.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E.A.toFixed()) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[\"42\",\"\"],[true,\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n?.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n?.[T(\"E\")].A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string\"],[{},\"string\"],[null,\"\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"string\"],[null,\"string\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n[T(\"E\")].A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string\"],[{},\"string\"],[null,\"\"],[\"TypeError\",\"string\"],[\"TypeError\",\"string\"],[\"TypeError\",\"string\"],[null,\"string\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.[T(\"n\")].E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string\"],[{},\"string\"],[null,\"\"],[\"TypeError\",\"string\"],[\"TypeError\",\"string\"],[\"TypeError\",\"string\"],[null,\"string\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.[T(\"n\")]?.[T(\"E\")].A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string,string\"],[{},\"string,string\"],[null,\"\"],[null,\"string\"],[null,\"string\"],[\"TypeError\",\"string,string\"],[null,\"string,string\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.f().E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.f?.().E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x.f?.().E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[\"TypeError\",\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x.f?.()!.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[\"TypeError\",\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x[\"f\"]?.(T(1)).E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"number\"],[{},\"number\"],[\"TypeError\",\"\"],[null,\"\"],[\"TypeError\",\"number\"],[\"TypeError\",\"number\"],[\"TypeError\",\"number\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x[T(\"f\")]?.(T(1)).E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string,number\"],[{},\"string,number\"],[\"TypeError\",\"string\"],[null,\"string\"],[\"TypeError\",\"string,number\"],[\"TypeError\",\"string,number\"],[\"TypeError\",\"string,number\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.[T(\"f\")]?.(...[T(1)]).E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string,number\"],[{},\"string,number\"],[null,\"\"],[null,\"string\"],[\"TypeError\",\"string,number\"],[\"TypeError\",\"string,number\"],[\"TypeError\",\"string,number\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return ((x.f as U)?.().E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[\"TypeError\",\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (g?.(x).E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (g?.(x)?.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (g?.(x)?.[T(\"E\")].A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string\"],[{},\"string\"],[null,\"\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"string\"],[null,\"string\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (T(x)?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"object\"],[{},\"object\"],[null,\"object\"],[\"TypeError\",\"object\"],[\"TypeError\",\"object\"],[\"TypeError\",\"object\"],[null,\"object\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.g.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.g?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.g?.n[T(\"E\")]?.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"string\"],[{},\"string\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"string\"],[null,\"string\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (typeof x?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[\"number\",\"\"],[\"object\",\"\"],[\"undefined\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"undefined\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (delete x?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[true,\"\"],[true,\"\"],[true,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[true,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (delete (x?.n.E.A as any)) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[true,\"\"],[true,\"\"],[true,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[true,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (delete x?.n.E.A.zz) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[true,\"\"],[true,\"\"],[true,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E.A ?? 7) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[7,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[7,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return ((x?.n).E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E[\"A\"]) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n[\"E\"][\"A\"]) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return ([x?.n.E.A, x?.n.E.B]) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[[42,\"b\"],\"\"],[[{},null],\"\"],[[null,null],\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[[null,null],\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E.A === y?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[true,\"\"],[false,\"\"],[false,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[false,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.f(y?.n.E.A).E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.[y?.n.E.A as any]?.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[null,\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } class K { static #p: U = { m() { return N } }; static q(x: U) { return x.#p?.m?.().E.A } static r(x: U) { return x.#p.m?.().E.A } static s(x: U) { return this.t?.(x).E.A } static t: U = (x: any) => x } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (K.q(K)) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } class K { static #p: U = { m() { return N } }; static q(x: U) { return x.#p?.m?.().E.A } static r(x: U) { return x.#p.m?.().E.A } static s(x: U) { return this.t?.(x).E.A } static t: U = (x: any) => x } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (K.r(K)) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } class K { static #p: U = { m() { return N } }; static q(x: U) { return x.#p?.m?.().E.A } static r(x: U) { return x.#p.m?.().E.A } static s(x: U) { return this.t?.(x).E.A } static t: U = (x: any) => x } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (K.s(N)) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; class B { get m(): U { L.push(\"get\"); const s = this; return function(this: any, ...a: any[]) { L.push(this === s, a.length); return N } } n(): U { return N } } class C extends B { t() { return super.m?.(1,2).E.A } u() { return super.n?.()?.E.A } } function f(x: U, y: U, g: U) { return (new C().t()) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"get,true,2\"],[42,\"get,true,2\"],[42,\"get,true,2\"],[42,\"get,true,2\"],[42,\"get,true,2\"],[42,\"get,true,2\"],[42,\"get,true,2\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; class B { get m(): U { L.push(\"get\"); const s = this; return function(this: any, ...a: any[]) { L.push(this === s, a.length); return N } } n(): U { return N } } class C extends B { t() { return super.m?.(1,2).E.A } u() { return super.n?.()?.E.A } } function f(x: U, y: U, g: U) { return (new C().u()) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"],[42,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return ((() => { try { return x?.n.E.A } finally { L.push(1) } })()) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"1\"],[{},\"1\"],[null,\"1\"],[\"TypeError\",\"1\"],[\"TypeError\",\"1\"],[\"TypeError\",\"1\"],[null,\"1\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E.A.toString().length) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[2,\"\"],[15,\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E?.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E?.A?.toString?.()) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[\"42\",\"\"],[\"[object Object]\",\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (`${x?.n.E.A}`) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[\"42\",\"\"],[\"[object Object]\",\"\"],[\"undefined\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"undefined\",\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (void x?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[null,\"\"],[null,\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E.A!) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x.x?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[{},\"\"],[\"TypeError\",\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x.o?.x?.n.E.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[null,\"\"],[\"TypeError\",\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x.o?.x.n.E?.A) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[42,\"\"],[null,\"\"],[\"TypeError\",\"\"],[null,\"\"],[null,\"\"],[null,\"\"],[null,\"\"]]"),
                List.of("namespace N { export const enum E { A = 42, B = \"b\" } export const v = 1 } const L: any[] = []; const T = (x: any): U => { L.push(typeof x); return x }; const real: any = { E: { A: { toFixed() { return this === real.E.A }, m() { return this === real.E.A } }, m() { return this === real.E } } }; function f(x: U, y: U, g: U) { return (x?.n.E.A.toFixed?.(T(1))) } export = [{n:N,f(this:any){return this.n},g:{n:N},o:{x:{n:N}},x:{n:N}}, {n:real,f(this:any){return this.n},g:{n:real},x:{n:real}}, null, {}, {n:null,f(){return null},g:{}}, {n:{},f(){return {}},g:{n:{}}}, {n:{E:{}},f:5}].map((o: any) => { L.length = 0; let r: any; try { r = f(o, { n: N }, (v: any) => v?.n) } catch (e: any) { r = e.name } return [r, L.join()] })", "[[\"42.0\",\"number\"],[true,\"number\"],[null,\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"],[\"TypeError\",\"\"]]")));
    }

    @Test
    public void testCommonJsConstantEnumsOfParenthesizedCallsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N { export const enum E { A=\"ok\" } } export = (N?.E.A.toString)()", "\"ok\""),
                List.of("namespace N { export const enum E { A=\"ok\" } } export = (N.E?.A.toString)()", "\"ok\""),
                List.of("namespace N { export const enum E { A=\"ok\" } } export = (N?.E.A.toString as ()=>string)()", "\"ok\""),
                List.of("namespace N { export const enum E { A=\"ok\" } } export = (N.E.A?.toString)()", "\"ok\""),
                List.of("namespace N { export const enum E { A=\"ok\" } } export = (N?.E.A).toString()", "\"ok\""),
                List.of("const enum E { A=42 } export = (E?.A.toString)()", "\"42\""),
                List.of("namespace N { export const enum E { A=42 } } export = (N.E?.A.toString)()", "\"42\""),
                List.of("declare const enum E { A=42 } export = (E?.A.toString)()", "\"42\""),
                List.of("const enum E { A=-2 } export = (E?.A.toString)()", "\"-2\""),
                List.of("namespace N { export const enum E { A=-2 } } export = (N.E?.A.toString)()", "\"-2\""),
                List.of("declare const enum E { A=-2 } export = (E?.A.toString)()", "\"-2\""),
                List.of("const enum E { A=\"str\" } export = (E?.A.toString)()", "\"str\""),
                List.of("namespace N { export const enum E { A=\"str\" } } export = (N.E?.A.toString)()", "\"str\""),
                List.of("declare const enum E { A=\"str\" } export = (E?.A.toString)()", "\"str\""),
                List.of("const enum E { A=42 } export = (E?.A.toString as ()=>string)()", "\"42\""),
                List.of("namespace N { export const enum E { A=42 } } export = (N.E?.A.toString as ()=>string)()", "\"42\""),
                List.of("declare const enum E { A=42 } export = (E?.A.toString as ()=>string)()", "\"42\""),
                List.of("const enum E { A=-2 } export = (E?.A.toString as ()=>string)()", "\"-2\""),
                List.of("namespace N { export const enum E { A=-2 } } export = (N.E?.A.toString as ()=>string)()", "\"-2\""),
                List.of("declare const enum E { A=-2 } export = (E?.A.toString as ()=>string)()", "\"-2\""),
                List.of("const enum E { A=\"str\" } export = (E?.A.toString as ()=>string)()", "\"str\""),
                List.of("namespace N { export const enum E { A=\"str\" } } export = (N.E?.A.toString as ()=>string)()", "\"str\""),
                List.of("declare const enum E { A=\"str\" } export = (E?.A.toString as ()=>string)()", "\"str\""),
                List.of("class N {static x=1} namespace N {export const enum E {A=\"ok\"}} export = (N.E?.A.toString)()", "\"ok\""),
                List.of("class N {static x=1} namespace N {export const enum E {A=\"ok\"}} export = (N.E?.A.toString as ()=>string)()", "\"ok\""),
                List.of("class N {static x=1} namespace N {export const enum E {A=\"ok\"}} export = (N?.E.A.toString)()", "\"ok\""),
                List.of("class N {static x=1} namespace N {export const enum E {A=\"ok\"}} export = (N?.E.A.toString)() + N.E.A", "\"okok\""),
                List.of("class N {static x=1} namespace N {export const enum E {A=\"ok\"}} export = N.E?.A.toString()", "\"ok\""),
                List.of("const enum E{A=\"ok\"} export = [(E?.A.toString)(),eval(\"typeof E\")].join()", "\"ok,undefined\""),
                List.of("const enum E{A=\"ok\"} export = [E?.A.toString(),eval(\"typeof E\")].join()", "\"ok,undefined\""),
                List.of("const enum E{A=\"ok\"} export = [(E?.A.toString)?.(),eval(\"typeof E\")].join()", "\"ok,undefined\""),
                List.of("const enum E{A=\"ok\"} export = [(E?.A.toString as ()=>string)(),eval(\"typeof E\")].join()", "\"ok,undefined\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function f(x:ID<{n:typeof N, get():typeof N}>) { return (x?.n.E.A.toString)() } export = f({ n:N, get(){return N} })", "\"42\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function f(x:ID<{n:typeof N, get():typeof N}>) { return (x?.n.E.A.toString)?.() } export = f({ n:N, get(){return N} })", "\"42\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function f(x:ID<{n:typeof N, get():typeof N}>) { return x?.n.E.A } export = f({ n:N, get(){return N} })", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function f(x:ID<{n:typeof N, get():typeof N}>) { return x?.n.E.A.toString() } export = f({ n:N, get(){return N} })", "\"42\""),
                List.of("const enum E { A=42 } export = E?.A.toString()", "\"42\""),
                List.of("namespace N { export const enum E { A=42 } } export = N.E?.A.toString()", "\"42\""),
                List.of("declare const enum E { A=42 } export = E?.A.toString()", "\"42\""),
                List.of("const enum E { A=42 } export = (E?.A.toString)?.()", "\"42\""),
                List.of("namespace N { export const enum E { A=42 } } export = (N.E?.A.toString)?.()", "\"42\""),
                List.of("declare const enum E { A=42 } export = (E?.A.toString)?.()", "\"42\""),
                List.of("const enum E { A=42 } export = (E?.A.toString)!()", "\"42\""),
                List.of("namespace N { export const enum E { A=42 } } export = (N.E?.A.toString)!()", "\"42\""),
                List.of("declare const enum E { A=42 } export = (E?.A.toString)!()", "\"42\""),
                List.of("const enum E { A=42 } export = E?.A.toString?.()", "\"42\""),
                List.of("namespace N { export const enum E { A=42 } } export = N.E?.A.toString?.()", "\"42\""),
                List.of("declare const enum E { A=42 } export = E?.A.toString?.()", "\"42\""),
                List.of("const enum E { A=42 } export = E?.A.valueOf()", "42"),
                List.of("namespace N { export const enum E { A=42 } } export = N.E?.A.valueOf()", "42"),
                List.of("declare const enum E { A=42 } export = E?.A.valueOf()", "42"),
                List.of("const enum E { A=-2 } export = E?.A.toString()", "\"-2\""),
                List.of("const enum E { A=\"str\" } export = E?.A.toString()", "\"str\""),
                List.of("const enum E { A=42 } export = E?.A[\"toString\"]()", "\"42\""),
                List.of("const enum E { A=42 } export = E?.A?.toString()", "\"42\"")));
    }

    @Test
    public void testCommonJsConstantEnumsOfPassedNamespacesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N { export const enum E { A = 42 } export import F = E; } function get(k: \"E\" | \"F\") { return N[k].A } export = get(\"E\") + \",\" + get(\"F\")", "\"42,42\""),
                List.of("namespace N { export const enum E { A = 42 } export import F = E; export import H = F; } export = N[\"F\" as \"F\" | \"H\"].A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } function N() {} namespace N { export const enum name { A = 42 } export const x = 1 } export = read(N).name.A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class N {} namespace N { export const enum caller { A = 42 } export const x = 1 } export = read(N).caller.A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } namespace N { export const enum toString { A = 42 } export const x = 1 } export = read(N).toString.A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } function N() {} namespace N { export const enum bind { A = 42 } export const x = 1 } export = read(N).bind.A", "42"),
                List.of("function N() {} namespace N { export const enum name { A = 42 } export const x = 1 } export = [N].flat(0)[0].name.A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class N { static get g() { return read(this).E.A } } namespace N { export const enum E { A = 42 } export const x = 1 } export = N.g", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } let result = 0; class N { static set g(v: number) { result = read(this).E.A } } namespace N { export const enum E { A = 42 } export const x = 1 } N.g = 1; export = result", "42"),
                List.of("class N { static get g() { return this } } namespace N { export const enum E { A = 42 } export const x = 1 } export = [N.g].flat()[0].E.A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class N {} namespace N { export const enum E { A = 42 } export const x = 1 } export = read(N.prototype.constructor as typeof N).E.A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } function N() {} namespace N { export const enum E { A = 42 } export const x = 1 } export = read(N.prototype.constructor as typeof N).E.A", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } export const x = 1 } export = [N.prototype.constructor as typeof N].flat(0)[0].E.A", "42"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } class Other { m() { return this } } export = Object.hasOwn(N, \"E\")", "false"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } class Other { m() { return this } } export = Reflect.ownKeys(N).includes(\"E\")", "false"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class Base { static E: { A: number } = { A: 9 } } class N extends Base {} namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } function view(c: typeof Base) { return c.E.A } export = view(N)", "9"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class Base { static E: any = () => 9 } class N extends Base {} namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } function view(c: typeof Base) { return c.E() } export = view(N)", "9"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class Base { static get E(): unknown { return 9 } } class N extends Base {} namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } function view(c: typeof Base) { return c.E } export = view(N)", "9"),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class N { static seen = \"E\" in this } namespace N { export const enum E { A = 42 } export const x = 1 } function get(o: typeof N) { return read(o).E.A } export = [N.seen, get(N)].join()", "\"false,42\""),
                List.of("function read<T>(value: T): NoInfer<T> { return value } class N { static seen = Object.hasOwn(this, \"E\") } namespace N { export const enum E { A = 42 } export const x = 1 } function get(o: typeof N) { return read(o).E.A } export = [N.seen, get(N)].join()", "\"false,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; } function get(k: \"E\" | \"F\") { return N[k].A } export = get(\"E\") + \",\" + get(\"F\")", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export import H = F; } export = N[\"F\" as \"F\" | \"H\"].A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export namespace M { export const enum E { A = 42 } export const y = 1 } export import M2 = M } function get(k: \"M\" | \"M2\") { return N[k].E.A } export = get(\"M\") + \",\" + get(\"M2\")", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export namespace M { export const enum E { A = 42 } export import F = E; export const y = 1 } export import M2 = M } function get(k: \"M\" | \"M2\", l: \"E\"|\"F\") { return N[k][l].A } export = get(\"M\", \"E\") + \",\" + get(\"M2\", \"F\")", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export namespace M { export const enum E { A = 42 } export import F = E; } export import M2 = M; } function get(k: \"M\" | \"M2\", l: \"E\"|\"F\") { return N[k][l].A } export = get(\"M\", \"E\") + \",\" + get(\"M2\", \"F\")", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export const x = 1 } function read<T>(v: T): Id<T> { return v } function get(k: \"E\" | \"F\") { return read(N)[k].A } export = get(\"E\") + \",\" + get(\"F\")", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export const x = 1 } function get<K extends \"E\" | \"F\">(k: K) { return N[k].A } export = get(\"E\") + \",\" + get(\"F\")", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export const x = 1 } const o = { E: \"E\", F: \"F\" } as const; export = (Object.keys(o) as (keyof typeof o)[]).map(k => N[k].A).join()", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = \"a\" } export import F = E; export const x = 1 } for (const k of [\"E\", \"F\"] as const) N[k].A.length; export = N[(\"E\" as \"E\" | \"F\")][\"A\"]", "\"a\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export const x = 1 } function get(k?: \"E\" | \"F\") { return N[k!]?.A } export = get(\"E\") + \",\" + get(\"F\")", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export const x = 1 } let c = 0; function k(): \"E\" | \"F\" { c++; return \"E\" } export = [N[k()].A, c].join()", "\"42,0\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export const x = 1 } type K = \"E\" | \"F\"; class C<T extends K> { constructor(public k: T) {} get() { return N[this.k].A } } export = new C(\"E\").get() + \",\" + new C(\"F\").get()", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export import F = E; export const x = 1 } function get<K extends \"E\" | \"F\", T extends typeof N>(k: K, t: T) { return t[k].A } export = get(\"E\", N) + \",\" + get(\"F\", N)", "\"42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; namespace N { export const enum E { A = 42 } export const enum G { A = 7 } export const x = 1 } function get<K extends \"E\" | \"G\">(k: K) { return N[k].A } let r; try { r = get(\"E\") } catch (e) { r = \"error\" } export = r", "\"error\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } function N() {} namespace N { export const enum name { A = 42 } export const x = 1 } export = read(N).name.A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N {} namespace N { export const enum caller { A = 42 } export const x = 1 } export = read(N).caller.A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } namespace N { export const enum toString { A = 42 } export const x = 1 } export = read(N).toString.A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } function N() {} namespace N { export const enum bind { A = 42 } export const x = 1 } export = [read(N).bind.A, (N as any).bind(null).name].join()", "\"42,bound N\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } function N() {} namespace N { export const enum name { A = 42 } export const x = 1 } class M {} namespace M { export const enum name { B = 1, A = 2 } } enum P { q } namespace P { export const enum name { A = 3 } } export = [read(N)?.name.A, read(M).name.B, read(M).name.A, read(P).name.A, read(N as any).name, read({name: {A: 5}}).name.A, (N as any).name].join()", "\"42,1,2,3,N,5,N\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } function N() {} namespace N { export const enum name { A = 42 } export const enum E { A = 1 } export const x = 1 } function get<K extends keyof typeof N>(k: Id<K>) { return read(N)[k] } const k = (x: \"name\" | \"E\"): Id<\"name\"> => x as \"name\"; export = [read(N)[k(\"name\")].A].join()", "\"42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { static get g() { return read(this).E.A } } namespace N { export const enum E { A = 42 } export const x = 1 } export = N.g", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } let result = 0; class N { static set g(v: number) { result = read(this).E.A } } namespace N { export const enum E { A = 42 } export const x = 1 } N.g = 1; export = result", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; class N { static get g(): Id<typeof N> { return this } } namespace N { export const enum E { A = 42 } export const x = 1 } export = N.g.E.A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class B { static get g() { return read(this as unknown as typeof N).E.A } } class N extends B {} namespace N { export const enum E { A = 42 } export const x = 1 } export = N.g", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } const k = \"g\"; class N { static get [k]() { return read(this).E.A } } namespace N { export const enum E { A = 42 } export const x = 1 } export = N[k]", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N {} namespace N { export const enum E { A = 42 } export const x = 1 } export = read(N.prototype.constructor as typeof N).E.A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } function N() {} namespace N { export const enum E { A = 42 } export const x = 1 } export = read(N.prototype[\"constructor\"] as typeof N).E.A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { m() { return read(this.constructor as typeof N).E.A } } namespace N { export const enum E { A = 42 } export const x = 1 } export = N.prototype.m()", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { } namespace N { export const enum E { A = 42 } export const x = 1 } const p = N.prototype; export = read(p.constructor as typeof N).E.A", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } class Other { m() { return this } } export = [Object.hasOwn(N, \"E\"), Reflect.ownKeys(N).includes(\"E\"), \"E\" in N, JSON.stringify(N), Object.keys(N)].join()", "\"false,false,false,{\\\"x\\\":1},x\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class Base { static E: { A: number } = { A: 9 } } class N extends Base {} namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } function view(c: typeof Base) { return c.E.A } export = [view(N), unused(N)].join()", "\"9,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class Base { static E: any = () => 9 } class N extends Base {} namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } function view(c: typeof Base) { return c.E() } export = [view(N), unused(N)].join()", "\"9,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } let count = 0; class Base { static get E(): unknown { count++; return 9 } } class N extends Base {} namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } function view(c: typeof Base) { return c.E } export = [unused(N), count, view(N), count].join()", "\"42,0,9,1\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class Base { } (Base as any).E = { A: 9 }; class N extends Base {} namespace N { export const enum E { A = 42 } export const x = 1 } function unused(o: typeof N) { return read(o).E.A } function view(c: any) { return c.E.A } export = [view(N), unused(N)].join()", "\"9,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { static seen = \"E\" in this } namespace N { export const enum E { A = 42 } export const x = 1 } function get(o: typeof N) { return read(o).E.A } export = [N.seen, get(N)].join()", "\"false,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { static seen = Object.hasOwn(this, \"E\"); static v: number = get(this); static { Object.freeze(this) } } namespace N { export const enum E { A = 42 } } function get(o: typeof N) { return read(o).E.A } export = [N.seen, N.v, get(N)].join()", "\"false,42,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { static v = 1; static w: string = get(this) } namespace N { export const enum E { A = 42, B = 1 } export import F = E; export const x = 1 } class D extends N { static w: string = [super.w, get(D)].join() } function get(o: typeof N): string { return [read(o).E.A, read(o).F.B].join() } export = [N.w, D.w].join()", "\"42,1,42,1,42,1\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { static #x = 1; static m() { return this.#x } static get y() { return this.m() } } namespace N { export const enum name { A = 42 } export const x = 1 } const k = (x: string): Id<\"name\"> => x as \"name\"; export = [read(N)[k(\"name\")].A, N.y].join()", "\"42,1\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class Base {} class N extends Base { } namespace N { export const enum E { A = 42 } export const x = 1 } Object.setPrototypeOf(N, { E: { A: 9 } }); export = [(N as any).E.A, read(N).E.A].join()", "\"9,42\""),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } class N { static valueOf() { return read(this).E.A } } namespace N { export const enum E { A = 42 } export const x = 1 } export = +N", "42"),
                List.of("import type { Any, Id, Num, Str } from \"./t\"; function read<T>(value: T): Id<T> { return value as Id<T> } function N() {} namespace N { export const enum E { A = 42 } export const x = 1 } N.f = function (this: any) { return read(this as typeof N).E.A }; export = N.f()", "42")));
    }

    @Test
    public void testCommonJsConstantEnumsOfReceivedNamespacesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("function u(o: any): Unknown { return o } const t = (f: any) => { try { return f() } catch (e: any) { return e.name } }; namespace N { export const enum E { A = 42 } export function m(this: any) { return this === undefined ? -1 : u(this)?.E?.A } export namespace M { export const enum E { A = 43 } export function m(this: any) { return u(this)?.E?.A } } export const o = { get g() { return u(N).E.A } } } export = [t(() => N.m()), t(() => (N.m)()), t(() => (N.m!)()), t(() => (N as any).m()), t(() => N[\"m\"]()), t(() => N[(\"m\" as any)]()), t(() => N?.m()), t(() => N.m?.()), t(() => N?.m?.()), t(() => N.m``), t(() => (N.m as any)``), t(() => N.m.call(N)), t(() => N.m.apply(N,[])), t(() => N.m.bind(N)()), t(() => Reflect.apply(N.m,N,[])), t(() => [N].map(n=>u(n).E.A)[0]), t(() => N.M.m()), t(() => N.M[\"m\"]()), t(() => new Proxy(N.m,{}).call(N)), t(() => N.o.g), t(() => u(() => N)().E.A), t(() => u(function* () { yield N })().next().value.E.A), t(() => u({ N }).N.E.A), t(() => u([N])[0].E.A), t(() => u(new Map([[1, N]])).get(1).E.A), t(() => u(true ? N : 0).E.A), t(() => u((0, N)).E.A), t(() => u(N || 0).E.A), t(() => u(N ?? 0).M.E.A), t(() => u(N!).E.A), t(() => u(<any>N).E.A), t(() => u(class { static n = N }).n.E.A), t(() => u(`${typeof N}`).length)]", "[42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,43,43,42,42,42,42,42,42,42,42,42,42,43,42,42,42,6]"),
                List.of("function u(o: any): Unknown { return o } const t = (f: any) => { try { return f() } catch (e: any) { return e.name } }; class N { static s(this: any) { return u(this).E.A } static get t() { return u(this).E.A } static f = () => u(this).E.A } namespace N { export const enum E { A = 42 } export function m(this: any) { return this === undefined ? -1 : u(this)?.E?.A } export namespace M { export const enum E { A = 43 } export function m(this: any) { return u(this)?.E?.A } } export const o = { get g() { return u(N).E.A } } } export = [t(() => N.m()), t(() => (N.m)()), t(() => (N.m!)()), t(() => (N as any).m()), t(() => N[\"m\"]()), t(() => N[(\"m\" as any)]()), t(() => N?.m()), t(() => N.m?.()), t(() => N?.m?.()), t(() => N.m``), t(() => (N.m as any)``), t(() => N.m.call(N)), t(() => N.m.apply(N,[])), t(() => N.m.bind(N)()), t(() => Reflect.apply(N.m,N,[])), t(() => [N].map(n=>u(n).E.A)[0]), t(() => N.M.m()), t(() => N.M[\"m\"]()), t(() => new Proxy(N.m,{}).call(N)), t(() => N.o.g), t(() => u(() => N)().E.A), t(() => u(function* () { yield N })().next().value.E.A), t(() => u({ N }).N.E.A), t(() => u([N])[0].E.A), t(() => u(new Map([[1, N]])).get(1).E.A), t(() => u(true ? N : 0).E.A), t(() => u((0, N)).E.A), t(() => u(N || 0).E.A), t(() => u(N ?? 0).M.E.A), t(() => u(N!).E.A), t(() => u(<any>N).E.A), t(() => u(class { static n = N }).n.E.A), t(() => u(`${typeof N}`).length), t(() => N.s()), t(() => N.t), t(() => N.f()), t(() => u(class extends N {}).E.A)]", "[42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,43,43,42,42,42,42,42,42,42,42,42,42,43,42,42,42,8,42,42,42,42]"),
                List.of("function u(o: any): Unknown { return o } const t = (f: any) => { try { return f() } catch (e: any) { return e.name } }; function N(this: any) { return this }; namespace N { export const enum E { A = 42 } export function m(this: any) { return this === undefined ? -1 : u(this)?.E?.A } export namespace M { export const enum E { A = 43 } export function m(this: any) { return u(this)?.E?.A } } export const o = { get g() { return u(N).E.A } } } export = [t(() => N.m()), t(() => (N.m)()), t(() => (N.m!)()), t(() => (N as any).m()), t(() => N[\"m\"]()), t(() => N[(\"m\" as any)]()), t(() => N?.m()), t(() => N.m?.()), t(() => N?.m?.()), t(() => N.m``), t(() => (N.m as any)``), t(() => N.m.call(N)), t(() => N.m.apply(N,[])), t(() => N.m.bind(N)()), t(() => Reflect.apply(N.m,N,[])), t(() => [N].map(n=>u(n).E.A)[0]), t(() => N.M.m()), t(() => N.M[\"m\"]()), t(() => new Proxy(N.m,{}).call(N)), t(() => N.o.g), t(() => u(() => N)().E.A), t(() => u(function* () { yield N })().next().value.E.A), t(() => u({ N }).N.E.A), t(() => u([N])[0].E.A), t(() => u(new Map([[1, N]])).get(1).E.A), t(() => u(true ? N : 0).E.A), t(() => u((0, N)).E.A), t(() => u(N || 0).E.A), t(() => u(N ?? 0).M.E.A), t(() => u(N!).E.A), t(() => u(<any>N).E.A), t(() => u(class { static n = N }).n.E.A), t(() => u(`${typeof N}`).length)]", "[42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,43,43,42,42,42,42,42,42,42,42,42,42,43,42,42,42,8]"),
                List.of("function u(o: any): Unknown { return o } const t = (f: any) => { try { return f() } catch (e: any) { return e.name } }; enum N { X } namespace N { export const enum E { A = 42 } export function m(this: any) { return this === undefined ? -1 : u(this)?.E?.A } export namespace M { export const enum E { A = 43 } export function m(this: any) { return u(this)?.E?.A } } export const o = { get g() { return u(N).E.A } } } export = [t(() => N.m()), t(() => (N.m)()), t(() => (N.m!)()), t(() => (N as any).m()), t(() => N[\"m\"]()), t(() => N[(\"m\" as any)]()), t(() => N?.m()), t(() => N.m?.()), t(() => N?.m?.()), t(() => N.m``), t(() => (N.m as any)``), t(() => N.m.call(N)), t(() => N.m.apply(N,[])), t(() => N.m.bind(N)()), t(() => Reflect.apply(N.m,N,[])), t(() => [N].map(n=>u(n).E.A)[0]), t(() => N.M.m()), t(() => N.M[\"m\"]()), t(() => new Proxy(N.m,{}).call(N)), t(() => N.o.g), t(() => u(() => N)().E.A), t(() => u(function* () { yield N })().next().value.E.A), t(() => u({ N }).N.E.A), t(() => u([N])[0].E.A), t(() => u(new Map([[1, N]])).get(1).E.A), t(() => u(true ? N : 0).E.A), t(() => u((0, N)).E.A), t(() => u(N || 0).E.A), t(() => u(N ?? 0).M.E.A), t(() => u(N!).E.A), t(() => u(<any>N).E.A), t(() => u(class { static n = N }).n.E.A), t(() => u(`${typeof N}`).length)]", "[42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,42,43,43,42,42,42,42,42,42,42,42,42,42,43,42,42,42,6]")));
    }

    @Test
    public void testCommonJsConstantEnumsOfReservedNamesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("class N {} namespace N { export const enum E { A=42 } } class Reflect {} function f(globalThis: number) {} function read(x: ID<typeof N>) { return x.E.A } export = [read(N),Reflect.name].join();", "\"42,Reflect\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } class WeakMap {} const globalThis=0; export = [read(N), WeakMap.name].join();", "\"42,WeakMap\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } class WeakMap {} function g(globalThis:any){} export = [read(N), WeakMap.name].join();", "\"42,WeakMap\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } function WeakMap() {} function g(globalThis:any){} export = [read(N), WeakMap.name].join();", "\"42,WeakMap\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } const WeakMap=()=>1; function g(globalThis:any){} export = [read(N), WeakMap.name].join();", "\"42,WeakMap\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } const WeakMap=class {}; function g(globalThis:any){} export = [read(N), WeakMap.name].join();", "\"42,WeakMap\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } class Reflect {} const globalThis=0; export = [read(N), Reflect.name].join();", "\"42,Reflect\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } function Reflect() {} function g(globalThis:any){} export = [read(N), Reflect.name].join();", "\"42,Reflect\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } const Reflect=()=>1; function g(globalThis:any){} export = [read(N), Reflect.name].join();", "\"42,Reflect\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x: ID<typeof N>) { return x.E.A } const Reflect=class {}; function g(globalThis:any){} export = [read(N), Reflect.name].join();", "\"42,Reflect\""),
                List.of("var Reflect=class {}; function f(globalThis:any){} class N {} namespace N {export const enum E {A=42}} function read(x:ID<typeof N>){return x.E.A} export = [read(N),eval(\"Reflect\") === Reflect].join();", "\"42,true\""),
                List.of("var Reflect=class {}; function f(){const globalThis=0} class N {} namespace N {export const enum E {A=42}} function read(x:ID<typeof N>){return x.E.A} export = [read(N),eval(\"Reflect\") === Reflect].join();", "\"42,true\""),
                List.of("var WeakMap=class {}; function f(globalThis:any){} class N {} namespace N {export const enum E {A=42}} function read(x:ID<typeof N>){return x.E.A} export = [read(N),eval(\"WeakMap\") === WeakMap].join();", "\"42,true\""),
                List.of("let Reflect=class {}; function f(globalThis:any){} class N {} namespace N {export const enum E {A=42}} function read(x:ID<typeof N>){return x.E.A} export = [read(N),eval(\"Reflect\") === Reflect].join();", "\"42,true\""),
                List.of("const Reflect=class {}; function f(globalThis:any){} class N {} namespace N {export const enum E {A=42}} function read(x:ID<typeof N>){return x.E.A} export = [read(N),eval(\"Reflect\") === Reflect].join();", "\"42,true\""),
                List.of("const WeakMap=class {}; function f(){const globalThis=0} class N {} namespace N {export const enum E {A=42}} function read(x:ID<typeof N>){return x.E.A} export = [read(N),eval(\"WeakMap\") === WeakMap].join();", "\"42,true\"")));
    }

    @Test
    public void testCommonJsConstantEnumsOfUnknownObjectsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N {export const enum E{A=42} export const v=1} function f(o:Unknown,k?:Unknown){return [o.E.A,o.E?.A,o?.E.A,(o?.E).A,o['E']['A'],o[k].A,o?.[k].A]} export=[f(N,'E'),f({E:{A:1}},'E'),Object.keys(N)]", "[[42,42,42,42,42,42,42],[1,1,1,1,1,1,1],[\"v\"]]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} function f(o:Unknown,k:()=>string){return [o?.E.A,o?.n.E.A.toFixed(),o?.[k()].A]} export=f(null,()=>{throw Error('unexpected')})", "[null,null,null]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} function f(o:Unknown){return [o?.n.E.A.toFixed(1),o.n?.E.A,o?.m().E.A,o?.m?.().E.A,o.g?.().E.A]} export=f({n:N,m(){return this.n}})", "[\"42.0\",42,42,42,null]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} function f(o:Unknown){try{return o?.n.E.A.toFixed()}catch(e){return (e as Error).name}} export=[f({}),f({n:{}}),f({n:{E:{}}})]", "[\"TypeError\",\"TypeError\",\"TypeError\"]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} let i=0; function get():Unknown{i++;return N} const a=get().E.A,b=(i++,get())[(i++,'E' as Unknown)].A; export=[a,b,i]", "[42,42,4]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} Object.freeze(N); function f(o:Unknown){return o.E.A} export=[f(N),f({E:{A:1}}),Object.keys(N),JSON.stringify(N),{...N}]", "[42,1,[\"v\"],\"{\\\"v\\\":1}\",{\"v\":1}]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} Object.freeze(N); function f(o:Unknown){return o.E.A} export=[N.v,f({E:{A:1}}),Object.getOwnPropertyNames(N),'E' in N]", "[1,1,[\"v\"],false]"),
                List.of("namespace N {export const v=1} Object.freeze(N); namespace N {export const enum E{X=41} export const enum E{A=X+1} export import V=E; export declare const enum D{A=3}} function f(o:Unknown,k?:Unknown){return [o.E.A,o.V.A,o.D.A]} export=f(N)", "[42,42,3]"),
                List.of("namespace P {namespace Q {export const enum E{A=42} export const q=1} namespace R.S {export const enum E{A=7} export const s=1} export const get=(k:unknown):Unknown=>k?Q:R.S} function f(o:Unknown,k?:Unknown){return o.E.A} export=[f(P.get(1)),f(P.get(0)),Object.keys(P.get(1))]", "[42,7,[\"q\"]]"),
                List.of("namespace N.M {export const enum E{A=42} export const v=1} function f(o:Unknown,k?:Unknown){return o.E.A} export=[f(N.M),f({E:{A:1}})]", "[42,1]"),
                List.of("const r=f({E:{A:1}}); function f(o:Unknown){return o.E.A} namespace N.M {export const enum E{A=42} export const v=1} export=[r,f(N.M)]", "[1,42]"),
                List.of("declare namespace X {const enum E{A=42} const x:number} function f(o:Unknown,k?:Unknown){return o.E.A} export=f({E:{A:1}})", "1"),
                List.of("declare namespace X {const enum E{A=42} const x:number} let i=0; Object.defineProperty(globalThis,'X',{get(){i++;return {}}}); function f(o:Unknown){return o.E.A} export=[f({E:{A:1}}),i]", "[1,0]"),
                List.of("const r=f({E:{A:1}}); class N{} namespace N {export const enum E{A=42}} function f(o:Unknown){return o.E.A} export=[r,f(N),Object.keys(N)]", "[1,42,[]]"),
                List.of("const r=f(N); function N(){} namespace N {export const enum E{A=42}} function f(o:Unknown){return o.E.A} export=[r,Object.keys(N)]", "[42,[]]"),
                List.of("enum N{X} namespace N {export const enum E{A=42}} function f(o:Unknown){return o.E.A} export=[f(N),Object.keys(N)]", "[42,[\"0\",\"X\"]]"),
                List.of("class N{static {Object.freeze(this)}} namespace N {export const enum E{A=42}} function f(o:Unknown){return o.E.A} export=f({E:{A:1}})", "1"),
                List.of("namespace N {export const enum E{A=42} export const v=1} class C{} function f(o:Unknown){return [o.E.A,o.E?.A]} export=[f(N),f(Object.assign(()=>0,{E:{A:1}})),f({E:{A:1}})]", "[[42,42],[1,1],[1,1]]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} class M{static x=N} class D extends M{} function f(o:Unknown){return o.x.E.A} export=f(D)", "42"),
                List.of("namespace N {export const enum E{A=42} export const v=1} let i=0; const t=(g:()=>unknown)=>{try{return g()}catch(e){return (e as Error).name}}; function k(){i++;return 'E'} function f(o:Unknown){return [t(()=>(o?.[k()])!.A),t(()=>(o?.[k()])?.A),t(()=>delete o?.E.A.x),t(()=>o.E?.A.x),t(()=>o.E?.A!.x)]} export=[f(null),f({E:{}}),f({}),f(N),i]", "[[\"TypeError\",null,true,\"TypeError\",\"TypeError\"],[null,null,\"TypeError\",\"TypeError\",\"TypeError\"],[\"TypeError\",null,\"TypeError\",null,null],[\"TypeError\",null,true,null,null],6]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} const m=Object.assign(function(this:any){return {E:{A:this.x}}},{bind:()=>()=>0}); function f(o:Unknown){return [o.f?.().E.A,(o.f satisfies unknown)?.().E.A]} export=[f({x:9,f:m}),Object.keys(N)]", "[[9,9],[\"v\"]]"),
                List.of("namespace N {export const enum E{A=42,f=1} export const v=1} function f(o:Unknown){return [o.E.f(),o.E.f?.(),o.E.f`x`,(o.E.f)()]} export=f({E:{k:7,f(){return this.k}}})", "[7,7,7,7]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} function f(o:Unknown){o.E.A=5;o.E.A++;[o.E.B]=[o.E.A];delete o.E.A;return o} export=f({E:{A:1}})", "{\"E\":{\"B\":6}}"),
                List.of("namespace N {export const enum E{A=42} export const v=1} const Reflect=1; function f(o:Unknown){return [o?.E.A.toFixed(),Reflect]} export=f(N)", "[\"42\",1]"),
                List.of("namespace N {export const enum E{A='use strict'} export const v=1} function f(o:Unknown){o.E.A;return typeof o.E.A} export=f(N)", "\"string\""),
                List.of("namespace N {export const enum E{A=42} export const v=1} class C{n:Unknown=N; f(){return this.n.E.A} static g(v=new C().n.E.A){return v}} function* g(o:Unknown){yield o.E.A} export=[new C().f(),C.g(),...g(N)]", "[42,42,42]"),
                List.of("namespace N {export const enum E{A=42} export const v=1} const first=<V>(a:V,b:unknown)=>a; export=[[1].reduce(first,N).E.A,Object.keys(N)]", "[42,[\"v\"]]")));
    }

    @Test
    public void testCommonJsConstantEnumsOfUntouchedObjectsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("function N() {} namespace N { export const enum name { A = 42 } } const retained = N; let calls = 0; function read<T>(o: T & { name: { A: number } }) { return o.name.A } const p = new Proxy({ name: { A: 9 } }, { getPrototypeOf() { throw Error() } }); export = [read(p), calls].join()", "\"9,0\""),
                List.of("function N() {} namespace N { export const enum name { A = 42 } } const retained = N; let calls = 0; function read<T>(o: T & { name: { A: number } }) { return o.name.A } const p = new Proxy({ name: { A: 9 } }, { getPrototypeOf() { calls++; return null } }); export = [read(p), calls].join()", "\"9,0\""),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Object.setPrototypeOf(N, new Proxy({}, { getPrototypeOf() { throw Error() } })); export = read(N)", "42"),
                List.of("class N { static #a = 9; static get g() { return { A: this.#a } } } namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof N, k: \"name\" | \"g\") { return o[k].A } export = read(N, \"g\")", "9"),
                List.of("class N { static get g() { return { A: this === N ? 9 : 0 } } } namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof N, k: \"name\" | \"g\") { return o[k].A } export = read(N, \"g\")", "9"),
                List.of("class N { static g = { A: 9 } } namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof N, k: \"name\" | \"g\") { return o[k].A } export = [read(N, \"name\")]", "[null]"),
                List.of("class N { static get x(): () => number { return function(this: typeof N) { return read(this) } } } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.x()", "42"),
                List.of("class N { static get x(): () => number { return function(this: typeof N) { return read(this) } } } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.x?.()", "42"),
                List.of("class N { static get x(): () => number { return f } } function f(this: typeof N) { return read(this) } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.x()", "42"),
                List.of("class N { static x(): number { return 1 } } (N.x) = function(this: typeof N) { return read(this) }; namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.x()", "42"),
                List.of("class N { static x(): number { return 1 } } (N.x as Function) = function(this: typeof N) { return read(this) }; namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.x()", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = read(N.valueOf() as typeof N)", "42"),
                List.of("function N() {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = read(N.prototype.valueOf().constructor as typeof N)", "42"),
                List.of("class N {} namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof N): number { return o.name.A } export = read(new Proxy(N, {}))", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = read(N.bind(null))", "42"),
                List.of("function N() {} namespace N { export const enum toString { A = 42 } } function read<T>(o: T & typeof N): number { return o.toString.A } export = read(new Proxy(N, {}))", "42"),
                List.of("let count = 0; class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T extends typeof N>(o: T & typeof N) { return (count++, o).E.A } export = [read(N), count].join()", "\"42,0\""),
                List.of("let count = 0; class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T extends typeof N>(o: T & { x: number }) { return (count++, o).E.A } export = [read(N), count].join()", "\"42,0\""),
                List.of("let count = 0; class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T extends typeof N>(o: T extends object ? T : never) { return (count++, o).E.A } export = [read(N), count].join()", "\"42,0\""),
                List.of("enum N { val = read(N) } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.val", "42"),
                List.of("enum N { val = read(N) } namespace N { export const enum toString { A = 42 } } function read<T>(o: T & typeof N): number { return o.toString.A } export = N.val", "42"),
                List.of("class N {} namespace N { export const enum name { A = 42 } } function read<T>(o: { n: T & typeof N }) { return o?.n.name.A } export = read({ n: N })", "42"),
                List.of("class N {} namespace N { export const enum toString { A = 42 } } function read<T>(o: { n: T & typeof N }) { return o?.n?.toString.A } export = read({ n: N })", "42"),
                List.of("class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Object.is(N, N); export = Object.hasOwn(N, \"E\")", "false"),
                List.of("class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Array.isArray(N); export = Object.hasOwn(N, \"E\")", "false"),
                List.of("class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Object.getOwnPropertyDescriptor(N, \"x\"); export = Object.hasOwn(N, \"E\")", "false"),
                List.of("namespace N { export const x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Object.defineProperty(N, \"E\", { value: { A: 9 } }); export = read(N)", "42"),
                List.of("namespace N { export const x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Reflect.deleteProperty(N, \"E\"); export = read(N)", "42"),
                List.of("namespace N { export const x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = read({ ...N })", "42"),
                List.of("class Base { static E = { A: 9 } } class N extends Base {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof Base) { return o.E.A } export = read(N)", "9"),
                List.of("class Base { static name = { A: 9 } } class N extends Base {} namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof Base) { return o.name.A } export = [read(N)]", "[null]"),
                List.of("class Base { static E = { A: 9 } } class N extends Base {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof Base) { return o.E.A } class Sub extends N {} export = read(Sub)", "9"),
                List.of("class Base { static name = { A: 9 } } class N extends Base {} namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof Base) { return o.name.A } class Sub extends N {} export = [read(Sub)]", "[null]"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Object.setPrototypeOf(N, null); export = read(N)", "42"),
                List.of("class N { static #a = 9; static get g() { return { A: this.#a } } } namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof N, k: \"g\") { return o[k].A } export = read(N, \"g\")", "9"),
                List.of("class N { static g = { A: 9 } } namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof N, k: \"name\" | \"g\") { return o[k].A } export = read(N, \"g\")", "9"),
                List.of("class N { static g = { A: 9 } } namespace N { export const enum name { A = 42 } } function read<T>(o: T & typeof N, k: \"name\") { return o[k].A } export = read(N, \"name\")", "42"),
                List.of("class N { static get x(): () => number { return function(this: typeof N) { return read(this) } } } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.x.call(N)", "42"),
                List.of("class N { static x(): number { return 1 } } N.x = function(this: typeof N) { return read(this) }; namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = N.x()", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = read(N.prototype.constructor as typeof N)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = read(new Proxy(N, {}))", "42"),
                List.of("let count = 0; class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T extends typeof N>(o: T) { return (count++, o).E.A } export = [read(N), count].join()", "\"42,0\""),
                List.of("class N {} namespace N { export const enum name { A = 42 } } function read<T>(o: { n: T & typeof N }) { return o.n?.name.A } export = read({ n: N })", "42"),
                List.of("class N { static x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } Object.keys(N); export = Object.hasOwn(N, \"E\")", "false"),
                List.of("namespace N { export const x = 1 } namespace N { export const enum E { A = 42 } } function read<T>(o: T & typeof N): number { return o.E.A } export = read(N)", "42")));
    }

    @Test
    public void testCommonJsConstantEnumsOfWrappedObjectsAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("const o = [{ E: { A: 9 } }].map(Object.seal)[0]; const r = o.E.A; class N {} namespace N { export const enum E { A = 42 } export const v = 1 } export = r", "9"),
                List.of("const o = [{ E: { A: 9 } }].map(Object.seal)[0]; const r = o.E.A; class N {} namespace N.M { export const enum E { A = 42 } export const v = 1 } export = r", "9"),
                List.of("const o = [undefined as { E: { A: number } } | undefined].map(Object.seal)[0]; const r = o?.E.A; namespace N { export const enum E { A = 42 } export const v = 1 } export = String(r)", "\"undefined\""),
                List.of("const o = [undefined as { E: { A: number } } | undefined].map(Object.seal)[0]; let r; try { r = o!.E.A } catch (e) { r = (e as Error).name } namespace N { export const enum E { A = 42 } export const v = 1 } export = r", "\"TypeError\""),
                List.of("declare namespace P { const enum E { A = 7 } const v: number } let i = 0; Object.defineProperty(globalThis, \"P\", { get() { ++i; return { v: 1 } } }); const o = [{ E: { A: 9 } }].map(Object.seal)[0]; export = [o.E.A, i]", "[9,0]"),
                List.of("namespace P { export namespace N { export const enum E { A = 42 } export const v = 1 } } let i = 0; const x = P.N; Object.defineProperty(P, \"N\", { get() { ++i; return x } }); const o = [{ E: { A: 9 } }].map(Object.seal)[0]; export = [o.E.A, i]", "[9,0]"),
                List.of("namespace P { export namespace N { export const enum E { A = 42 } export const v = 1 } } Object.defineProperty(P, \"N\", { get() { throw new Error() } }); const o = [{ E: { A: 9 } }].map(Object.seal)[0]; export = o.E.A", "9"),
                List.of("declare namespace P { const enum E { A = 7 } const v: number } namespace N { export const enum E { A = 42 } export const v = 1 } Object.defineProperty(globalThis, \"P\", { value: N }); const o = [N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } declare namespace P { const enum E { A = 7 } const v: number } Object.defineProperty(globalThis, \"P\", { value: N }); const o = [P].map(Object.seal)[0]; export = o.E.A", "7"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [new Proxy(N, {})].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ ...N }].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [Object.assign({}, N)].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ ...N }].map(Object.seal)[0]; export = String(o.E?.A)", "\"42\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ E: { A: 7 } } as unknown as typeof N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } const o = [N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("function N() {} namespace N { export const enum E { A = 42 } } const o = [N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("enum N { B } namespace N { export const enum E { A = 42 } } const o = [N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } let i = 0; const w = [{ get n() { i++; return N } }].map(Object.seal)[0]; export = [w.n.E.A, i]", "[42,0]"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } let i = 0; function k(): \"E\" { i++; return \"E\" } const o = [N].map(Object.seal)[0]; export = [o[k()].A, i]", "[42,0]"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } let i = 0; function k(): \"E\" { i++; return \"E\" } const o = [null as { E: { A: number } } | null].map(Object.seal)[0]; try { (o?.[k()])!.A } catch {} export = i", "0"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } let i = 0; function k(): \"E\" { i++; return \"E\" } const o = [null as { E: { A: number } } | null].map(Object.seal)[0]; try { (o?.[k()])?.A } catch {} export = i", "0"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ E: {} as any }].map(Object.seal)[0]; let r; try { r = String(o.E?.A.x) } catch (e) { r = (e as Error).name } export = r", "\"TypeError\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ E: {} as any }].map(Object.seal)[0]; let r; try { r = String(o.E?.A()) } catch (e) { r = (e as Error).name } export = r", "\"TypeError\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ E: {} as any }].map(Object.seal)[0]; let r; try { r = String(o?.E?.A.toString()) } catch (e) { r = (e as Error).name } export = r", "\"TypeError\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } type T = { E?: { A: { x: number } } }; const o = [{} as T].map(Object.seal)[0]; export = String(o.E?.A!.x)", "\"undefined\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } type T = { E?: { A: { x: number } } }; const o = [{} as T].map(Object.seal)[0]; export = String(o?.E?.A!.x)", "\"undefined\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } type T = { E?: { A: { x: number } } }; const o = [{} as T].map(Object.seal)[0]; export = String((o?.E)?.A!.x)", "\"undefined\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } type T = { E: { A: { x?: number } } }; const o = [null as T & { n: T } | null].map(Object.seal)[0]; export = delete o?.E.A.x", "true"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } type T = { E: { A: { x?: number } } }; const o = [null as T & { n: T } | null].map(Object.seal)[0]; export = delete o?.n.E.A.x", "true"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const f = Object.assign(() => ({ E: { A: 9 } }), { bind: () => () => ({ E: { A: 10 } }) }); const o = [{ f }].map(Object.seal)[0]; export = o.f?.().E.A", "9"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } let i = 0; const o = [{ f: 1 as any }].map(Object.seal)[0]; try { o.f?.(++i).E.A } catch {} export = i", "1"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const f = new Proxy(() => ({ E: { A: 9 } }), { get(t, p) { if (p === \"bind\") throw new Error(); return Reflect.get(t, p) } }); const o = [{ f }].map(Object.seal)[0]; export = o.f?.().E.A", "9"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ x: 9, f<T>() { return { E: { A: this.x } } } }].map(Object.seal)[0]; export = (o.f as typeof o.f)?.().E.A", "9"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ x: 9, f<T>() { return { E: { A: this.x } } } }].map(Object.seal)[0]; export = (o.f satisfies typeof o.f)?.().E.A", "9"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ x: 9, f<T>() { return { E: { A: this.x } } } }].map(Object.seal)[0]; export = (o.f<number>)?.().E.A", "9"),
                List.of("class N {} namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ E: { A: 9 } }].map(Object.seal)[0]; export = o.E.A", "9"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [undefined as { E: { A: number } } | undefined].map(Object.seal)[0]; export = String(o?.E.A)", "\"undefined\""),
                List.of("declare namespace P { const enum E { A = 7 } const v: number } const o = [{ E: { A: 9 } }].map(Object.seal)[0]; export = o.E.A", "9"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } declare namespace P { const enum E { A = 7 } const v: number } Object.defineProperty(globalThis, \"P\", { value: N }); const o = [N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const v = 1 } namespace N { export const enum E { A = 42 } } const o = [N].map(Object.seal)[0]; export = o.E.A", "42"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } let i = 0; function k(): \"E\" { i++; return \"E\" } export = [N[k()].A, i]", "[42,0]"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } let i = 0; function k(): \"E\" { i++; return \"E\" } const o = [null as { E: { A: number } } | null].map(Object.seal)[0]; try { o?.[k()].A } catch {} export = i", "0"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ E: {} as any }].map(Object.seal)[0]; export = String(o.E?.A?.x)", "\"undefined\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } type T = { E?: { A: { x: number } } }; const o = [{} as T].map(Object.seal)[0]; export = String(o.E?.A.x)", "\"undefined\""),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } type T = { E: { A: { x?: number } } }; const o = [null as T & { n: T } | null].map(Object.seal)[0]; export = delete o?.E.A?.x", "true"),
                List.of("namespace N { export const enum E { A = 42 } export const v = 1 } const o = [{ x: 9, f<T>() { return { E: { A: this.x } } } }].map(Object.seal)[0]; export = o.f?.().E.A", "9")));
    }

    @Test
    public void testCommonJsEnumEvaluationScopes() throws Exception {
        assertCommonJsResults(List.of(
                List.of("declare const N_1:number; (globalThis as any)['N_'+(0+1)]=74; namespace N { const N=1; export const value=eval('N_'+(0+1))===74 } export = N.value;", "true"),
                List.of("declare const N_1:number; (globalThis as any).N_1=74; namespace N { const N=1; export const value=eval(['N',1].join('_')) } export = N.value;", "74"),
                List.of("class N{} namespace N { export const enum E { A=42 } export const v=1 } const P=new Proxy(class {},{getPrototypeOf(){throw Error()}}); function make(b:any){function key(){if(b!==P)make(P);return 'x'}return class extends b {[key()](){}}} function read(x:ID<typeof N>){return x.E.A} export = [read(make(N)),read(N)];", "[42,42]"),
                List.of("class N{} namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} function make(C=class extends N {}){return C} class X{D=class extends N {}} export = [read(make()),make().name,read(new X().D),new X().D.name];", "[42,\"C\",42,\"D\"]")));
    }

    @Test
    public void testCommonJsEnumsOfChangedPrototypesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("let seen=''; Object.defineProperty(Object.prototype,'enumerable',{__proto__:null,get(this:any){delete this.value;this.set=()=>{seen=typeof E};return true}} as any); Object.defineProperty(Object.prototype,'A',{value:5}); enum E{A=1} export = seen", "\"object\""),
                List.of("let seen=''; const k=['define','Property'].join(''); Object.getOwnPropertyDescriptor(Object,k)!.value(Object.prototype,'1',{set(){seen=typeof E}}); enum E{A=1} export = seen", "\"object\""),
                List.of("let seen=''; const k=['define','Property'].join(''); const o={__proto__:Reflect,f(){return super['g'+'et'](Object,k)}}; o.f()(Object.prototype,'A',{set(){seen=typeof E}}); enum E{A=1} export = seen", "\"object\""),
                List.of("let seen=\"\";(Object.prototype as any).set=()=>{seen=typeof E}; Object.defineProperty(Object.prototype, \"A\", {[\"__proto__\"]:null} as any); enum E{A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object.prototype, \"A\", {get enumerable(){delete (this as any).value;return true},value:true,set(v){seen=typeof E}}); enum E{A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\";const k=[\"define\",\"Property\"].join(\"\");const g=Reflect.get; g(Object,k)(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\";const g=(()=>0).constructor as any;g(\"return Object['define' + 'Property']\")()(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E{A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(globalThis.Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(globalThis.Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const O=Object; Object.defineProperty(O.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const O=Object; Object.defineProperty(O.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const {prototype:p}=Object; Object.defineProperty(p,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const {prototype:p}=Object; Object.defineProperty(p,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object[\"getPrototypeOf\"]({}),\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object[\"getPrototypeOf\"]({}),\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(({}).constructor.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(({}).constructor.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object.prototype.valueOf(),\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object.prototype.valueOf(),\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object.getPrototypeOf({}),\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; Object.defineProperty(Object.getPrototypeOf({}),\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const {defineProperty}=Object; defineProperty(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const put=Reflect[\"define\"+\"Property\" as \"defineProperty\"]; put(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; (Object as any)[\"define\"+\"Property\"](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const o:any=Object; o.defineProperty({}, \"z\", {}, Object.defineProperty(Object.prototype,\"A\",{set(){seen=typeof E}})); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const o:any=Object; o.defineProperty({}, \"z\", {}, Object.defineProperty(Object.prototype,\"1\",{set(){seen=typeof E}})); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; (Object.prototype as any).set=function(){seen=typeof E}; Object.defineProperty(Object.prototype,\"A\",{}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; (Object.prototype as any).set=function(){seen=typeof E}; Object.defineProperty(Object.prototype,\"1\",{}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=[\"define\",\"Property\"].join(\"\"); const {Object:Obj}=globalThis; (Obj as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=[\"define\",\"Property\"].join(\"\"); function put(o:any){return o[K]} put(Object)(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=[\"define\",\"Property\"].join(\"\"); const obj={C:Object}; (obj.C as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=[\"define\",\"Property\"].join(\"\"); const use=()=>Object;(use() as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=[\"define\",\"Property\"].join(\"\"); const Obj=true ? Object : Reflect; (Obj as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=[\"define\",\"Property\"].join(\"\"); const Obj=Object;(Obj as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=[\"define\",\"Property\"].join(\"\"); (Object as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=\"define\".concat(\"Property\"); const {Object:Obj}=globalThis; (Obj as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=\"define\".concat(\"Property\"); function put(o:any){return o[K]} put(Object)(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=\"define\".concat(\"Property\"); const obj={C:Object}; (obj.C as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=\"define\".concat(\"Property\"); const use=()=>Object;(use() as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=\"define\".concat(\"Property\"); const Obj=true ? Object : Reflect; (Obj as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=\"define\".concat(\"Property\"); const Obj=Object;(Obj as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const K=\"define\".concat(\"Property\"); (Object as any)[K](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); (Object.prototype as any)[[\"__define\",\"Setter__\"].join(\"\")](\"A\",function(){seen=typeof E}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); (Object.prototype as any)[[\"__define\",\"Setter__\"].join(\"\")](\"1\",function(){seen=typeof E}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const {Object:Obj}=globalThis; (Obj as any)[k](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const {Object:Obj}=globalThis; (Obj as any)[k](Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const Obj=true?Object:Reflect; (Obj as any)[k](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const Obj=true?Object:Reflect; (Obj as any)[k](Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const Obj=()=>Object; (Obj() as any)[k](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const Obj=()=>Object; (Obj() as any)[k](Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); function put(o:any){return o[k]} put(Object)(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); function put(o:any){return o[k]} put(Object)(Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const o=[Object]; (o[0] as any)[k](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const o=[Object]; (o[0] as any)[k](Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const obj={C:Object}; (obj.C as any)[k](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const k:any=[\"define\",\"Property\"].join(\"\"); const obj={C:Object}; (obj.C as any)[k](Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[(Object as any).k=key](Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[(Object as any).k=key](Object.prototype,\"1\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[(Object as any).k=key](Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[(Object as any).k=key](Object.prototype,\"1\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); const o:any=Object; (o as any)[o.k=key](Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); const o:any=Object; (o as any)[o.k=key](Object.prototype,\"1\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); const o:any=Object; (o as any)[o.k=key](Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); const o:any=Object; (o as any)[o.k=key](Object.prototype,\"1\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[key](Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[key](Object.prototype,\"1\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[key](Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; const key=[\"define\",\"Property\"].join(\"\"); (Object as any)[key](Object.prototype,\"1\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Property']\")(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Property']\")(Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Property']\")(Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Property']\")(Object.prototype,\"1\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Property']\")(Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Property']\")(Object.prototype,\"1\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object.define\\\\u0050roperty\")(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object.define\\\\u0050roperty\")(Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object.define\\\\u0050roperty\")(Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object.define\\\\u0050roperty\")(Object.prototype,\"1\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object.define\\\\u0050roperty\")(Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object.define\\\\u0050roperty\")(Object.prototype,\"1\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object['define' .concat('Property')]\")(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object['define' .concat('Property')]\")(Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object['define' .concat('Property')]\")(Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object['define' .concat('Property')]\")(Object.prototype,\"1\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object['define' .concat('Property')]\")(Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object['define' .concat('Property')]\")(Object.prototype,\"1\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Propert'+'y']\")(Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Propert'+'y']\")(Object.prototype,\"1\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Propert'+'y']\")(Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Propert'+'y']\")(Object.prototype,\"1\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Propert'+'y']\")(Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; eval(\"Object['define' + 'Propert'+'y']\")(Object.prototype,\"1\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; (Object as any)[`define\\u0050roperty`](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; (Object as any)[`define\\u0050roperty`](Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; (Object as any)[`define\\u0050roperty`](Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; (Object as any)[`define\\x50roperty`](Object.prototype,\"A\",{set(){seen=typeof E}}); enum E {A=1} export = seen+String(E);", "\"object[object Object]\""),
                List.of("let seen=\"\"; (Object as any)[`define\\x50roperty`](Object.prototype,\"A\",{set(){eval(\"E=123\")}}); enum E {A=1} export = seen+String(E);", "\"123\""),
                List.of("let seen=\"\"; (Object as any)[`define\\x50roperty`](Object.prototype,\"A\",{set(){eval(\"E=null\")}}); enum E {A=1} export = seen+String(E);", "\"null\""),
                List.of("let seen=\"\"; (Object.prototype as any)[`s\\u0065t`]=function(){seen=typeof E}; Object.defineProperty(Object.prototype, \"A\", {}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; eval(\"Object.prototype.s\\\\u0065t=function(){seen=typeof E}\"); Object.defineProperty(Object.prototype, \"A\", {}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let seen=\"\"; eval(\"Object.prototype.set=function(){seen=typeof E}\"); Object.defineProperty(Object.prototype, \"A\", {}); enum E {A=1} export = seen;", "\"object\""),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); ((0,eval)(\"Object['define'+'Property']\") as Loose)(Object.prototype,\"A\",{configurable:true,set(){log(typeof E)}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"object\",\"[object Object],undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); ((0,eval)(\"Object['define'+'Property']\") as Loose)(Object.prototype,\"1\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"1\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); (Function(\"return Object['define'+'Property']\")() as Loose)(Object.prototype,\"A\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); ((()=>{}).constructor(\"return Object['define'+'Property']\")() as Loose)(Object.prototype,\"A\",{configurable:true,set(){log(typeof E)}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"object\",\"[object Object],undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); ((()=>{}).constructor(\"return Object['define'+'Property']\")() as Loose)(Object.prototype,\"1\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"1\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); ((Object as Loose)[K] as Loose)(Object.prototype,\"A\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); (Object.values(Object.getOwnPropertyDescriptors(Object)).find(d=>d.value?.name===K)!.value as Loose)(Object.prototype,\"A\",{configurable:true,set(){log(typeof E)}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"object\",\"[object Object],undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); (Object.values(Object.getOwnPropertyDescriptors(Object)).find(d=>d.value?.name===K)!.value as Loose)(Object.prototype,\"1\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"1\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); (globalThis[\"ev\"+\"al\"](\"Object.defin\"+\"eProperty\") as Loose)(Object.prototype,\"A\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); ((Object as Loose)[\"define\".concat(\"Property\")] as Loose)(Object.prototype,\"A\",{configurable:true,set(){log(typeof E)}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"object\",\"[object Object],undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); ((Object as Loose)[\"define\".concat(\"Property\")] as Loose)(Object.prototype,\"1\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"1\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); (Object[\"defineProperty\"] as Loose)(Object.prototype,\"A\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); (Object[\"define\\u0050roperty\"] as Loose)(Object.prototype,\"A\",{configurable:true,set(){log(typeof E)}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"A\"]; export = out;", "[\"object\",\"[object Object],undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const K=[\"define\",\"Property\"].join(\"\"); (Object[\"define\\u0050roperty\"] as Loose)(Object.prototype,\"1\",{configurable:true,set(){eval(\"E=null\")}}); enum E {A=1} log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose)[\"1\"]; export = out;", "[\"null,undefined\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const F=()=>log(typeof E); (Object.prototype as Loose)[\"s\"+\"et\"]=F; try{Object.defineProperty(Object.prototype,\"A\",{configurable:true,get(){return 1}})}catch(e){log((e as Error).name)} enum E {A=1} delete (Object.prototype as Loose).set; log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose).A; export = out;", "[\"object\",\"[object Object],1\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const F=()=>log(typeof E); eval(\"Object.prototype.set=F\"); try{Object.defineProperty(Object.prototype,\"A\",{[\"value\"]:1,writable:true})}catch(e){log((e as Error).name)} enum E {A=1} delete (Object.prototype as Loose).set; log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose).A; export = out;", "[\"TypeError\",\"[object Object],1\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; const F=()=>log(typeof E); (Object.prototype as Loose)[\"s\"+\"et\"]=F; try{Object.defineProperty(Object.prototype,\"A\",{value:1,writable:true})}catch(e){log((e as Error).name)} enum E {A=1} delete (Object.prototype as Loose).set; log(String(E),(E as Loose)?.A); delete (Object.prototype as Loose).A; export = out;", "[\"TypeError\",\"[object Object],1\"]")));
    }

    @Test
    public void testCommonJsEnumsWithCalculatedMembersAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("declare const v:number; function inc(o:typeof N=N):number{return o.A+1} function get():number{return N.A+1} const before=()=>get(); Object.defineProperty(globalThis,\"v\",{get}); enum N{A=2,B=get()} export=N.B", "3"),
                List.of("declare const v:number; function inc(o:typeof N=N):number{return o.A+1} function get():number{return N.A+1} const before=()=>get(); Object.defineProperty(globalThis,\"v\",{get}); enum N{A=2,B=before()} export=N.B", "3"),
                List.of("declare const v:number; function inc(o:typeof N=N):number{return o.A+1} function get():number{return N.A+1} const before=()=>get(); Object.defineProperty(globalThis,\"v\",{get}); enum N{A=2,B=v} export=N.B", "3"),
                List.of("declare const v:number; function inc(o:typeof N=N):number{return o.A+1} function get():number{return N.A+1} const before=()=>get(); Object.defineProperty(globalThis,\"v\",{get}); enum N{A=2,B=N.A + 1} export=N.B", "3"),
                List.of("declare const v:number; function inc(o:typeof N=N):number{return o.A+1} function get():number{return N.A+1} const before=()=>get(); Object.defineProperty(globalThis,\"v\",{get}); enum N{A=2,B=N[\"A\"]+1} export=N.B", "3"),
                List.of("declare const v:number; function inc(o:typeof N=N):number{return o.A+1} function get():number{return N.A+1} const before=()=>get(); Object.defineProperty(globalThis,\"v\",{get}); enum N{A=2,B=inc(N)} export=N.B", "3"),
                List.of("declare const v:number; function inc(o:typeof N=N):number{return o.A+1} function get():number{return N.A+1} const before=()=>get(); Object.defineProperty(globalThis,\"v\",{get}); enum N{A=2,B=inc()} export=N.B", "3"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = get() } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = get(N) } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = v } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = get(N)+1 } namespace N { export const enum E { A=42 } } export = N.X", "43"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = v+1 } namespace N { export const enum E { A=42 } } export = N.X", "43"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = 0+get() } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = v+get() } namespace N { export const enum E { A=42 } } export = N.X", "84"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get(n:typeof N=N):number {return read(n)} Object.defineProperty(globalThis, \"v\", {get:()=>get()}); enum N { X = get(N) + get(N) } namespace N { export const enum E { A=42 } } export = N.X", "84"),
                List.of("function read(x:ID<typeof N>) { return x.E.A } const value:()=>number=()=>read(N); enum N { F=1, X = value() } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("function read(x:ID<typeof N>) { return x.E.A } const value:()=>number=()=>N.X; enum N { F=1, X = value() } namespace N { export const enum E { A=42 } } export = [N.X]", "[null]"),
                List.of("function read(x:ID<typeof N>) { return x.E.A } const value:()=>number=()=>read(N) | 0; enum N { F=1, X = value() } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get():number {return read(N)} Object.defineProperty(globalThis, \"v\", {get}); enum N { X = v } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get():number {return read(N)} Object.defineProperty(globalThis, \"v\", {get}); enum N { X = +v } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get():number {return read(N)} Object.defineProperty(globalThis, \"v\", {get}); enum N { X = v+1 } namespace N { export const enum E { A=42 } } export = N.X", "43"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get():number {return read(N)} Object.defineProperty(globalThis, \"v\", {get}); enum N { X = (v) } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get():number {return read(N)} Object.defineProperty(globalThis, \"v\", {get}); enum N { X = get() } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("declare const v:number; function read(x:ID<typeof N>) { return x.E.A } function get():number {return read(N)} Object.defineProperty(globalThis, \"v\", {get}); enum N { X = 0 + get() } namespace N { export const enum E { A=42 } } export = N.X", "42"),
                List.of("function g() { const NaN={ valueOf():number{return E.A} }; enum E{A=2,B=+NaN} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let NaN={ valueOf():number{return E.A} }; enum E{A=2,B=+NaN} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { const Infinity={ valueOf():number{return E.A} }; enum E{A=2,B=+Infinity} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let Infinity={ valueOf():number{return E.A} }; enum E{A=2,B=+Infinity} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { const undefined={ valueOf():number{return E.A} }; enum E{A=2,B=+undefined} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let undefined={ valueOf():number{return E.A} }; enum E{A=2,B=+undefined} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { const obj={ valueOf():number{return E.A} }; enum E{A=2,B=+obj} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let obj={ valueOf():number{return E.A} }; enum E{A=2,B=+obj} const r=E.B; return r;} export = g();", "2"),
                List.of("let seen=0; function get(){seen=E.A;return {x:0}} enum E {A=2,B=get().x=3} export = seen;", "2"),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=get().x=3} export = [r,x,E.B].join();", "\"2,0,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=get()[\"x\"]=3} export = [r,x,E.B].join();", "\"2,0,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o.x=3} export = [r,x,E.B].join();", "\"2,0,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o[\"x\"]=3} export = [r,x,E.B].join();", "\"2,0,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=get().x+=3} export = [r,x,E.B].join();", "\"2,0,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o.x+=3} export = [r,x,E.B].join();", "\"2,0,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o.x ||= 3} export = [r,x,E.B].join();", "\"2,0,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o.x ??= 3} export = [r,x,E.B].join();", "\"2,0,0\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o.x &&= 3} export = [r,x,E.B].join();", "\"2,0,0\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=x=3} export = [r,x,E.B].join();", "\"-1,3,3\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o.x++} export = [r,x,E.B].join();", "\"2,0,0\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=o.x=E.A} export = [r,x,E.B].join();", "\"2,0,2\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=+o.x} export = [r,x,E.B].join();", "\"2,0,0\""),
                List.of("let r=-1; let x=0; const o={set x(v:number){ r=E.A }, get x():number{ r=E.A; return 0 }}; function get(){r=E.A; return {x:0}} const v={valueOf(){ r=E.A; return 7 }}; enum E {A=2, B=+get().x} export = [r,x,E.B].join();", "\"2,0,0\""),
                List.of("function g() { const NaN={ [Symbol.toPrimitive]():number{return E.A} }; enum E{A=2,B=+NaN} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let NaN={ valueOf():number{return E.A} }; enum E{A=2,B=+NaN} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let NaN={ toString():string{return String(E.A)} }; enum E{A=2,B=+NaN} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { const Infinity={ [Symbol.toPrimitive]():number{return E.A} }; enum E{A=2,B=+Infinity} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let Infinity={ valueOf():number{return E.A} }; enum E{A=2,B=+Infinity} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let Infinity={ toString():string{return String(E.A)} }; enum E{A=2,B=+Infinity} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { const undefined={ [Symbol.toPrimitive]():number{return E.A} }; enum E{A=2,B=+undefined} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let undefined={ valueOf():number{return E.A} }; enum E{A=2,B=+undefined} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let undefined={ toString():string{return String(E.A)} }; enum E{A=2,B=+undefined} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { const obj={ [Symbol.toPrimitive]():number{return E.A} }; enum E{A=2,B=+obj} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let obj={ valueOf():number{return E.A} }; enum E{A=2,B=+obj} const r=E.B; return r;} export = g();", "2"),
                List.of("function g() { let obj={ toString():string{return String(E.A)} }; enum E{A=2,B=+obj} const r=E.B; return r;} export = g();", "2"),
                List.of("let seen=\"\"; Object.defineProperty(Object.prototype, \"A\", {set(){seen=typeof E}}); enum E {A=1} export = seen;", "\"object\""),
                List.of("let r=\"\"; Object.defineProperty(Object.prototype, \"A\", {set(v){r=typeof E}}); function f(){return 2} enum E { A=1,B=f() } export = r;", "\"object\""),
                List.of("let r=\"\"; Object.defineProperty(Object.prototype, \"A\", {set(v){r=typeof E}}); function f(){return 2} enum E { A=1,B=+A } export = r;", "\"object\""),
                List.of("let r=\"\"; Object.defineProperty(Object.prototype, \"1\",{set(v){r=typeof E}}); function f(){return 2} enum E { A=1,B=f() } export = r;", "\"object\""),
                List.of("let r=\"\"; Object.defineProperty(Object.prototype, \"1\",{set(v){r=typeof E}}); function f(){return 2} enum E { A=1,B=+A } export = r;", "\"object\""),
                List.of("let r=\"\"; Object.defineProperty(Object.prototype, \"A\", {set(v){r=typeof E},get(){return 3}}); function f(){return 2} enum E { A=1,B=f() } export = r;", "\"object\""),
                List.of("let r=\"\"; Object.defineProperty(Object.prototype, \"A\", {set(v){r=typeof E},get(){return 3}}); function f(){return 2} enum E { A=1,B=+A } export = r;", "\"object\"")));
    }

    @Test
    public void testCommonJsGlobalBindingsAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setModuleKind(Swc4jModuleKind.Cjs).setSourceMap(Swc4jSourceMapOption.None);
        String original = "module.exports === exports && Object.keys(exports).length === 0 && reads === 0";
        for (var row : List.of(
                List.of("declare global{namespace Intl{interface Collator{extra?:42}}} import V=Intl.Collator; export=V", "module.exports === Intl.Collator"),
                List.of("declare global{namespace Reflect{type ownKeys=string}} import V=Reflect.ownKeys; export=V", "module.exports === Reflect.ownKeys"),
                List.of("namespace N{export type A=string} import Intl=N.A; import V=Intl.Collator; export=V", "module.exports === Intl.Collator"),
                List.of("namespace N{export interface A{}} import Reflect=N.A; import V=Reflect.get; export=V", "module.exports === Reflect.get"),
                List.of("namespace N{export const A={get CollatorOptions(){reads++;throw Error('read')}}} import Intl=N.A; import V=Intl.CollatorOptions; export=V", original),
                List.of("namespace N{export class A{static get DateConstructor(){reads++;throw Error('read')}}} import globalThis=N.A; import V=globalThis.DateConstructor; export=V", original),
                List.of("declare global{namespace globalThis{namespace N{type K=string}}} import V=globalThis.globalThis.N.K; export=V", original),
                List.of("declare global{namespace globalThis{type K=string}} import V=globalThis.globalThis.Date; export=V", "module.exports === Date"),
                List.of("type globalThis=string; export=globalThis", original),
                List.of("type Intl=string; export=Intl", original),
                List.of("interface Reflect{} export=Reflect", original),
                List.of("const Intl={get CollatorOptions(){reads++;throw Error('read')}}; import V=Intl.CollatorOptions; export=V", original),
                List.of("const globalThis={get Record(){reads++;return 42}}; import V=globalThis.Record; export=V", original),
                List.of("declare global {namespace Date {namespace T {type K=string}}} import V=globalThis.Date.T.K; export=V", original),
                List.of("declare global {namespace Date {type T=string}} export=Date.now", "module.exports === Date.now"),
                List.of("type Date=string; export=Date", original),
                List.of("type Date=string; export=Date.name", "module.exports === 'Date'"),
                List.of("type Date=string; export=Date['name']", "module.exports === 'Date'"),
                List.of("interface Array<T>{} export=Array.length", "module.exports === 1"),
                List.of("type N=string; declare global{var N:{x:number}} export=N.x", "module.exports === 42"),
                List.of("const Intl=42; export=Intl", "module.exports === 42"),
                List.of("namespace Intl {export const CollatorOptions=42} import V=Intl.CollatorOptions; export=V", "module.exports === 42"))) {
            String js = swc4j.transpile(row.get(0), options).getCode();
            try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
                String script = "let reads=0; const exports={}, module={exports}; globalThis.N={x:42}; globalThis.Intl ??= {Collator:class Collator{}}; "
                        + "(function(module,exports){" + js + "\n})(module,exports); " + row.get(1);
                assertThat(runtime.getExecutor(script).executeBoolean()).as(row.get(0)).isTrue();
            }
        }
    }

    @Test
    public void testCommonJsNamespaceNamesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N { export class N {} export const a=N.name } export = N.a;", "\"N\""),
                List.of("namespace N { export function N(){} export const a=N.name } export = N.a;", "\"N\""),
                List.of("namespace N { export function N(){} export namespace N {export const A=42} export const a=N.name } export = N.a;", "\"N\""),
                List.of("namespace N { export class N {} export namespace N {export const A=42} export const a=N.name } export = N.a;", "\"N\""),
                List.of("namespace N { export enum N {A=42} export function f(){return eval(\"N.A\")} } Reflect.deleteProperty(N,\"N\"); export = N.f();", "42"),
                List.of("namespace N { export namespace N { export const A=42 } export function f(){return eval(\"N.A\")} } Reflect.deleteProperty(N,\"N\"); export = N.f();", "42"),
                List.of("namespace N { export class N {} export namespace N { export const A=42 } export function f(){return eval(\"N.A\")} } Reflect.deleteProperty(N,\"N\"); export = N.f();", "42"),
                List.of("namespace N { export function N(){} export namespace N {export const A=42} export function f(){return eval(\"N.A\")} } Reflect.deleteProperty(N,\"N\"); export = N.f();", "42"),
                List.of("namespace N { export enum N {A=42} export namespace N {export const B=8} export function f(){return eval(\"N.A\")} } Reflect.deleteProperty(N,\"N\"); export = N.f();", "42"),
                List.of("namespace N { export class N {} export const a=eval(\"typeof N\") } export = N.a;", "\"function\""),
                List.of("namespace N { export class N {} export const a=eval(\"N.name\") } export = N.a;", "\"N\""),
                List.of("namespace N { export function N(){} export const a=eval(\"typeof N\") } export = N.a;", "\"function\""),
                List.of("namespace N { export function N(){} export const a=eval(\"N.name\") } export = N.a;", "\"N\""),
                List.of("namespace N { export function N(){} export namespace N {export const A=42} export const a=eval(\"typeof N\") } export = N.a;", "\"function\""),
                List.of("namespace N { export function N(){} export namespace N {export const A=42} export const a=eval(\"N.name\") } export = N.a;", "\"N\""),
                List.of("namespace N { export function N(){} export namespace N {export const A=42} export const a=eval(\"N.A\") } export = N.a;", "42"),
                List.of("namespace N { export class N {} export namespace N {export const A=42} export const a=eval(\"typeof N\") } export = N.a;", "\"function\""),
                List.of("namespace N { export class N {} export namespace N {export const A=42} export const a=eval(\"N.name\") } export = N.a;", "\"N\""),
                List.of("namespace N { export class N {} export namespace N {export const A=42} export const a=eval(\"N.A\") } export = N.a;", "42"),
                List.of("namespace N { export enum N { A=42 } export const a=eval(\"N.A\") } export = N.a;", "42"),
                List.of("declare const N: any; const o = [typeof N]; namespace M { export class N {} export const a = { N }; } export = [M.a.N.name, Object.keys(M.a).join(), o[0]].join();", "\"N,N,undefined\""),
                List.of("namespace N { export const v = 1; export function f(N: number) { return N + v } } export = N.f(2);", "3"),
                List.of("enum E { A = (() => { class E {} return E.name.length })(), B = 2 } export = [E.A, E.B].join();", "\"1,2\""),
                List.of("declare const i: any; const f = () => { for (let i = 0; i < 1; i++) return eval('i') }; export = [typeof i, f()].join();", "\"undefined,0\""),
                List.of("declare const C: any; const f = () => { const C = class {}; return C.name }; export = [typeof C, f()].join();", "\"undefined,C\""),
                List.of("declare const E: number; namespace N { export enum E {A=42}  export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("declare global {var E:number} namespace N { export enum E {A=42}  export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("function h(){return typeof E} declare const E:number; namespace N { export enum E {A=42}  export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("declare const E:number; namespace N { export enum E { A=42 } export const a=eval(\"typeof E\") } export = [typeof E,N.a].join();", "\"undefined,object\""),
                List.of("declare const E: number; namespace N { namespace E {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("declare const E: number; namespace N { namespace E.X {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("declare const E: number; namespace N { export function E(){} export namespace E {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,function\""),
                List.of("declare global {var E:number} namespace N { namespace E {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("declare global {var E:number} namespace N { namespace E.X {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("declare global {var E:number} namespace N { export function E(){} export namespace E {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,function\""),
                List.of("function h(){return typeof E} declare const E:number; namespace N { namespace E {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("function h(){return typeof E} declare const E:number; namespace N { namespace E.X {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,object\""),
                List.of("function h(){return typeof E} declare const E:number; namespace N { export function E(){} export namespace E {export const A=42} export const a=E; export const r=eval(\"typeof E\") } export = [typeof E,N.r].join();", "\"undefined,function\""),
                List.of("declare const E:number; namespace N { export class E {} export const a=eval(\"E.A\") } export = [typeof E,N.a].join();", "\"undefined,\""),
                List.of("declare const E:number; namespace N { export function E(){} export const a=eval(\"E.A\") } export = [typeof E,N.a].join();", "\"undefined,\""),
                List.of("declare const E:number; namespace N { export function E(){} export namespace E {export const A=42} export const a=eval(\"E.A\") } export = [typeof E,N.a].join();", "\"undefined,42\""),
                List.of("declare const E:number; namespace N { export class E {} export namespace E {export const A=42} export const a=eval(\"E.A\") } export = [typeof E,N.a].join();", "\"undefined,42\""),
                List.of("declare const _a:number; namespace N { export class _a {} export const a=eval(\"typeof _a\") } export = [typeof _a,N.a].join();", "\"undefined,function\""),
                List.of("declare const _a:number; namespace N { export function _a(){} export const a=eval(\"typeof _a\") } export = [typeof _a,N.a].join();", "\"undefined,function\""),
                List.of("declare const _a:number; namespace N { export function _a(){} export namespace _a {export const A=42} export const a=eval(\"typeof _a\") } export = [typeof _a,N.a].join();", "\"undefined,function\""),
                List.of("declare const _a:number; namespace N { export class _a {} export namespace _a {export const A=42} export const a=eval(\"typeof _a\") } export = [typeof _a,N.a].join();", "\"undefined,function\""),
                List.of("declare const _a:number; namespace N { export enum _a { A=42 } export const a=eval(\"_a.name\") } export = [typeof _a,N.a].join();", "\"undefined,\""),
                List.of("declare const _addEnums:number; namespace N { export class _addEnums {} export const a=eval(\"_addEnums.name\") } export = [typeof _addEnums,N.a].join();", "\"undefined,_addEnums\""),
                List.of("declare const _addEnums:number; namespace N { export function _addEnums(){} export const a=eval(\"_addEnums.name\") } export = [typeof _addEnums,N.a].join();", "\"undefined,_addEnums\""),
                List.of("declare const _addEnums:number; namespace N { export function _addEnums(){} export namespace _addEnums {export const A=42} export const a=eval(\"_addEnums.name\") } export = [typeof _addEnums,N.a].join();", "\"undefined,_addEnums\""),
                List.of("declare const _addEnums:number; namespace N { export class _addEnums {} export namespace _addEnums {export const A=42} export const a=eval(\"_addEnums.name\") } export = [typeof _addEnums,N.a].join();", "\"undefined,_addEnums\""),
                List.of("declare const _addEnums:number; namespace N { export enum _addEnums { A=42 } export const a=eval(\"_addEnums.A\") } export = [typeof _addEnums,N.a].join();", "\"undefined,42\""),
                List.of("declare const C1:any; function C() {} function run(){ function C1() {} return eval(\"C1.name\") } export = [typeof C1,run()].join();", "\"undefined,C1\""),
                List.of("declare const C1:any; function C() {} function run(){ var C1=function(){}; return eval(\"C1.name\") } export = [typeof C1,run()].join();", "\"undefined,C1\""),
                List.of("declare const E1:any; function E() {} function run(){ function E1() {} return E1.name } export = [typeof E1,run()].join();", "\"undefined,E1\""),
                List.of("declare const E1:any; function E() {} function run(){ var E1=function(){}; return eval(\"E1.name\") } export = [typeof E1,run()].join();", "\"undefined,E1\""),
                List.of("declare const F1:any; function F() {} function run(){ function F1() {} return F1.name } export = [typeof F1,run()].join();", "\"undefined,F1\""),
                List.of("declare const F1:any; function F() {} function run(){ var F1=function(){}; return eval(\"F1.name\") } export = [typeof F1,run()].join();", "\"undefined,F1\""),
                List.of("declare const N1:any; function N() {} function run(){ function N1() {} return N1.name } export = [typeof N1,run()].join();", "\"undefined,N1\""),
                List.of("declare const N1:any; function N() {} function run(){ var N1=function(){}; return eval(\"N1.name\") } export = [typeof N1,run()].join();", "\"undefined,N1\""),
                List.of("declare const F11:any; function F() {} function run(){ function F11() {} return F11.name } export = [typeof F11,run()].join();", "\"undefined,F11\""),
                List.of("declare const F11:any; function F() {} function run(){ var F11=function(){}; return eval(\"F11.name\") } export = [typeof F11,run()].join();", "\"undefined,F11\""),
                List.of("declare const F12:any; function F() {} function run(){ function F12() {} return F12.name } export = [typeof F12,run()].join();", "\"undefined,F12\""),
                List.of("declare const F12:any; function F() {} function run(){ var F12=function(){}; return eval(\"F12.name\") } export = [typeof F12,run()].join();", "\"undefined,F12\""),
                List.of("declare const N1:any; namespace N {  function N1() {} export const value=[N1.name,eval(\"N1.name\")].join(); } export = [typeof N1,N.value].join();", "\"undefined,N1,N1\""),
                List.of("declare const N1:any; namespace N { const N=1; class N1 {} export const value=[N1.name,eval(\"N1.name\")].join(); } export = [typeof N1,N.value].join();", "\"undefined,N1,N1\""),
                List.of("declare const N1:any; namespace N { const N_1=1; const N1=()=>1; export const value=[N1.name,eval(\"N1.name\")].join(); } export = [typeof N1,N.value].join();", "\"undefined,N1,N1\""),
                List.of("declare const N1:any; namespace N { function f(N:number){return N} const { N1 }={ N1:()=>1 }; export const value=[N1.name,eval(\"N1.name\")].join(); } export = [typeof N1,N.value].join();", "\"undefined,N1,N1\""),
                List.of("declare const N1:any; namespace N {  var N1=function(){}; export const value=[N1.name,eval(\"N1.name\")].join(); } export = [typeof N1,N.value].join();", "\"undefined,N1,N1\""),
                List.of("(globalThis as any).N_1=7; namespace N { function f(N:string) {return N} export const value=eval(\"N_1\")===7 } export = N.value;", "true"),
                List.of("(globalThis as any).N_1=7; namespace N { class C {f(){return class N {}}} export const value=eval(\"N_1\")===7 } export = N.value;", "true"),
                List.of("(globalThis as any).N_1=7; namespace N { function f(){let N=1;return N} export const value=eval(\"N_1\")===7 } export = N.value;", "true"),
                List.of("(globalThis as any).Long_1=7; namespace Long { const f=class Long {}; export const value=eval(\"Long_1\")===7 } export = Long.value;", "true"),
                List.of("(globalThis as any).Long_1=7; namespace Long { function f(){return function Long(){}} export const value=eval(\"Long_1\")===7 } export = Long.value;", "true"),
                List.of("(globalThis as any).Long_1=7; namespace Long { function f(){let Long=1;return Long} export const value=eval(\"Long_1\")===7 } export = Long.value;", "true"),
                List.of("(globalThis as any).P_1=7; namespace P { const f=class P {}; export const value=eval(\"P_1\")===7 } export = P.value;", "true"),
                List.of("(globalThis as any).P_1=7; namespace P { function f(){return function P(){}} export const value=eval(\"P_1\")===7 } export = P.value;", "true"),
                List.of("(globalThis as any).P_1=7; namespace P { function f(){let P=1;return P} export const value=eval(\"P_1\")===7 } export = P.value;", "true"),
                List.of("namespace N { function f(){ return class N {} } export const value=eval(\"typeof N_1\") } export = N.value;", "\"undefined\""),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { class N{} export const value=eval(`N_\\x31`)===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { class N{} export const value=eval(\"N_\\\\u0031\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { class N{} export const value=eval(\"N_\"+\"1\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { function N(){} export const value=eval(\"N_\\\\u0031\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { function N(){} export const value=eval(`N_\\x31`)===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { function N(){} export const value=eval(\"N_\"+\"1\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { const N=1; export const value=eval(\"N_\\\\u0031\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { const N=1; export const value=eval(`N_\\x31`)===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { const N=1; export const value=eval(\"N_\"+\"1\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { export class N{} export const value=eval(\"N_\\\\u0031\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { export class N{} export const value=eval(`N_\\x31`)===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { export class N{} export const value=eval(\"N_\"+\"1\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { export function N(){} export const value=eval(\"N_\\\\u0031\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { export function N(){} export const value=eval(`N_\\x31`)===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { export function N(){} export const value=eval(\"N_\"+\"1\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { let N=1; export const value=eval(\"N_\\\\u0031\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { let N=1; export const value=eval(`N_\\x31`)===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { let N=1; export const value=eval(\"N_\"+\"1\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { class N {static x=1} export const value=eval(\"N_\\\\u0031\")===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { class N {static x=1} export const value=eval(`N_\\x31`)===74 } export = N.value;", "true"),
                List.of("(globalThis as any)[`N_\\x31`]=74; namespace N { class N {static x=1} export const value=eval(\"N_\"+\"1\")===74 } export = N.value;", "true"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; (globalThis as Loose)[\"N_1\"]=74; namespace N { class N{} export const value=eval(\"N_\"+\"1\")===74 } log(N.value); export = out;", "[\"true\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; (globalThis as Loose)[\"N_1\"]=74; namespace N { const N=1; export const value=eval(\"N_\"+\"1\")===74 } log(N.value); export = out;", "[\"true\"]"),
                List.of("const out:Loose[]=[]; const log=(...a:Loose[])=>{out.push(a.map(String).join())}; let c=0; const k=()=>{log(\"key\");return {toString(){log(\"ts\"+c++);return \"m\"}} as Loose}; (globalThis as Loose)[\"N_1\"]=74; namespace N { enum N{A} export const value=eval(\"N_\"+\"1\")===74 } log(N.value); export = out;", "[\"true\"]")));
    }

    @Test
    public void testCommonJsNamespaceVariablesAtRuntime() throws Exception {
        assertCommonJsResults(List.of(
                List.of("namespace N { export enum E { A=42 } export function read(){return E.A} } Object.defineProperty(N,\"E\",{value:{A:9}}); export = N.read();", "42"),
                List.of("let r=0; namespace N { export enum E {A=42} function f(){return 42} Reflect.deleteProperty(N,\"E\"); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E {A=42} function f(){return 42} Object.defineProperty(N,\"E\",{value:{A:9}}); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E {A=42} function f(){return 42} Object.defineProperty(N,\"E\",{get(){return {A:9}}}); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E {A=42} function f(){return 42} r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E {A=f()} function f(){return 42} Reflect.deleteProperty(N,\"E\"); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E {A=f()} function f(){return 42} Object.defineProperty(N,\"E\",{value:{A:9}}); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E {A=f()} function f(){return 42} Object.defineProperty(N,\"E\",{get(){return {A:9}}}); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E {A=f()} function f(){return 42} r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export namespace E {export const A=42} function f(){return 42} Reflect.deleteProperty(N,\"E\"); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export namespace E {export const A=42} function f(){return 42} Object.defineProperty(N,\"E\",{value:{A:9}}); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export namespace E {export const A=42} function f(){return 42} Object.defineProperty(N,\"E\",{get(){return {A:9}}}); r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export namespace E {export const A=42} function f(){return 42} r=E.A; } export = r;", "42"),
                List.of("let r=0; namespace N { export enum E { A=42, B=N.E.A+f() } function f(){Reflect.deleteProperty(N,\"E\");return E.A} r=E.B; } export = r;", "84"),
                List.of("let r=0; namespace N { export enum E { A=42, B=N.E.A+f() } function f(){Object.defineProperty(N,\"E\",{value:{A:9}});return E.A} r=E.B; } export = r;", "84"),
                List.of("let r=0; namespace N { export enum E { A=42, B=N.E.A+f() } function f(){return E.A} r=E.B; } export = r;", "84"),
                List.of("namespace N { export enum E { A=42, B=1 } function f(){return E.A} export function read(){return E.A} } Reflect.deleteProperty(N,\"E\"); export = N.read();", "42"),
                List.of("namespace N { export enum E { A=42, B=1 } function f(){return E.A} export function read(){return E.A} } Object.defineProperty(N,\"E\",{value:{A:9}}); export = N.read();", "42"),
                List.of("namespace N { export enum E { A=42, B=1 } function f(){return E.A} export function read(){return E.A} } export = N.read();", "42"),
                List.of("let r = \"\"; const run = (f: () => unknown) => { try { return f() } catch (e: any) { return e.name } }; namespace N { r += run(() => typeof E); export enum E { A = 1 } r += run(() => typeof E); } export = r", "\"ReferenceErrorobject\""),
                List.of("let r = \"\"; const run = (f: () => unknown) => { try { return f() } catch (e: any) { return e.name } }; namespace N { r += run(() => M.v); namespace M { export const v = 1 } r += run(() => M.v); } export = r", "\"ReferenceError1\""),
                List.of("namespace N { export enum E {A=42} Reflect.deleteProperty(N,\"E\");  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("namespace N { export enum E {A=42} export const f=()=>N.E.B; Reflect.deleteProperty(N,\"E\"); export enum E {B=7} export const g=()=>N.E.B; } export = [N.f(),N.g()].join()", "\"7,7\""),
                List.of("namespace N { export enum E {A=42} export const f=()=>N.E.A; Reflect.deleteProperty(N,\"E\"); export enum E {B=7} export const g=()=>N.E.A; } export = [N.f(),N.g()].join()", "\",\""),
                List.of("namespace N { export namespace E {export const A=42} export const f=()=>N.E.A; Reflect.deleteProperty(N,\"E\"); export enum E {B=7} export const g=()=>N.E.A; } export = [N.f(),N.g()].join()", "\",\""),
                List.of("namespace N { export namespace E {export const A=42} export const f=()=>N.E.B; Reflect.deleteProperty(N,\"E\"); export enum E {B=7} export const g=()=>N.E.B; } export = [N.f(),N.g()].join()", "\"7,7\""),
                List.of("namespace N { export enum E {A=42} Object.defineProperty(N,\"E\",{value:void 0});  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("namespace N { export enum E {A=42} Object.defineProperty(N,\"E\",{value:null});  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("namespace N { export enum E {A=42} Object.defineProperty(N,\"E\",{value:0});  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("namespace N { export namespace E {export const A=42} Reflect.deleteProperty(N,\"E\");  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("namespace N { export namespace E {export const A=42} Object.defineProperty(N,\"E\",{value:void 0});  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("namespace N { export namespace E {export const A=42} Object.defineProperty(N,\"E\",{value:null});  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("namespace N { export namespace E {export const A=42} Object.defineProperty(N,\"E\",{value:0});  export enum E {B=7}  } export = N.E.B;", "7"),
                List.of("enum E { A = 1 } Object.defineProperty(E, 'A', { value: 5 }); enum E { B = 2 } export = [E.A, E.B].join();", "\"5,2\""),
                List.of("let r = ''; namespace N { export enum E { A = 1 } } Reflect.deleteProperty(N, 'E'); namespace N { export enum E { B = 2 } r = Object.keys(E).join(); } export = r;", "\"2,B\"")));
    }

    @Test
    public void testCommonJsParseModes() throws Swc4jCoreException {
        String code = "import \"./dep7.mjs\";";
        for (var mediaType : List.of(Swc4jMediaType.Cjs, Swc4jMediaType.Cts)) {
            var options = new Swc4jTranspileOptions().setMediaType(mediaType).setSourceMap(Swc4jSourceMapOption.None);
            for (var mode : List.of(Swc4jParseMode.Program, Swc4jParseMode.Module)) {
                options.setParseMode(mode);
                if (mediaType == Swc4jMediaType.Cjs && mode == Swc4jParseMode.Program) {
                    assertThatThrownBy(() -> swc4j.transpile(code, options)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("module");
                } else {
                    assertThat(swc4j.transpile(code, options).getCode()).isEqualTo("\"use strict\";\nrequire(\"./dep7.mjs\");\n");
                }
            }
        }
    }

    @Test
    public void testCommonJsStrictMode() throws Swc4jCoreException {
        // The code of a module is strict, but the function around a CommonJS module is not.
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setSourceMap(Swc4jSourceMapOption.None);
        String function = "function f(this: any) { return this === undefined }";
        for (String code : List.of(function + " export = f();", "import x = require('x'); x(); " + function,
                "export import x = require('x'); " + function)) {
            assertThat(swc4j.transpile(code, options).getCode()).startsWith("\"use strict\";\n");
        }
        assertThat(swc4j.transpile("'use client'; 'use strict'; " + function + " export = f();", options).getCode())
                .startsWith("'use client';\n'use strict';\nfunction f() {").doesNotContain("\"use strict\"");
        assertThat(swc4j.transpile("'use client'; import x = require('x'); x();", options).getCode())
                .isEqualTo("'use client';\n\"use strict\";\nconst x = require(\"x\");\nx();\n");
        options.setModuleKind(Swc4jModuleKind.Cjs);
        assertThat(swc4j.transpile("import 'x'; export {}; f();", options).getCode())
                .isEqualTo("\"use strict\";\nrequire(\"x\");\nf();\n");
        // A script stays as it is.
        assertThat(swc4j.transpile(function + " f();", options).getCode()).startsWith("function f() {");
        assertThatThrownBy(() -> swc4j.transpile("export = 010;", options))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("strict mode");
    }

    @Test
    public void testDecoratorMetadataWithUnrelatedNames() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(true))
                .setSourceMap(Swc4jSourceMapOption.None);
        String code = "function d() {} class C { @d f(s: symbol) {} }";
        for (String unrelated : List.of("function g(Symbol, globalThis) {}", "type Symbol = 1; type globalThis = 1;",
                "function g(a = 1) { let Symbol, globalThis; }")) {
            assertThat(swc4j.transpile(unrelated + code, options).getCode())
                    .contains("\"design:paramtypes\", [\n    Symbol\n  ]");
        }
        assertThatThrownBy(() -> swc4j.transpile("const Symbol = 1, globalThis = 2;" + code, options))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("'Symbol'");
    }

    @Test
    public void testDecoratorSemanticsWithEcmaDecorators() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.JavaScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.Ecma()).setSourceMap(Swc4jSourceMapOption.None);
        String prefix = "const log = [], l = (text, value = text) => { log.push(String(text)); return value; }; "
                + "const d = () => {}, save = (_, c) => { access = c.access; }; let access; "
                + "const add = text => (_, c) => { c.addInitializer(function () { l(text); }); }; "
                + "const attempt = f => { try { return f(); } catch (e) { return e.name; } };\n";
        Map<String, String> codes = SimpleMap.of(
                // Each evaluation of a class has its own state, also in the head of a loop.
                "let i = 0; const all = []; const n = i => () => () => i; "
                        + "while (i < 2 && all.push(class { @n(i) x; })) i++; all.map(C => new C().x);",
                "0,1",
                // The name of a class has no value before the decorators ran, and does not change afterwards.
                "attempt(() => { @d class A { [(() => A)()]() {} } });",
                "ReferenceError",
                "@d class A { f() { return A; } } const B = A; A = 1; new B().f() === B;",
                "true",
                // The decorators are read before the base class and the keys.
                "let e = () => { l(1); }; @e class A extends (e = () => { l(2); }, Object) {} log;",
                "1",
                "attempt(() => { class C { @later m() {} [l('key')]() {} } const later = d; }) + log;",
                "ReferenceError",
                // The static code belongs to the final class.
                "const A = @(C => class extends C {}) class { static x = 1; static #y = 2; static #m() { return this.#y; } "
                        + "static { this.y = this; this.z = this.#m(); } }; [Object.hasOwn(A, 'x'), A.y === A, A.z];",
                "true,true,2",
                "@d class A { static { this.y = new.target; } } typeof A.y;",
                "undefined",
                "class P { static get n() { return this.name; } } "
                        + "@(C => class B extends C {}) class A extends P { static x = super.n; } A.x;",
                "B",
                // The base class can use the name, and another private member with the same name.
                "let f; class O { #p = g => { f = g; return Object; }; make() { return @d class A extends (this.#p(() => A)) { "
                        + "static #p = 7; static get() { return A.#p; } }; } } const R = new O().make(); [R.get(), f() === R];",
                "7,true",
                // The context has the key of the property.
                "const n = (_, c) => { l(typeof c.name + c.name); }; class C { @n [(1)]() {} @n ['a'] = 1; } log;",
                "string1,stringa",
                // Initializers run before the first field, or after their own field.
                "const n = (_, c) => { c.addInitializer(function () { this.n = 42; }); }; "
                        + "class C { @n m() {} #x = this.n; read() { return this.#x; } } new C().read();",
                "42",
                "class C { @add('init') x = l('x'); y = l('y'); @add('static init') static z = l('z'); static { l('block'); } } "
                        + "new C(); log;",
                "z,static init,block,x,init,y",
                "class P { constructor() { return P.only ??= {}; } } class C extends P { @add('init') m() {} } "
                        + "new C(); new C(); log;",
                "init,init",
                // The access goes through the object.
                "class C { @save #x() { return 42; } } [attempt(() => access.get({})), access.get(new C()).name];",
                "TypeError,#x",
                "class C { @save #x = 42; } [access.has(new C()), access.has({}), access.get(new C())];",
                "true,false,42",
                "class C { @save get x() { return 1; } } access.get({ x: 42 });",
                "42",
                // A decorator is called as a method of its object.
                "const o = { d() { l(this === o); }, get e() { l('get'); return this.d; } }; "
                        + "class C { @o.d m() {} @(l('o', o).e) n() {} } log;",
                "o,get,true,true",
                // A private method stays a method.
                "class B { m() { return 42; } } class A extends B { @d #m() { return super.m(); } get f() { return this.#m; } "
                        + "test() { return [this.#m(), this.f.name, Object.hasOwn(this.f, 'prototype')]; } } new A().test();",
                "42,#m,false",
                // Each of several methods with one name has its own decorators.
                "const n = v => { l(v()); }; class C { @n x() { return 1; } @n ['x']() { return 2; } } [log, new C().x()];",
                "1,2,2",
                "const n = v => { l(v()); }; class C { @n get x() { return 1; } x() { return 2; } } [log, new C().x()];",
                "1,2",
                // Names stay.
                "let count = 0; const o = { [(count++, 'C')]: @d class {}, [Symbol('s')]: @d class {} }; "
                        + "[o.C.name, o[Object.getOwnPropertySymbols(o)[0]].name, count];",
                "C,[s],1",
                "class C { @d x = () => 1; @d static y = class {}; @d #z = function () {}; z() { return this.#z.name; } } "
                        + "[new C().x.name, C.y.name, new C().z()];",
                "x,y,#z",
                // A decorator can only return a function, and only add initializers while it runs.
                "[1, null, {}].map(r => attempt(() => { class C { @(() => r) m() {} } }));",
                "TypeError,TypeError,TypeError",
                "let context; class C { @((_, c) => { context = c; }) m() {} } attempt(() => context.addInitializer(d));",
                "TypeError",
                // The proposal for metadata needs a symbol from the program.
                "Symbol.metadata ??= Symbol('metadata'); const n = (_, c) => { c.metadata[c.name] = c.kind; }; "
                        + "class A { @n x; } class B extends A { @n static accessor y; } const m = B[Symbol.metadata]; "
                        + "[m.y, m.x, Object.keys(m)];",
                "accessor,field,y",
                // The parts of a class can wait and yield.
                "function* f() { return @(yield 1, d) class extends (yield 2, Object) { @(yield 3, d) [yield 4]() {} }; } "
                        + "const i = f(); while (!i.next('k').done) l('yield'); log;",
                "yield,yield,yield,yield");
        for (var entry : codes.entrySet()) {
            String js = swc4j.transpile(prefix + entry.getKey(), options).getCode();
            try (V8Runtime v8Runtime = V8Host.getV8Instance().createV8Runtime()) {
                // A list has brackets and spaces.
                String result = v8Runtime.getExecutor(js).executeObject().toString();
                assertThat(result.replaceAll("[\\[\\] ]", "")).as(js)
                        .isEqualTo(entry.getValue().replaceAll("[\\[\\] ]", ""));
            }
        }
    }

    @Test
    public void testEcmaModuleConstantEnumsAtRuntime() throws Exception {
        // Only the media type or the options tell that a file without an import or an export is a module.
        String namespace = "namespace N { export const enum E { A = 42 } export const v = 1 } ";
        for (String read : List.of("x.E.A", "x.E[\"A\"]", "x[\"E\"].A", "x?.E.A")) {
            String code = namespace + "function read(x: ID<typeof N>) { return " + read + " } (globalThis as any).result = read(N);";
            for (var options : List.of(new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Mts),
                    new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                            .setModuleKind(Swc4jModuleKind.Esm),
                    new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript))) {
                String js = swc4j.transpile(code, options.setSourceMap(Swc4jSourceMapOption.None)).getCode();
                try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
                    runtime.getExecutor(js).setResourceName("a.mjs").setModule(true).executeVoid();
                    assertThat(runtime.getExecutor("result").executeInteger()).as(js).isEqualTo(42);
                }
            }
        }
        // Arguments that wait stay in their function, or in the module.
        String js = swc4j.transpile(namespace
                        + "const read = async (x: Loose) => x.m?.(await 1).E.A; const o: Loose = { m: (v: number) => v && N };"
                        + "(globalThis as any).result = [await read(o), await read({}), await o.m?.(await 1).E.A].join();",
                new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Mts)
                        .setSourceMap(Swc4jSourceMapOption.None)).getCode();
        try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
            runtime.getExecutor(js).setResourceName("a.mjs").setModule(true).executeVoid();
            runtime.await();
            assertThat(runtime.getExecutor("result").executeString()).as(js).isEqualTo("42,,42");
        }
    }

    @Test
    public void testEnvironmentOfClassesWithEcmaDecorators() throws Exception {
        Map<String, String> codes = SimpleMap.of(
                // `super` next to `eval()` waits in its function, and an optional chain ends where it did.
                "(async () => { class B { static n = 1; static f(x) { return x + this.n; } } @d class C extends B { static n = 2; "
                        + "static x = (eval('0'), async () => [super.f(await 1), super.f?.(await 2), super.none?.(await 3).a.b, super[await 'n'], super.n += await 4]); } "
                        + "l(await C.x()); })(); log;",
                "3,4,,1,5",
                "class B {} @d class C extends B { static x = (eval('0'), [super.none?.().a, super.none?.()(), attempt(() => (super.none?.()).a)]); } C.x;",
                "null,null,TypeError",
                // Each iteration of a loop has its own class, also in the head of the loop.
                "function* f() { const all = []; for (let i = 0; all.push(class { @d x = i; [yield i]() {} }), i < 2; i++) { if (i === 0) continue; l('b' + i); } return all; } "
                        + "const it = f(); it.next(); it.next('a'); it.next('b'); const all = it.next('c').value; "
                        + "[all.map(C => Object.getOwnPropertyNames(C.prototype)[1]), all.map(C => new C().x), log];",
                "a,b,c,0,1,2,b1",
                // A key can evaluate the same class again.
                "const make = k => ({ [k]: class { @d x; static y = k ? make(0) : 1; } }); "
                        + "const o = make(1); [o[1].name, o[1].y[0].name];",
                "1,0",
                // A static method replaces the name of a class.
                "@d class C { static name() { return 42; } } C.name();",
                "42",
                "let seen; @(v => { seen = v.name; }) class C { static get name() { return 42; } } class A { @d x = class { static name() { return 1; } }; } "
                        + "[seen, C.name, new A().x.name()];",
                "42,42,1",
                "@d class __proto__ { static [('na' + 'me')]() { return 42; } } class A { @d __proto__ = class { static [('na' + 'me')]() { return 1; } }; } "
                        + "[__proto__.name(), Object.getOwnPropertyDescriptor(new A(), '__proto__').value.name()];",
                "42,1",
                // The decorators of a class see the variables around it.
                "let C = 42; const X = @(l(eval('C')), l(C), d) class C { static m() { return [C === this, eval('C') === this]; } }; [X.m(), log];",
                "true,true,42,42",
                // The name of a class has no value while any decorator runs, and is a constant afterwards.
                "let later; const seen = attempt(() => { class C { @(() => { later = () => C; C; }) m() {} } }); [seen, attempt(later)];",
                "ReferenceError,ReferenceError",
                "let f; class C { @((v, c) => { f = () => C; c.addInitializer(function () { l(this === C); }); }) static m() {} "
                        + "static x = l('x' + (C === this)); static #y = l('y'); static { l('z'); } write() { C = 1; } } "
                        + "const old = C; C = 0; [f() === old, attempt(() => new old().write()), log];",
                "true,TypeError,true,xtrue,y,z",
                "@d class C { static get() { return eval('C'); } static x = eval('typeof C'); } const old = C; C = 0; "
                        + "[old.get() === old, old.x];",
                "true,function",
                // Everything that can wait or yield stays in the class.
                "function* f() { let read; class C { @d [(read = () => C, yield 42)]() {} } const old = C; C = 0; return read() === old; } "
                        + "drain(f(), 'm');",
                "true",
                "class B { #x = 1; *g() { @d class A extends (l(this.#x), Object) { #x; [yield 42]() {} } return A.name; } } "
                        + "[drain(new B().g(), 'm'), log];",
                "A,1",
                "class B { #x = 1; *g() { class A extends Object { #y; @(l([typeof this, arguments.length, super.toString.name]), d) "
                        + "[(l(eval('arguments[0]')), yield)]() {} } } } drain(new B().g(5), 'm'); log;",
                "object,1,toString,5",
                "const k = 'C'; function* g() { return { [k]: class { accessor [yield 0] } }[k].name; } drain(g(), 'x');",
                "C",
                "function* g() { return { [yield]: @d class { [yield]() {} } }.x; } const C = drain(g(), 'x'); "
                        + "[C.name, Object.getOwnPropertyNames(C.prototype)];",
                "x,constructor,x",
                "(async () => { class C { @(await 1, d) static then() { l('called'); } } l(C.name); })(); log;",
                "C",
                "(async function () { class C { @d static async [(l(this.y), await 1, 'x')]() { return this.name; } } l(await C.x()); }).call({ y: 2 }); log;",
                "2,C",
                // Direct eval keeps its environment.
                "(function () { let value; class C { @((value = eval('arguments[0]'), d)) x; } return value; })(42);",
                "42",
                "[() => { @d class C { static x = eval('arguments.length'); } }, () => { @d class C { static { eval('arguments'); } } }, "
                        + "() => { @d class C { static #x = eval('arguments'); } }].map(attempt);",
                "SyntaxError,SyntaxError,SyntaxError",
                "class B { static s = 1; } @d class C extends B { static x = eval('super.s + 1'); static #y = eval('this.x + 1'); "
                        + "static { l(eval('var z = 1; z + this.x')); } static y() { return this.#y; } } [C.x, C.y(), log];",
                "2,3,3",
                "class C extends Object { @((v, c) => { c.addInitializer(() => l('init')); }) x = 42; constructor() { eval('super()'); } } new C(); log;",
                "init",
                "class P { constructor() { return P.only ??= {}; } } class C extends P { @((v, c) => { c.addInitializer(() => l('init')); }) m() {} "
                        + "constructor() { (() => super())(); } } new C(); new C(); log;",
                "init,init",
                "class B { static x = 1; } @d class A extends B { static { Object.setPrototypeOf(this, { x: 2 }); } static y = super.x; "
                        + "static z = () => super.x; static w = () => { super.v = 5; }; } "
                        + "Object.setPrototypeOf(A, { x: 3, set v(v) { l(v); l(this === A); } }); A.w(); [A.y, A.z(), log];",
                "2,3,5,true",
                "class C { @d x = 42; m() { eval('_init_x.push(() => 0)'); } } [attempt(() => new C().m()), new C().x];",
                "ReferenceError,42",
                // A decorator is evaluated as a reference.
                "let n = 0; attempt(() => { class A { @(null?.[n++]) x; } }); n;",
                "0",
                "attempt(() => { class A { @(({})?.x.y) x; [(l(1), 'b')]() {} } }); log;",
                "",
                "const a = { get b() { l('b'); return { c() { l(this.x); }, x: 1 }; } }; class A { @(a?.b.c) x; @(a.b?.c) y; @(a?.b['c']) z; } log;",
                "b,b,b,1,1,1",
                "const a = { f() { l(this === a); return { x: 2, d() { l(this.x); } }; } }; class A { @(a.f?.().d) x; @(a?.f().d) y; } log;",
                "true,true,2,2",
                "const a = null; [() => { class A { @(a?.b.c) x; } }, () => { class A { @(a?.b?.().c) x; } }].map(attempt);",
                "TypeError,TypeError",
                // The helpers do not depend on properties of the program.
                "let n = 0; function f() { n++; } f.call = f.apply = null; @f class A {} n;",
                "1",
                "attempt(() => { @({ call() {} }) class A {} });",
                "TypeError",
                "const f = () => 42; f.call = () => 0; class C { @(() => f) x = 1; @(() => ({ get: f })) accessor #y; @(() => f) get #z() {} "
                        + "@((v, c) => { c.addInitializer(f); }) m() {} read() { return [this.x, this.#y, this.#z]; } } new C().read();",
                "42,42,42",
                "Object.defineProperty(Object.prototype, 'access', { value: 0 }); "
                        + "Object.defineProperty(Object.prototype, 'name', { set() {} }); Object.prototype.get = 1; "
                        + "class A { @((v, c) => { l(c.name); l(typeof c.access); }) x() {} x() { return 1; } } delete Object.prototype.get; [log, new A().x()];",
                "x,object,1",
                "Array.prototype[0] = 'x'; const s = Symbol(); class A { @d [s] = 42; } delete Array.prototype[0]; new A()[s];",
                "42",
                "let n = 0; Object.defineProperty(Array.prototype, 0, { configurable: true, set() { n += 10; } }); "
                        + "class A { @((v, c) => { c.addInitializer(() => n++); return () => 5; }) x; } new A(); delete Array.prototype[0]; [n, new A().x];",
                "1,5",
                // Any object can have the name of a global one, and a program can replace the global one.
                "const seen = []; const f = v => { seen.push(v()); }; globalThis.Symbol = { iterator: 'x' }; "
                        + "class A { @f [Symbol.iterator]() { return 1; } @f x() { return 2; } } seen;",
                "1,2",
                "const type = typeof Map; function f() { class Map { @d x; } return Map.name; } [type, f()];",
                "function,Map",
                "const f = v => { l(v()); }; { const Symbol = { a: 'x', b: 'x' }; class C { @f [Symbol.a]() { return 1; } @f [Symbol.b]() { return 2; } } } log;",
                "1,2",
                // A key is converted once, as in any class.
                "const key = value => ({ [Symbol.toPrimitive](hint) { l(hint); return value; } }); class C { @d [key(null)]() {} "
                        + "@d static [Object.assign(() => {}, key(1))] = 1; } [Object.getOwnPropertyNames(C.prototype), C[1], log];",
                "constructor,null,1,string,string",
                "class C { @d [{ [Symbol.toPrimitive]: null, toString: () => 'x' }] = 1; } attempt(() => { class A { @d [{ [Symbol.toPrimitive]: () => d }]() {} } }) + new C().x;",
                "TypeError1",
                // The metadata only comes from a base class, and has the same key all the time.
                "const key = Symbol(); Symbol.metadata = key; @((v, c) => { c.metadata.x = 42; delete Symbol.metadata; }) class C {} [C[key].x, 'undefined' in C];",
                "42,false",
                "Symbol.metadata = Symbol(); Function.prototype[Symbol.metadata] = { x: 42 }; const f = (v, c) => { l(c.metadata.x); }; "
                        + "@f class A {} @f class B extends null {} @((v, c) => { c.metadata.x = 1; }) class C {} @f class D extends C {} log;",
                "undefined,undefined,1",
                "const names = []; const f = (v, { access: { get, set, has } }) => { names.push([get, set, has].map(f => f.name + f.length)); }; "
                        + "class C { @f x; @f #y; } names;",
                "1,2,has1,1,2,has1",
                // The arguments of an implicit constructor do not depend on the iterator of arrays.
                "class B { constructor(x) { this.x = x; } } class A extends B { @d y; } "
                        + "Object.getPrototypeOf([][Symbol.iterator]()).next = () => ({ done: true }); new A(42).x;",
                "42",
                "class B { constructor(x) { l(x); } } class C extends B { @d m() {} } const old = Array.prototype[Symbol.iterator]; "
                        + "Array.prototype[Symbol.iterator] = null; try { new C(42); } finally { Array.prototype[Symbol.iterator] = old; } log;",
                "42",
                // The variable `await` has the rules of a script.
                "let await = 42; @d class C { static f = () => await; static x = await; static { this.y = () => await; } } "
                        + "class A { @d static x = await; static #y = [await]; static f() { return this.#y; } } "
                        + "[C.f(), C.x, C.y(), A.x, A.f()];",
                "42,42,42,42,42");
        assertEcmaDecoratorResults(codes);
        // The output of the invalid classes would be valid.
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.JavaScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.Ecma());
        for (String code : List.of(
                "@d class C { static #a; #a; }",
                "class C { @d #a() {} set #a(v) {} }",
                "class C { @d get constructor() {} [k]() {} }",
                "@d class C { static prototype = 1; }",
                "@d class C { static \\u0023x = 1; }",
                // The parser drops these decorators, or accepts expressions that need parentheses.
                "class C { @d constructor() {} }",
                "class C { @d static {} }",
                "@d const f = 1;",
                "@d function f() {}",
                "@o?.d class C {}",
                // The decorators have strict mode, too.
                "@(function (a, a) {}) class C {}",
                "@('\\8', d) class C {}")) {
            assertThatThrownBy(() -> swc4j.transpile(code, options)).as(code)
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("SyntaxError");
        }
    }

    @Test
    public void testEnvironmentOfSuspendedClassesWithEcmaDecorators() throws Exception {
        String base = "class B { m(a) { return this.x + a; } get n() { return this.x; } set n(x) { this.x = x; } get r() { l('r'); return 1; } } ";
        assertEcmaDecoratorResults(SimpleMap.of(
                // The class waits as often as its keys do.
                "(async () => { class A { @d x; [false && await 0]() {} } l('f'); })(); l('g'); log;",
                "f,g",
                "(async () => { for (const i of [0, 1, 2]) { await 0; l(i); } })(); (async () => { class A { @d x; [await 0]() {} } l('a'); })(); log;",
                "0,a,1,2",
                "(async () => { try { class A { @d x; [(() => { throw 1; })()]() {} [await 0]() {} } } catch { l('c'); } })(); l('e'); log;",
                "c,e",
                "Array.prototype.then = function (f) { f({ 0: 42 }); }; (async () => { class A { @d x; [await 0]() {} } l(typeof A); })(); log;",
                "function",
                // Each evaluation has its own variables.
                "(async () => { const all = []; for (let i = 0; i < 2; i++) { class C { @(() => () => i) x; [await 'm']() { return C; } } all.push(C); } "
                        + "all.forEach((C, i) => l([new C().x === i, new C().m() === C])); })(); log;",
                "true,true,true,true",
                "function* f() { const read = []; const C = class C { @((v, c) => { read.push(() => C); read.push(attempt(read[0])); }) [yield]() {} }; return [read[0]() === C, read[1]]; } "
                        + "drain(f(), 'm');",
                "true,ReferenceError",
                "(async () => { @(C => class extends C { static n = 2; }) class C { static #p = 1; static [await 'm']() { return [C.n, C.#p, this === C]; } "
                        + "static #q() { return 3; } static r = C.#q(); } l(C.m()); l(C.r); })(); log;",
                "2,1,true,3",
                "(async () => { class C { @d x; [await 'm']() { C = 1; } n() { return [typeof C, { C }.C === C, C.name]; } } l(attempt(() => new C().m())); l(new C().n()); })(); log;",
                "TypeError,function,true,C",
                // An assignment to the class fails after its value, and the reason depends on the time.
                "function* f() { let a = 0; try { class C { @d x; [yield 1]() {} [C = ++a]() {} } } catch (e) { return [e.name, a]; } } drain(f(), 'k');",
                "ReferenceError,1",
                "function* f() { let a = 0; try { class C { @d x; [yield 1]() {} [(() => { [C = ++a] = []; })()]() {} } } catch (e) { return [e.name, a]; } } drain(f(), 'k');",
                "ReferenceError,1",
                "const e = c => { l(attempt(() => c.f())); }; function* f() { @e class C { [yield 1]() {} static f() { C = l('v'); } } return attempt(() => C.f()); } [drain(f(), 'k'), log];",
                "TypeError,v,ReferenceError,v",
                "function* f() { class C { @d x; [yield 1]() {} static f() { ({ C } = { get C() { l('get'); } }); } static g() { C += l('g'); } static h() { return C ||= l('h'); } } "
                        + "return [attempt(() => C.f()), attempt(() => C.g()), C.h() === C]; } [drain(f(), 'k'), log];",
                "TypeError,TypeError,true,get,g",
                // Evaluating the iterable must leave x uninitialized without calling the iterator of an unrelated array.
                "function* g() { let read; const it = { *[Symbol.iterator]() { yield { x: 42 } } }; "
                        + "Array.prototype[Symbol.iterator] = () => { throw Error('array'); }; "
                        + "for (const { x = class { @d a; [yield 1]() {} } } of (read = () => x, it)) return [x, attempt(read)]; } drain(g());",
                "42,ReferenceError",
                "let n=0; var ReferenceError=class Custom{constructor(){n++}}; function* g(){class C { @d x; [(yield 1,C.name)](){} }} [attempt(()=>drain(g())),n]",
                "ReferenceError,0",
                "function* g(ReferenceError) { class C { @d x; [(yield 1, C.name)]() {} } } attempt(() => drain(g(0)));",
                "ReferenceError",
                // The object of a loop finds the variables of the loop, which have no value yet.
                "function* f() { const x = 42; for (const { x = class { @d a; [yield 1]() {} } } of [{ x }]) return x; } attempt(() => drain(f()));",
                "ReferenceError",
                "function* f() { const x = 42; for (const { x: y = class { @d a; [yield 1]() {} } } of [{ x }]) return y; } drain(f());",
                "42",
                // The base class can use the name of its class later.
                "function* f() { let get; class A extends (get = () => A, yield 1, class {}) { @d x; } return get() === A; } drain(f());",
                "true",
                // Parentheses do not change that, and a class still gets the name of the variable.
                "function* f() { try { @d class C { [(yield 1, [(C) = l('v')] = [], 'k')]() {} } } catch (e) { return [e.name, log]; } } drain(f());",
                "ReferenceError,v",
                "function* f() { const n = c => l(c.name); const all = []; for (const g of [() => { @d class C { static f() { C = class { static { n(this); } }; } } return C; }]) all.push(g()); "
                        + "class C { @d x; [yield 1]() {} static f() { [C = class { static { n(this); } }] = []; } static g() { ({ C = class { static { n(this); } } } = {}); } } "
                        + "return [...all, C, { f: C.g }].map(c => attempt(() => c.f())); } [drain(f(), 'k'), log];",
                "TypeError,TypeError,TypeError,C,C,C",
                "function* f() { class __proto__ { @d x; [yield 1]() {} static f() { return { __proto__ }; } } return [Object.keys(__proto__.f()), __proto__.f().__proto__ === __proto__]; } drain(f(), 'k');",
                "__proto__,true",
                // Ordinary code finds the class when all of its decorators ran, but an `eval()` always does.
                "const e = c => { l(attempt(() => c.f())); l(attempt(() => c.g())); }; "
                        + "function* f() { @e class C { [yield 1]() {} static f() { return C.name; } static g() { return eval('C').name; } } return [C.f(), C.g()]; } [drain(f(), 'k'), log];",
                "C,C,ReferenceError,C",
                // The references to `super` stay in their method.
                base + "B.prototype.m.call = () => 42; class A extends B { x = 2; *f() { class C { @d x; [yield 1]() {} [super.n++]() {} [super.n ||= 9]() {} "
                        + "[super.r ??= 9]() {} [super.m?.(4)]() {} [(super.m)(5)]() {} [super.m(6)]() {} [[super.n] = [20]]() {} } "
                        + "return [Object.getOwnPropertyNames(C.prototype), this.x]; } } drain(new A().f(), 'k');",
                "1,2,3,7,8,9,20,constructor,k,20",
                base + "class A extends B { *f() { class C { @d x; [yield 1]() {} [delete super.r]() {} } } } [attempt(() => drain(new A().f())), log.length];",
                "ReferenceError,0",
                base + "const o = { __proto__: B.prototype, *f() { class C { @d x; [yield 1]() {} [super.r = 4]() {} } } }; attempt(() => drain(o.f()));",
                "TypeError",
                // The arguments are the ones of the function.
                "function* f() { class A { @d x; [yield 1]() {} [({ arguments }).arguments[0]]() {} } return Object.getOwnPropertyNames(A.prototype); } drain(f(7), 'k');",
                "7,constructor,k",
                "function* f() { const a = arguments; let g; class C { @d x; [(g = () => arguments, yield 1)]() {} [(arguments[0] = 42, eval('arguments[0]'))]() {} } "
                        + "return [a[0], g() === a, Object.getOwnPropertyNames(C.prototype)]; } drain(f(1), 'k');",
                "42,true,42,constructor,k",
                "function* f() { arguments[Symbol.iterator] = null; class A { @d x; [yield 1]() {} [eval('1')]() {} } } f().next().value;",
                "1",
                // The function yields its own values.
                "function* f() { class A { @d x; [yield 1]() {} } return typeof A; } const i = f(); "
                        + "Object.getPrototypeOf(Object.getPrototypeOf(i))[Symbol.iterator] = function* () { yield 42; }; [i.next().value, i.next().value];",
                "1,function",
                "function* f() { try { class A { @d x; [yield 1]() {} } } finally { l('end'); } } const i = f(); i.next(); [i.return(5).value, i.next().done, log];",
                "5,true,end",
                "(async () => { async function* f() { class A { @(yield 1, await 2, d) x; [yield 3]() {} } yield A.name; } for await (const v of f()) l(v); })(); log;",
                "1,3,A"));
    }

    @Test
    public void testHtmlCommentWithCaptureTokens() throws Swc4jCoreException {
        // The literals and templates after a comment keep their own text, with or without tokens.
        String code = "<!--c\n`hello`;\n<!--c\n\"a\";\nx\n--> c\n`b${x\n<!-- c\n}c`;\ny = <!--c\n/d/g;";
        for (boolean captureTokens : new boolean[]{false, true}) {
            jsScriptTranspileOptions
                    .setCaptureTokens(captureTokens)
                    .setKeepComments(false)
                    .setSourceMap(Swc4jSourceMapOption.None);
            Swc4jTranspileOutput output = swc4j.transpile(code, jsScriptTranspileOptions);
            assertThat(output.getCode()).isEqualTo("`hello`;\n\"a\";\nx`b${x}c`;\ny = /d/g;\n");
        }
    }

    @Test
    public void testImportsNotUsedAsValues() throws Swc4jCoreException {
        // swc4j does not check types, so Error removes the import as Remove does, and reports no error.
        String code = "import { T } from \"types\";\nlet a: T;";
        tsModuleTranspileOptions.setKeepComments(false).setSourceMap(Swc4jSourceMapOption.None);
        assertThat(swc4j.transpile(code, tsModuleTranspileOptions
                .setImportsNotUsedAsValues(Swc4jImportsNotUsedAsValues.Remove)).getCode())
                .isEqualTo("let a;\n");
        assertThat(swc4j.transpile(code, tsModuleTranspileOptions
                .setImportsNotUsedAsValues(Swc4jImportsNotUsedAsValues.Error)).getCode())
                .isEqualTo("let a;\n");
        assertThat(swc4j.transpile(code, tsModuleTranspileOptions
                .setImportsNotUsedAsValues(Swc4jImportsNotUsedAsValues.Preserve)).getCode())
                .isEqualTo("import \"types\";\nlet a;\n");
    }

    @Test
    public void testJsxDevelopmentMetadata() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Tsx)
                .setSourceMap(Swc4jSourceMapOption.None);
        for (String prop : List.of("__self", "__source")) {
            String code = "<C><D " + prop + "={this}/></C>;";
            options.setJsx(Swc4jJsxRuntimeOption.Automatic(true, "preact"));
            assertThatThrownBy(() -> swc4j.transpile(code, options))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining(prop).hasMessageContaining(":1:7");
            options.setJsx(Swc4jJsxRuntimeOption.Automatic(false, "preact"));
            assertThat(swc4j.transpile(code, options).getCode()).contains(prop);
        }
        options.setJsx(Swc4jJsxRuntimeOption.Automatic(true, "preact"));
        // The classic runtime of a file gets the same metadata.
        assertThatThrownBy(() -> swc4j.transpile("/** @jsxRuntime classic */\n<C __self={f()}/>;", options))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("__self").hasMessageContaining(":2:4");
        assertThat(swc4j.transpile("/** @jsxRuntime classic */\u2028const v=<C/>;", options).getCode())
                .contains("lineNumber: 2", "columnNumber: 9");
        assertThat(swc4j.transpile("<C key=<D/>/>; <C key=<>Hi</>/>;", options).getCode())
                .contains("_jsxDEV(D,", "_jsxDEV(_Fragment,").doesNotContain("<D", "<>");
    }

    @Test
    public void testJsxFactoryValidation() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Tsx)
                .setSourceMap(Swc4jSourceMapOption.None);
        for (var jsx : List.of(Swc4jJsxRuntimeOption.Classic(), Swc4jJsxRuntimeOption.Automatic(),
                Swc4jJsxRuntimeOption.Precompile(Swc4jJsxRuntimeOption.Automatic(), List.of(), List.of()))) {
            options.setJsx(jsx);
            for (String directive : List.of("@jsx a.", "@jsxFrag a.", "@jsx class", "@jsx ui[0]", "@jsx", "@jsxFrag",
                    "@jsx h .x", "@jsx null", "@jsxImportSource @jsxRuntime classic")) {
                String code = "const a = 1;\n/** " + directive + " */\nconst b = 2;";
                assertThatThrownBy(() -> swc4j.transpile(code, options))
                        .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("@jsx").hasMessageContaining(":2:1");
            }
        }
        for (String directive : List.of("h () note", "h + x trailing", "h . x note", "h [x] text")) {
            options.setJsx(Swc4jJsxRuntimeOption.Classic());
            assertThatThrownBy(() -> swc4j.transpile("/** @jsx " + directive + " */ <C/>;", options))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("'" + directive + "'");
        }
        for (String directive : List.of("h (see README)", "h - the factory")) {
            assertThat(swc4j.transpile("/** @jsx " + directive + " */ <C/>;", options).getCode())
                    .contains("h(C, null)");
        }
        for (String value : List.of("", "bad.", "h extra", "function() { return h }", "(a, a) => a", "delete h",
                "(i++, h)", "import(...a)")) {
            options.setJsx(Swc4jJsxRuntimeOption.Classic().setFactory(value));
            assertThatThrownBy(() -> swc4j.transpile("<C/>;", options))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("factory");
            options.setJsx(Swc4jJsxRuntimeOption.Classic().setFragmentFactory(value));
            assertThatThrownBy(() -> swc4j.transpile("<C/>;", options))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("fragmentFactory");
        }
        for (String value : List.of("await", "let", "await h", "obj.#p")) {
            options.setJsx(Swc4jJsxRuntimeOption.Classic().setFactory(value));
            assertThatThrownBy(() -> swc4j.transpile("export function f() { return <C/>; }", options))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining(value).hasMessageContaining(":1:30");
        }
        options.setJsx(Swc4jJsxRuntimeOption.Classic());
        assertThatThrownBy(() -> swc4j.transpile("export class A { x = <arguments.C/>; }", options))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("'arguments'").hasMessageContaining(":1:23");
        options.setJsx(Swc4jJsxRuntimeOption.Classic().setFactory("await h"));
        for (String code : List.of("namespace N { export const x = <C/>; }", "enum E { x = f(1, 2, 3, 4, <C/>) }")) {
            assertThatThrownBy(() -> swc4j.transpile(code, options))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("await h")
                    .hasMessageContaining(":1:" + (code.indexOf("<C/>") + 1));
        }
        assertThat(swc4j.transpile("export declare class A { [render(<C/>)]: T }", options).getCode()).isEmpty();
        assertThat(swc4j.transpile("export async function f() { return <C/>; }", options).getCode())
                .contains("(await h)(C, null)");
        for (String value : List.of("await h", "import.meta.h")) {
            options.setModuleKind(Swc4jModuleKind.Cjs).setJsx(Swc4jJsxRuntimeOption.Classic().setFactory(value));
            assertThatThrownBy(() -> swc4j.transpile("const a = 1;\nconst el = <C/>;", options))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("CommonJS").hasMessageContaining(":2:12");
        }
        options.setJsx(Swc4jJsxRuntimeOption.Classic().setFactory("await"));
        assertThat(swc4j.transpile("class A { static { (() => <C/>)() } }", options).getCode())
                .contains("await(C, null)");
        options.setModuleKind(Swc4jModuleKind.Auto);
        options.setJsx(Swc4jJsxRuntimeOption.Classic("UI.h", "UI.Fragment"));
        assertThat(swc4j.transpile("<><C/></>;", options).getCode()).contains("UI.h(UI.Fragment,", "UI.h(C,");
    }

    @Test
    public void testJsxWithCustomJsxFactory() throws Swc4jCoreException {
        String code = """
                import React from 'react';
                import './App.css';
                function App() {
                    return (
                        <h1> Hello World! </h1>
                    );
                }
                export default App;""";
        String expectedCode = """
                import React from 'react';
                import './App.css';
                function App() {
                  return CustomJsxFactory.createElement("h1", null, " Hello World! ");
                }
                export default App;
                """;
        String expectedSourceMapPrefix = "//# sourceMappingURL=data:application/json;base64,";
        Swc4jTranspileOutput output = swc4j.transpile(code, jsxModuleTranspileOptions
                .setJsx(Swc4jJsxRuntimeOption.Classic().setFactory("CustomJsxFactory.createElement")));
        assertThat(output).isNotNull();
        assertThat(output.getCode().substring(0, expectedCode.length())).isEqualTo(expectedCode);
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(
                output.getCode().substring(
                        expectedCode.length(),
                        expectedCode.length() + expectedSourceMapPrefix.length())
        ).isEqualTo(
                expectedSourceMapPrefix
        );
        assertThat(output.getSourceMap()).isNull();
    }

    @Test
    public void testJsxWithDefaultOptions() throws Swc4jCoreException {
        String code = """
                import React from 'react';
                import './App.css';
                function App() {
                    return (
                        <h1> Hello World! </h1>
                    );
                }
                export default App;""";
        String expectedCode = """
                import React from 'react';
                import './App.css';
                function App() {
                  return React.createElement("h1", null, " Hello World! ");
                }
                export default App;
                """;
        String expectedSourceMapPrefix = "//# sourceMappingURL=data:application/json;base64,";
        Swc4jTranspileOutput output = swc4j.transpile(code, jsxModuleTranspileOptions
                .setJsx(Swc4jJsxRuntimeOption.Classic()));
        assertThat(output).isNotNull();
        assertThat(output.getSourceText()).isEqualTo(code);
        assertThat(output.getCode().substring(0, expectedCode.length())).isEqualTo(expectedCode);
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getMediaType()).isEqualTo(Swc4jMediaType.Jsx);
        assertThat(
                output.getCode().substring(
                        expectedCode.length(),
                        expectedCode.length() + expectedSourceMapPrefix.length())
        ).isEqualTo(
                expectedSourceMapPrefix
        );;
        assertThat(output.getProgram()).isNull();
        assertThat(output.getSourceMap()).isNull();
    }

    @Test
    public void testKeepAnnotations() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Tsx)
                .setKeepComments(true).setSourceMap(Swc4jSourceMapOption.None);
        for (var jsx : List.of(Swc4jJsxRuntimeOption.Classic(), Swc4jJsxRuntimeOption.Automatic(),
                Swc4jJsxRuntimeOption.Precompile(Swc4jJsxRuntimeOption.Automatic(), List.of(), List.of()))) {
            options.setJsx(jsx);
            assertThat(swc4j.transpile("const v = <C k={/*#__PURE__*/ f()}>{/*@__PURE__*/ g()}</C>;", options).getCode())
                    .contains("/*#__PURE__*/ f()", "/*@__PURE__*/ g()");
            assertThat(swc4j.transpile("const v = <C {.../*#__PURE__*/ props()}/>;", options).getCode())
                    .contains(".../*#__PURE__*/ props()");
            assertThat(swc4j.transpile("const v = /*! @license MIT @__PURE__ */ <C/>;", options).getCode())
                    .contains("/*! @license MIT @__PURE__ */").doesNotContain("#__PURE__");
        }
        assertThat(swc4j.transpile("const v = o./*@__MANGLE_PROP__*/p;", options).getCode())
                .contains("o./*@__MANGLE_PROP__*/ p");
        options.setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(true));
        assertThat(swc4j.transpile("class A { @d(/*#__PURE__*/ f()) m() {} }", options).getCode())
                .contains("d(/*#__PURE__*/ f())");
        options.setDecorators(Swc4jDecoratorsTranspileOption.None());
        assertThat(swc4j.transpile("/*#__PURE__*/ type T = number; work();", options).getCode())
                .isEqualTo("work();\n");
        assertThat(swc4j.transpile("type T = /*@__license MIT*/ number; work();", options).getCode())
                .isEqualTo("/*@__license MIT*/ work();\n");
        for (var mediaType : List.of(Swc4jMediaType.Dts, Swc4jMediaType.Dcts, Swc4jMediaType.Dmts)) {
            assertThat(swc4j.transpile("/*a*/ declare const t: /*b*/ T; //c", options.setMediaType(mediaType)).getCode())
                    .isEmpty();
        }
    }

    @Test
    public void testKeepCommentsOnRemovedSyntax() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Tsx)
                .setKeepComments(true).setSourceMap(Swc4jSourceMapOption.None);
        for (var jsx : List.of(Swc4jJsxRuntimeOption.Classic(), Swc4jJsxRuntimeOption.Automatic())) {
            options.setJsx(jsx);
            for (String code : List.of(
                    "import d, * /*! N */ as ns from 'm'; d(ns);",
                    "import 'm' with {type /*! N */ : 'json'};",
                    "function f/*! N */<T,>(x: T) { return x!; }",
                    "class C { public /*! N */ readonly x = 1; }",
                    "class C { f() {} /*! N */\n g() {} }",
                    "enum E { /*! N */ x = 1 }",
                    "while (a) { break /*! N */; }",
                    "const { /*! N */ x } = a;",
                    "f(/*! N */);",
                    "const v = <C {.../*! N */ {x: 1}} />;",
                    "const v = <C>{/*! N */...items}</C>;",
                    "const v = <C>text</C /*! N */>;")) {
                assertThat(swc4j.transpile(code, options).getCode()).as(code).containsOnlyOnce("/*! N */");
            }
        }
    }

    @Test
    public void testLegacyDecoratorConstantEnumsAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions()
                .setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(false));
        assertCommonJsResults(options, List.of(
                List.of("class N {} namespace N { export const enum E { A = 42 } } function dec(t: typeof N) {} @dec class Sub extends N {} namespace Sub { export const enum G { A=7 } } function own(x:ID<typeof Sub>) {return x.G.A} own(Sub); function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function dec(t: typeof N) {} @dec class Sub extends N {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function dec(t: typeof N) {return t} @dec class Sub extends N {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A = 42 } } function dec(t: typeof N) { return class extends t {} } @dec class Sub extends N {} function read(x: ID<typeof N>) { return x.E.A } export = read(Sub)", "42"),
                List.of("class N {} namespace N { export const enum E { A=42 } } class X {} namespace X {export const enum E {A=8}} function dec(c:typeof N):any{return X} @dec class D extends N {} function other(x:ID<typeof X>){return x.E.A} export = other(X);", "8"),
                List.of("class N {} namespace N { export const enum E { A=42 } } class X {} namespace X {export const enum E {A=8}} function dec(cls: any):any {return X} @dec class D extends N {} function read(x: ID<typeof N>) { return x.E.A } function other(x:ID<typeof X>){return x.E.A} export = other(X);", "8"),
                List.of("class N {} namespace N { export const enum E { A=42 } } class X {} namespace X {export const enum E {A=8}} function dec(cls: any):any {return X} @dec @dec class D extends N {} function read(x: ID<typeof N>) { return x.E.A } function other(x:ID<typeof X>){return x.E.A} export = other(X);", "8"),
                List.of("class X {} namespace X {export const enum E {A=8}} function dec(cls:any):any {return class extends X {}} @dec class N {} namespace N { export const enum E { A=42 } } class D extends N {} function read(x: ID<typeof N>) { return x.E.A } function other(x:ID<typeof X>){return x.E.A} export = [other(X),read(N),read(D)].join();", "\"8,42,42\""),
                List.of("class N {} namespace N { export const enum E { A=42 } } class X {} namespace X {export const enum E {A=8}} function dec(cls:any):any {return class extends X {}} @dec class D extends N {} function read(x: ID<typeof N>) { return x.E.A } function other(x:ID<typeof X>){return x.E.A} export = read(D);", "42"),
                List.of("class N {} namespace N { export const enum E { A=42 } } class X {} namespace X {export const enum E {A=8}} function dec(cls:any):any {return class extends X {}} @dec @dec class D extends N {} function read(x: ID<typeof N>) { return x.E.A } function other(x:ID<typeof X>){return x.E.A} export = read(D);", "42")));
    }

    @Test
    public void testLegacyDecoratorEnvironmentsAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(true));
        String expression = "class X { @(() => { reads.push(() => X); }) p; @(() => { void new.target; }) q; }";
        String start = "function f() { const values = [], reads = []; let i = 0; ";
        String end = " return reads.length === 2 && reads.every((read, i) => read() === values[i]); } f();";
        assertDecoratorResults(options, SimpleMap.of(
                start + "while (i++ < 2 && values.push(" + expression + ")) {}" + end, "true",
                start + "for (; i++ < 2 && values.push(" + expression + ");) {}" + end, "true",
                start + "for (; i++ < 2; values.push(" + expression + ")) {}" + end, "true",
                start + "for (const {x = " + expression + "} of [{}, {}]) values.push(x);" + end, "true",
                start + "while (i++ < 2 && values.push(class X { constructor(@(() => { void new.target; reads.push(() => X); }) p: number) {} })) {}" + end,
                "true",
                "function f() { let r; const C = class X { constructor(@(() => { r = [X === eval('X'), this === eval('this')]; }) v: string) {} }; return r; } f.call({});",
                "true,true",
                "function* f() { let r; const C = class X { @(() => { r = X === eval('X'); }) p; @(yield 1) q; }; return r; } drain(f(), d);",
                "true",
                "let seen; const C = class X { @(() => { seen = [X.name, typeof (arguments)]; }) p; }; seen;",
                "X,undefined",
                "function f() { let r; const C = class X { @(() => { r = [X.name, typeof arguments, arguments[0]]; }) p; }; return r; } f(42);",
                "X,object,42",
                "function f() { let r; const C = class X { @(() => { r = [X === eval('X'), this === eval('this'), arguments === eval('arguments')]; }) p; "
                        + "@(() => { void new.target; }) q; }; return r; } f.call({});",
                "true,true,true",
                "function _ts_metadata(d) { return d; } attempt(() => class X { @_ts_metadata(() => { X = 7; }) p; });",
                "TypeError",
                "function _ts_param(d) { return d; } attempt(() => class X { @_ts_param(() => { X = 7; }) p; });",
                "TypeError",
                "function f(TypeError) { return class X { @(() => { void new.target; X = 1; }) p; }; } attempt(() => f(class Custom {}));",
                "TypeError",
                "declare class Foo {} function f() { function ReferenceError() {} class C { @d p!: Foo } "
                        + "return [ReferenceError.name, eval('ReferenceError') === ReferenceError]; } f();",
                "ReferenceError,true",
                "let i = 0, await = 1; while ((class X { @(() => { X; void await; }) a; }, i++ < 1)) 42;",
                "42",
                "let i = 0, await = 1; do 42; while ((class X { @(() => { X; void await; }) a; }, i++ < 1));",
                "42",
                "let await = 1; outer: while ((class X { @(() => { X; void await; }) a; }, true)) { 42; break outer; }",
                "42",
                "let await = 1; while ((class X { @(() => { X; void await; }) a; }, false)) ;",
                "null",
                "let await = 1; for (let i=0; (class X { @(() => { X; void await; }) a; }, i++ < 1);) 42;",
                "42"));
    }

    @Test
    public void testLegacyDecoratorGlobalAliasesAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(true));
        String hook = "const types=[]; Reflect.metadata=(k,v)=>(t,p)=>{if(k==='design:type')types.push(v)}; ";
        String getter = "let reads=0; Object.defineProperty(globalThis,'X',{get(){reads++;throw Error('read')}}); ";
        assertDecoratorResults(options, Map.ofEntries(
                Map.entry(hook + getter + "export {}; declare global{namespace Date{type K=string}} import X=globalThis.Date.K; class C {@d p!:X} reads===0 && types[0]===String", "true"),
                Map.entry(hook + "let reads=0; Object.defineProperty(globalThis,'DateConstructor',{get(){reads++;throw Error('read')}}); "
                        + "namespace N{export import G=globalThis} class C {@d p!:N.G.DateConstructor} reads===0 && types[0]===Function", "true"),
                Map.entry(hook + "globalThis.Intl ??= {Collator:class Collator{}}; declare namespace Intl {interface Collator {extra:number}} import X=Intl.Collator; class C {@d p!:X} types[0]===Intl.Collator", "true"),
                Map.entry(hook + "declare namespace Date {type T=string} import X=Date; X===Date", "true"),
                Map.entry(hook + "namespace Q {export const enum E{A=42}} import G=globalThis; G.Q.E.A", "42"),
                Map.entry(hook + getter + "import X=globalThis.DateConstructor; class C {@d p!:X} reads===0 && types[0]===Function", "true"),
                Map.entry(hook + getter + "import X=globalThis.ClassDecorator; class C {@d p!:X} reads===0 && types[0]===Function", "true"),
                Map.entry(hook + getter + "import X=globalThis.Record; class C {@d p!:X<string,number>} reads===0 && types[0]===Object", "true"),
                Map.entry(hook + "globalThis.X=class X{}; export {}; declare global {class X{}} import V=globalThis.X; class C {@d p!:V} types[0]===globalThis.X", "true"),
                Map.entry(hook + "globalThis.N={X:class X{}}; export {}; declare global {namespace N{class X{}}} import V=globalThis.N.X; class C {@d p!:V} types[0]===globalThis.N.X", "true"),
                Map.entry(hook + "import G=globalThis; class C {@d p!:G.DateConstructor; @d q!:G.ReadonlyArray<number>} types[0]===Function && types[1]===Array", "true"),
                Map.entry(hook + "import X=globalThis.Symbol; import Y=globalThis.BigInt; class C {@d p!:X; @d q!:Y; @d r!:symbol; @d s!:bigint} "
                        + "types[0]===Object && types[1]===Object && types[2]===Symbol && types[3]===BigInt", "true")));
    }

    @Test
    public void testLegacyDecoratorPrivateEnvironmentsAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(true));
        assertDecoratorResults(options, SimpleMap.of(
                "let r; const C = class X { static #p=42; @(() => {r=eval('X.#p')}) p }; r",
                "42",
                "let r; class D { static #p=0; static f(){ return class X { static #p=42; @(() => {r=eval('X.#p')}) p } } } D.f(); r",
                "42",
                "let r; function f(){ return class X { static #p=42; constructor(@(() => { r=eval('X.#p + this.v') }) a) {} } } f.call({v:1}); r",
                "43",
                "let r; const C = class X { @(() => { eval('var leaked = 1'); r=[typeof leaked, eval('(function(){ return this })() === undefined')] }) p }; r",
                "undefined,true",
                "let r; function f(){ return class X { static #p=1; @(() => { void X.#p }) p; "
                        + "@(() => {r=[this.v,eval('this.v'),arguments===eval('arguments'),new.target===f]}) q } } f.call({v:42}); r",
                "42,42,true,false",
                "let r; function f(){ return class X { static #p=1; @(() => { r=[X.#p,new.target===f] }) p } } new f(); r",
                "1,true",
                "let r; function f(){ return class X { static #p=1; @(() => { class Local { #p=42 }; r=new.target===f }) p } } new f(); r",
                "true",
                "let r; class B { m(){return this.v} } class D extends B { v=42; f(){ return class X { static #p=1; "
                        + "@(() => {void X.#p}) p; @(() => {r=super.m()}) q } } } new D().f(); r",
                "42",
                "let r; const C=class X { static #p=42; @(() => { class Local { read(){return X.#p} }; r=new Local().read() }) p }; r",
                "42",
                "var ReferenceError=0; declare class Missing {} class C { @d x!: Missing } 42",
                "42",
                "let n=0; var TypeError=class Custom{constructor(){n++}}; function* g(){ const C=class X {@((yield 1,X=1,()=>{})) p} } [attempt(()=>drain(g())),n]",
                "TypeError,0"));
    }

    @Test
    public void testLegacyDecoratorStrictnessAndMetadataAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(true));
        String missing = "declare class Missing {} class C { @d p!: Missing } 42";
        String check = "@(() => {eval('var leaked=1'); r = [typeof leaked, (function(){return this})() === undefined]})";
        String hook = "const types=[]; Reflect.metadata=(k,v)=>(t,p)=>{if(k==='design:type')types.push(v)}; ";
        assertDecoratorResults(options, Map.ofEntries(
                Map.entry(hook + "Object.getPrototypeOf=()=>{throw Error('unused')}; " + missing + "; types.length===1 && types[0]===Object", "true"),
                Map.entry(hook + "Object.getPrototypeOf=()=>({}); " + missing + "; types.length===1 && types[0]===Object", "true"),
                Map.entry(hook + "Object.defineProperty(Object,'getPrototypeOf',{get(){throw Error('unused')}}); " + missing + "; types.length===1 && types[0]===Object", "true"),
                Map.entry(hook + "Reflect.getPrototypeOf=()=>{throw Error('unused')}; " + missing + "; types.length===1 && types[0]===Object", "true"),
                Map.entry(hook + "Reflect.getPrototypeOf=undefined; Object.getPrototypeOf=()=>TypeError.prototype; " + missing + "; types.length===1 && types[0]===Object", "true"),
                Map.entry(hook + "let reads=0; const g=globalThis; g.Missing=Date; Object.defineProperty(g,'globalThis',{get(){reads++;g.Missing=Number;return g}}); " + missing
                        + "; reads===0 && types[0]===Date", "true"),
                Map.entry(hook + "let reads=0; const g=globalThis; g.Missing=Date; g.globalThis=new Proxy(g,{has(){reads++;delete g.Missing;return false}}); " + missing
                        + "; reads===0 && types[0]===Date", "true"),
                Map.entry("const err=new Proxy({},{getPrototypeOf(){throw Error('secondary')}}); Object.defineProperty(globalThis,'Missing',{get(){throw err}}); delete globalThis.globalThis; "
                        + "let caught; try { " + missing + " } catch(e) {caught=e} caught===err", "true"),
                Map.entry("const err=new TypeError('original'); Object.defineProperty(globalThis,'Missing',{get(){throw err}}); globalThis.globalThis={}; "
                        + "Reflect.getPrototypeOf=()=>{throw Error('secondary')}; let caught; try { " + missing + " } catch(e) {caught=e} caught===err", "true"),
                Map.entry("ReferenceError.prototype.constructor=null; " + missing, "42"),
                Map.entry("ReferenceError.prototype.constructor=class Custom{}; " + missing, "42"),
                Map.entry("Object.defineProperty(ReferenceError, Symbol.hasInstance,{value:()=>false}); " + missing, "42"),
                Map.entry("globalThis.globalThis=null; " + missing, "42"),
                Map.entry("delete globalThis.globalThis; " + missing, "42"),
                Map.entry("globalThis.globalThis=1; " + missing, "42"),
                Map.entry("let reads=0,caught; const err=new Error('gone'); Object.defineProperty(globalThis,'Missing',{configurable:true,get(){reads++;delete globalThis.Missing;throw err}}); "
                        + "try { " + missing + " } catch(e) {caught=e} caught===err && reads===1", "true"),
                Map.entry("let reads=0,caught; Object.defineProperty(globalThis,'Missing',{get(){reads++;throw 42}}); globalThis.globalThis={}; "
                        + "try { " + missing + " } catch(e) {caught=e} caught===42 && reads===1", "true"),
                Map.entry("const err=new ReferenceError(); Object.defineProperty(globalThis,'Missing',{get(){throw err}}); "
                        + "let caught; try { " + missing + " } catch(e) {caught=e} caught===err", "true"),
                Map.entry("let r; class X { " + check + " p } r", "undefined,true"),
                Map.entry("let r; const C=class { " + check + " p }; r", "undefined,true"),
                Map.entry("let r; class X {constructor(" + check + " x){}} r", "undefined,true"),
                Map.entry("let r; const C=class X { " + check + " p }; r", "undefined,true"),
                Map.entry("let r; const C=class X { @(()=>{r=(function(){return this})()===undefined}) p }; r", "true"),
                Map.entry("let r; function f(){ const C=class X {constructor(@(()=>{r=[this.n,arguments[0],(function(){return this})()===undefined]}) x){}} } f.call({n:1},42); r", "1,42,true"),
                Map.entry(hook + "globalThis.X=class Unrelated {}; class X {} class C {@d p!:globalThis.X; @d q!:X} "
                        + "types.length===2 && types[0]===Function && types[1]===X", "true"),
                Map.entry(hook + "function f(a:string|string[]){return Array.isArray(a)?a:[a]} type T=ReturnType<typeof f>; class C {@d p!:T} "
                        + "types.length===1 && types[0]===Array", "true"),
                Map.entry(hook + "function f(e:unknown){return e instanceof Error?e.message:String(e)} type T=ReturnType<typeof f>; class C {@d p!:T} "
                        + "types.length===1 && types[0]===String", "true"),
                Map.entry(hook + "type S={t:'a',v:string}|{t:'b',v:Date}; function f(s?:S){return s?.t==='a'?s.v:''} type T=ReturnType<typeof f>; class C {@d p!:T} "
                        + "types.length===1 && types[0]===String", "true"),
                Map.entry(hook + "function is(v:unknown):v is string{return true} function f(v:any){return is(v)?v:v} type T=ReturnType<typeof f>; class C {@d p!:T} "
                        + "types.length===1 && types[0]===Object", "true"),
                Map.entry(hook + "async function load<T>(v:T){return v} const r=load(1); type A=Awaited<typeof r>; type P=typeof r; class C {@d p!:A; @d q!:P} "
                        + "types.length===2 && types[0]===Number && types[1]===Object", "true"),
                Map.entry(hook + "class U {name; constructor(){this.name='a'}} type T=U['name']; class C {@d p!:T} "
                        + "types.length===1 && types[0]===String", "true"),
                Map.entry(hook + "function g<T>(v:unknown):v is T{return v==='E'} function f(k:'E'|'G'){if(!g<'E'>(k))throw 0;return k} type T=ReturnType<typeof f> extends 'E'?string:number; class C {@d p!:T} "
                        + "types.length===1 && types[0]===String", "true"),
                Map.entry(hook + "function g<T>(v:unknown):asserts v is T{} function f(k:'E'|'G'){g<'E'>(k);return k} type T=ReturnType<typeof f>; class C {@d p!:T} "
                        + "types.length===1 && types[0]===String", "true"),
                Map.entry(hook + "function g<T='G'>():T{return 'E' as T} const selected=g<1>; type T=ReturnType<typeof selected>; class C {@d p!:T} "
                        + "types.length===1 && types[0]===Number", "true"),
                Map.entry(hook + "class C1 {} type Same<T>={[K in keyof T]:T[K]}; type A={[k:`a${string}`]:number}; type B={[k:string]:number}; type T=C1&Same<A> extends C1&Same<B>?string:number; class C {@d p!:T} "
                        + "types.length===1 && types[0]===Number", "true"),
                Map.entry(hook + "function g<T>(p:T){return Promise.resolve(p)} const r=g(1); type T=Awaited<typeof r>; class C {@d p!:T} "
                        + "types.length===1 && types[0]===Number", "true"),
                Map.entry(hook + "class C {@d p!:Intl.LDMLPluralRule; @d q!:Intl.RelativeTimeFormatUnit} "
                        + "types.length===2 && types.every(v=>v===String)", "true")));
    }

    @Test
    public void testLegacyDecoratorsAtRuntime() throws Exception {
        String prefix = "const t = v => v === undefined ? 'none' : v.name; const e = n => (...a) => { l(n + (typeof a[2] === 'number' ? a[2] : '')); }; "
                + "Reflect.metadata = (k, v) => (_, m) => { l([k.slice(7), String(m), Array.isArray(v) ? v.map(t).join('+') : t(v)].join(':')); }; ";
        for (boolean emitMetadata : List.of(false, true)) {
            assertDecoratorResults(new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                    .setDecorators(Swc4jDecoratorsTranspileOption.LegacyTypeScript(emitMetadata)), SimpleMap.of(
                    // The members of the objects come before the static ones, and the parameters before the member.
                    prefix + "log.length = 0; @(e('A')) class A { @(e('s')) static s: number; constructor(@(e('c')) c: string) {} "
                            + "@(e('g')) get p(): number { return 1; } set p(@(e('v')) v: number) {} @(e('m')) m(@(e('a')) a: A, @(e('b')) b?: string): void {} } log;",
                    emitMetadata
                            ? "paramtypes:p:Number,type:p:Number,v0,g,returntype:m:none,paramtypes:m:A+String,type:m:Function,b1,a0,m,type:s:Number,s,paramtypes:undefined:String,c0,A"
                            : "v0,g,b1,a0,m,s,c0,A",
                    // A type is no value with the same name.
                    prefix + "type S = string; interface I { a: 1 } class A { @(e('a')) a: S; @(e('b')) b: I; } const S = 42, I = 43; log;",
                    emitMetadata ? "type:a:String,a,type:b:Object,b" : "a,b",
                    // The class of the program can use the result of its decorators.
                    "const r = (c: any) => class extends c { n = 2; }; @r class A { n = 1; static self = () => A; make() { return new A().n; } } [new A().make(), (A as any).self() === A];",
                    "2,true",
                    "const r = (c: any) => class extends c { n = 2; }; namespace N { @r export class A { n = 1; } } new N.A().n;",
                    "2",
                    "const all = []; for (const i of [1, 2]) { @((c: any) => class extends c { i = i; }) class A { make() { return new A(); } } all.push(A); } all.map(A => new A().make().i);",
                    "1,2",
                    // Engines do not know `accessor`.
                    "const p = (_: any, k: string, d: any) => ({ ...d, get() { return d.get.call(this) + 1; } }); "
                            + "class A { @p accessor x = 1; static accessor y = 2; accessor f = () => {}; } const a = new A(); a.x = 5; [a.x, A.y, a.f.name, Object.keys(a).length];",
                    "6,2,f,0",
                    "abstract class A { @((_: any, k: string) => { l(k); }) abstract accessor x: number; } [log, Object.getOwnPropertyNames(A.prototype)];",
                    "x,constructor",
                    // The decorators run in the code around the class, or in the class if they need its private names.
                    "function f() { return new (class A { @(arguments[0]) x = 1; })(); } let n = 0; f(() => { n++; }); n;",
                    "1",
                    "class A { static #p = 7; @(((n: any) => l(n, () => {}))(A.#p)) x = 1; } log;",
                    "7",
                    // Each evaluation of a field or a default value has its own class.
                    "let count = 0, inner: any; const r: any = () => { if (!count++) inner = new C().x; }; class C { x = class { @r m() {} }; } "
                            + "const outer = new C().x; [outer === inner, outer.prototype === inner.prototype, count];",
                    "false,false,2",
                    "let count = 0, inner: any; const r: any = () => { if (!count++) inner = f(); }; function f(a: any = class { @r m() {} }) { return a; } [f() === inner, count];",
                    "false,2",
                    // The names of the program stay as they are, and a type is no variable with the same name.
                    "class X {} function f(X: any) { class C { @d x!: X; } return [eval('X') === X, X]; } f(1);",
                    "true,1",
                    "function f() { const Promise = () => {}; class C { @d async m() {} } return [Promise.name, eval('Promise') === Promise]; } f();",
                    "Promise,true",
                    prefix + "log.length = 0; function f() { class A { @(e('a')) a!: Date; } const Date = 1; } f(); log;",
                    emitMetadata ? "type:a:Object,a" : "a",
                    // A name with several parts is only read once.
                    prefix + "log.length = 0; let reads = 0; (globalThis as any).M = { get Foo() { return ++reads === 1 ? class First {} : null; } }; "
                            + "declare namespace M { class Foo {} } class A { @(e('a')) a!: M.Foo; } [log, reads];",
                    emitMetadata ? "type:a:First,a,1" : "a,0",
                    // A type and a variable only belong together in the same scope, and only a constructor stands for the type.
                    prefix + "log.length = 0; interface X {} class A { @(e('a')) a!: X; } const X = new Date(); { type Y = number; class A { @(e('b')) b!: Y; } } const Y = class {}; log;",
                    emitMetadata ? "type:a:Object,a,type:b:Number,b" : "a,b",
                    prefix + "log.length = 0; class X {} function f(a = (() => { class A { @(e('a')) a!: X; } })()) { type X = number; class A { @(e('b')) b!: X; } } f(); log;",
                    emitMetadata ? "type:a:X,a,type:b:Number,b" : "a,b",
                    prefix + "log.length = 0; namespace N { export class X {} export interface X { a: 1 } } class A { @(e('a')) a!: N.X; } log;",
                    emitMetadata ? "type:a:X,a" : "a",
                    // The calls after a class expression can use its name.
                    prefix + "log.length = 0; const C = class X { static d = (t: any) => { l(t === X.prototype); }; @X.d @(e('a')) a!: X; }; class X {} log;",
                    emitMetadata ? "type:a:X,a,true" : "a,true",
                    // A getter and a setter share one call if a constant is the name of both.
                    prefix + "log.length = 0; const k = 'x'; class A { @(e('g')) get [k]() { return 1; } set [k](@(e('v')) v: number) {} } log;",
                    emitMetadata ? "paramtypes:x:Number,type:x:Number,v0,g" : "v0,g",
                    // The decorators of the members run in a class expression with a name, whose name cannot change.
                    "let r; const C = class X { @(() => { r = attempt(() => { X = 7; }); }) p = 1; }; [typeof C, r];",
                    "function,TypeError",
                    "let r; class X {} const C = class X { @(() => { r = eval('X'); }) p = 1; }; r === C;",
                    "true",
                    // A loop keeps the result of its body.
                    "let i = 0; while ((class X { @d a = 1; }, i++ < 1)) 42;",
                    "42",
                    // Only exported children merge across separate namespace bodies.
                    prefix + "namespace A { namespace B { export class X {} } } namespace A { namespace B { export type X = string; class C { @d p!: X } } } log;",
                    emitMetadata ? "type:p:String" : "",
                    prefix + "namespace A { namespace B { export type T = number } } namespace A { namespace B { export type T = string; class C { @d p!: T } } } log;",
                    emitMetadata ? "type:p:String" : "",
                    prefix + "namespace A.B { export type T = number } namespace A { export namespace B { class C { @d p!: T } } } log;",
                    emitMetadata ? "type:p:Number" : "",
                    prefix + "enum E {a} type T = typeof E extends Function ? 1 : 'x'; type K = keyof typeof E; "
                            + "class A { @d p!: T; @d k!: K } class B { @d k!: K; @d p!: T } log;",
                    emitMetadata ? "type:p:String,type:k:String,type:k:String,type:p:String" : "",
                    prefix + "type T = Awaited<{then:any}>; type X = string; const X = Array.from.bind(null); type Y = string; const Y = new Set([Date.now]).values().next().value; "
                            + "class A { @d p!: T; @d x!: X; @d y!: Y } log;",
                    emitMetadata ? "type:p:none,type:x:String,type:y:String" : "",
                    // The parts of a namespace share their exports, and a variable in a loop belongs to its function.
                    prefix + "log.length = 0; namespace N { export type X = string; } namespace N { export const X = class Y {}; } "
                            + "namespace N { class A { @(e('a')) a!: X; } } log;",
                    emitMetadata ? "type:a:Y,a" : "a",
                    prefix + "log.length = 0; function f() { type X = string; for (var X = class Y {}; false; ); class A { @(e('a')) a!: X; } } f(); log;",
                    emitMetadata ? "type:a:Y,a" : "a",
                    // Functions and getters around the class give a key its type, too.
                    prefix + "log.length = 0; function f() { function key(): 'x' { return 'x'; } const k = key(); "
                            + "class A { @(e('g')) get [k]() { return 1; } set x(@(e('v')) v: number) {} } } f(); log;",
                    emitMetadata ? "paramtypes:x:Number,type:x:Number,v0,g" : "v0,g",
                    prefix + "log.length = 0; function f() { class K { static get k(): 'x' { return 'x'; } } "
                            + "class A { @(e('g')) get [K.k]() { return 1; } set x(@(e('v')) v: number) {} } } f(); log;",
                    emitMetadata ? "paramtypes:x:Number,type:x:Number,v0,g" : "v0,g",
                    // The errors of the program stay, and a missing name is no error.
                    prefix + "log.length = 0; declare class M {} class A { @(e('a')) a!: M; } log;",
                    emitMetadata ? "type:a:Object,a" : "a",
                    "declare class M {} Object.defineProperty(globalThis, 'M', { get() { throw new RangeError(); } }); attempt(() => { class A { @d a!: M; } });",
                    emitMetadata ? "RangeError" : "null",
                    // The types of the library are known, and each constructor is only read once.
                    prefix + "log.length = 0; let reads = 0; Object.defineProperty(globalThis, 'Date', { get() { return ++reads === 1 ? class First {} : class Second {}; } }); "
                            + "class A { @(e('a')) a!: Date; } [log, reads];",
                    emitMetadata ? "type:a:First,a,1" : "a,0",
                    prefix + "log.length = 0; interface X {} class A { @(e('a')) a!: X; } const X: ClassDecorator = () => {}; log;",
                    emitMetadata ? "type:a:Object,a" : "a",
                    prefix + "log.length = 0; type M = Date['getTime']; type S = ReturnType<Date['toISOString']>; type K = keyof Date; type P = Awaited<Promise<number> & { a: 1 }>; "
                            + "class A { @(e('m')) m!: M; @(e('s')) s!: S; @(e('k')) k!: K; @(e('p')) p!: P; } log;",
                    emitMetadata ? "type:m:Function,m,type:s:String,s,type:k:Object,k,type:p:Number,p" : "m,s,k,p",
                    // Names stay.
                    "const A = @d class { @d m() {} }; const o = { ['b']: @d class {} }; class C { x = @d class {}; } [A.name, o.b.name, new C().x.name];",
                    "A,b,x"));
        }
    }

    @Test
    public void testNamespaceExportsAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setModuleKind(Swc4jModuleKind.Cjs).setSourceMap(Swc4jSourceMapOption.None);
        String classes = "class B {} class A extends B {} ";
        Map<String, String> codes = SimpleMap.of(
                // A later assignment keeps a property read-only, and a getter.
                classes + "namespace A { export let x = 1; export const update = (v: number) => x = v; } "
                        + "Object.defineProperty(A, 'x', { writable: false }); try { A.update(2) } catch {} export = [A.x];",
                "[1]",
                classes + "namespace A { export let x = 1; export const update = (v: number) => x = v; } "
                        + "Object.defineProperty(A, 'x', { get() { return 5 } }); try { A.update(2) } catch {} export = [A.x];",
                "[5]",
                // The program can change the iterator of arrays and the fields that descriptors inherit.
                classes + "let calls = 0; Array.prototype[Symbol.iterator] = function() { calls++; return [].values() }; "
                        + "namespace A { export let x = 1 } export = [A.x, calls];",
                "[1,0]",
                classes + "(Object.prototype as any).value = 1; namespace A { export const x = 42 } export = [A.x];",
                "[42]",
                classes + "(Object.prototype as any).get = () => 1; namespace A { export const x = 42 } export = [A.x];",
                "[42]",
                // Only the name and the length that a function has at first are replaced.
                "function A() {} namespace A { export let name: string; export const set = () => { name = 'new' } } "
                        + "Object.defineProperty(A, 'name', { value: 'kept' }); try { A.set() } catch {} export = [A.name];",
                "[\"kept\"]",
                "class A { constructor(a: any, b?: any) {} } "
                        + "namespace A { export let length: number, name: string; export const set = () => { length = 9; name = 'new' } } "
                        + "A.set(); export = [A.length, A.name];",
                "[9,\"new\"]",
                "class A { constructor(a: any) {} } namespace A { export let length: number; export const set = () => { length = 9 } } "
                        + "Object.defineProperty(A, 'length', { value: 5 }); try { A.set() } catch {} export = [A.length];",
                "[5]",
                // A class has no property such as `caller` at first, so an existing one belongs to the program.
                "class A {} Object.defineProperty(A, 'caller', { value: null, configurable: true }); let error: any; "
                        + "namespace A { export let caller: any; export const set = () => { caller = 1 } } "
                        + "try { A.set() } catch (e) { error = e } export = [A.caller, error.name];",
                "[null,\"TypeError\"]",
                "class A {} namespace A { export const caller = 1 } function F() {} namespace F { export const caller = 2 } "
                        + "export = [A.caller, F.caller];",
                "[1,2]",
                // A nested namespace uses an existing setter.
                "namespace A { export const a = 1 } let v: any; Object.defineProperty(A, 'x', { set(x) { v = x } }); "
                        + "namespace A { export namespace x { export const y = 1 } } export = [v.y];",
                "[1]",
                // The type of a key tells whether the class declares the member.
                "type T = { [k: string]: string; [k: `data-${string}`]: 'x' }; const k: T['data-a'] = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "[7]",
                "const k: (Omit<Record<number, 1>, 'a'>) extends Omit<Record<2, 1>, 'a'> ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "[7]",
                "const k: (typeof Array.length) extends object ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "{}",
                // The types of the library have their members, and the arguments that a program leaves out.
                "const k: (Uint8Array) extends Uint8Array<ArrayBuffer> ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "{}",
                "const k: (TypedPropertyDescriptor<number>) extends TypedPropertyDescriptor<number> ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "[7]",
                // Mapped types and patterns of strings follow TypeScript, too.
                "type M<T> = { [K in keyof T]: T[K] }; const k: ([1]) extends M<[...1[], 2]> ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "{}",
                "type M<T> = { [K in keyof T]: T[K] }; const k: (symbol) extends keyof M<any> ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "[7]",
                "const k: ('a') extends Uppercase<string> ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "{}",
                "const k: ('') extends `${string}${string}` ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "[7]",
                "const k: ('\\uFEFF12') extends `${number}` ? 'x' : string = 'x'; class F { static [k] = [7] } "
                        + "namespace F { export interface x {} } import V = F.x; export = V;",
                "[7]",
                // An inherited getter does not run for a name that is not known.
                "import m = require('./m'); class B { static get z() { throw Error('read') } } "
                        + "class F extends B { static [m.k]() {} } namespace F { export interface z {} } "
                        + "import V = F.z; export = V;",
                "{}",
                "import m = require('./m'); class F { static [m.k] = [7] } namespace F { export interface x {} } "
                        + "import V = F.x; export = V;",
                "[7]",
                // Direct `eval()` reads each name around it.
                "namespace K { export const b = 1 } const a = eval('typeof k'); import k = K.b; export = [a, k];",
                "[\"undefined\",1]");
        for (var entry : codes.entrySet()) {
            String js = swc4j.transpile(entry.getKey(), options).getCode();
            try (V8Runtime v8Runtime = V8Host.getV8Instance().createV8Runtime()) {
                String result = v8Runtime.getExecutor("const module = { exports: {} };"
                        + "(function(module, require) {" + js + "\n})(module, () => ({ k: 'x' }));"
                        + "JSON.stringify(module.exports)").executeString();
                assertThat(result).as(js).isEqualTo(entry.getValue());
            }
        }
    }

    @Test
    public void testNamespaceMembers() throws Swc4jCoreException {
        tsModuleTranspileOptions.setKeepComments(false).setSourceMap(Swc4jSourceMapOption.None);
        String types = " namespace F { export interface x {} } import V = F.x; export default V;";
        for (String write : List.of(
                "{ const k = 'x'; F[k] = 42; }",
                "const {key} = {key: 'x'} as const; F[key] = 42;",
                "enum K { a = 'x', b = a } F[K.b] = 42;",
                "let k = 'z' as const as 'x' | 'z'; k = 'x'; F[k] = 42;",
                "const get = (): 'x' => 'x'; const k = get(); F[k] = 42;")) {
            assertThat(swc4j.transpile("function F() {} " + write + types, tsModuleTranspileOptions).getCode())
                    .contains("const V = F.x;", "export default V;");
            assertThat(swc4j.transpile("function F() {} " + write.replace("'x'", "'y'") + types,
                    tsModuleTranspileOptions).getCode())
                    .doesNotContain("V");
        }
        assertThat(swc4j.transpile("class A extends B {} namespace A { export let x: number; export const y = 1; }",
                tsModuleTranspileOptions).getCode())
                .contains("Object.getOwnPropertyDescriptor(A, name)", "_exports.y = 1;").doesNotContain("\"x\"");
        assertThat(swc4j.transpile("const a = typeof k; namespace K { export const b = 1; } import k = K.b; a + k;",
                tsModuleTranspileOptions).getCode())
                .contains("var k = K.b;");
    }

    @Test
    public void testRepeatedInput() throws Swc4jCoreException {
        // Each call reads the fields of the type in its own order.
        String fields = IntStream.range(0, 150).mapToObj(i -> "p" + i + ": Id<T>").collect(Collectors.joining("; "));
        String code = "type Id<T> = T; type G<T> = {" + fields + "}; const o = {p0: 'z'} as G<'z'>;"
                + "class B {static get x() {throw Error()}} class F extends B {static [o.p0]() {}}"
                + "namespace F {export interface x {}} import V = F.x; export = V;";
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setModuleKind(Swc4jModuleKind.Cjs).setSourceMap(Swc4jSourceMapOption.Separate);
        Set<String> outputs = new HashSet<>();
        for (int i = 0; i < 50; i++) {
            Swc4jTranspileOutput output = swc4j.transpile(code, options.setScopeAnalysis(i % 2 == 0));
            assertThat(output.getCode()).doesNotContain("F.x");
            outputs.add(output.getCode() + output.getSourceMap());
        }
        assertThat(outputs).hasSize(1);
    }

    @Test
    public void testScriptAliasesAtRuntime() throws Exception {
        for (var moduleKind : List.of(Swc4jModuleKind.Auto, Swc4jModuleKind.Cjs)) {
            var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                    .setModuleKind(moduleKind).setSourceMap(Swc4jSourceMapOption.None);
            for (var row : List.of(
                    List.of("namespace N {export const k=42} import V=N.k;", "globalThis.V === 42"),
                    List.of("namespace N {export class C {}} import V=N.C; V;", "globalThis.V === N.C"),
                    List.of("import V=globalThis;", "globalThis.V === globalThis"),
                    List.of("declare namespace Reflect {interface get {}} import V=Reflect.get;", "globalThis.V === Reflect.get"),
                    List.of("namespace N {export const k=42} import V=N.k; (globalThis as any).V=7;", "V === 7"),
                    List.of("namespace N {export type T=string} import V=N.T; let x: V;", "!('V' in globalThis)"),
                    List.of("namespace N {export const enum E {A=42}} import V=N.E; V.A;", "!('V' in globalThis)"))) {
                String js = swc4j.transpile(row.get(0), options).getCode();
                try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
                    runtime.getExecutor(js).executeVoid();
                    assertThat(runtime.getExecutor(row.get(1)).executeBoolean()).as(js).isTrue();
                }
            }
        }
    }

    /**
     * The scripts of a program are separate files that share their global names and the constant enums of their namespaces.
     * Each file is transpiled on its own, so both the file with the enum and the one that reads it have to name its member
     * in this way. Otherwise, the read finds no constant, as in the first two rows.
     */
    @Test
    public void testScriptConstantEnumsAtRuntime() throws Exception {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setSourceMap(Swc4jSourceMapOption.None);
        for (var row : List.of(
                List.of("namespace N { export const enum E { A=42 } export const x=1 }", "function read(x:ID<typeof N>) { return x.E.A } var result = read(N)", "TypeError"),
                List.of("namespace N { export const enum E { A=42 } export const x=1 }", "namespace B { export const enum E { A=7 } export const x=2 } function read(x:ID<typeof N>) { return x.E.A } var result = read(N)", "TypeError"),
                List.of("namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A }", "namespace N {export const enum G { A=7 } export const y=2 } function other(x:ID<typeof N>) {return x.G.A} var result = read(N)+other(N)", "49"),
                List.of("namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A }", "namespace N {export const enum G { A=7 } export const y=2 } function other(x:ID<typeof N>) {return x.G.A} var result = other(N)", "7"),
                List.of("namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A }", "namespace B { export const enum E { A=7 } export const x=2 } function other(x:ID<typeof B>) { return x.E.A } var result=read(N)+other(B)", "49"),
                List.of("namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A }", "namespace B { export const enum E { A=7 } export const x=2 } function other(x:ID<typeof B>) { return x.E.A } var _constants=0; var result=read(N)+other(B)", "49"),
                List.of("namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A }", "namespace B { export const enum E { A=7 } export const x=2 } function other(x:ID<typeof B>) { return x.E.A } function f(_constants:number){} var result=read(N)+other(B)", "49"),
                List.of("namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A }", "namespace B { export const enum E { A=7 } export const x=2 } function other(x:ID<typeof B>) { return x.E.A } function f(_constants:number){} var result=read(N)", "42"),
                List.of("var _constants=1", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N)", "42"),
                List.of("const _constants=1", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N)", "42"),
                List.of("var _withConstants=1", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result = _withConstants", "1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function f(this:any):Foreign { \"use strict\"; return this===undefined ? good : bad; } var result=f?.().E.A;", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function f(this:any):Foreign { \"use strict\"; return this===undefined ? good : bad; } function get() { return f } var result=get()?.().E.A;", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function f(this:any):Foreign { \"use strict\"; return this===undefined ? good : bad; } var result=(true ? f : f)?.().E.A;", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function f(this:any):Foreign { \"use strict\"; return this===undefined ? good : bad; } const o={f}; var result=o.f?.().E.A;", "9"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function f(this:any):Foreign { \"use strict\"; return this===undefined ? good : bad; } const o={f}; var result=(o?.f)?.().E.A;", "9"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function f(this:any):Foreign { \"use strict\"; return this===undefined ? good : bad; } var result=(f as ()=>Foreign)?.().E.A;", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x?.E.A } read(good); var result=(globalThis as any)[\"swc4j.constants\"]?._link===good;", "false"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x?.E.A } read(good); var result=(globalThis as any)[\"swc4j.constants\"]?._link===undefined;", "true"),
                List.of("Object.defineProperty(globalThis, \"swc4j.constants\",{value:0});", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N);", "42"),
                List.of("(globalThis as any)[\"swc4j.constants\"]={};", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N);", "42"),
                List.of("Object.defineProperty(Object.prototype, \"swc4j.constants\",{value:1});", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N);", "42"),
                List.of("Object.defineProperty(globalThis,\"swc4j.constants\",{get(){throw Error()}});", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N);", "42"),
                List.of("Object.defineProperty(globalThis,\"swc4j.constants\",{value:null});", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N);", "42"),
                List.of("(globalThis as any)[\"swc4j.constants\"]=1;", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x?.E.A } var result=read(good);", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x?.E.A } Object.defineProperty(globalThis,\"swc4j.constants\",{value:0}); var result=read(good);", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } Object.defineProperty(globalThis,\"swc4j.constants\",{value:0}); var result=read(N);", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } (globalThis as any).globalThis={}; var result=read(N);", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } delete (globalThis as any).globalThis; var result=read(N);", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } (globalThis as any).globalThis=null; var result=read(N);", "42"),
                List.of(";", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } Object.defineProperty(globalThis,\"globalThis\",{get(){throw Error()}}); var result=read(N);", "42"),
                List.of("var cnt=0; Object.defineProperty(globalThis,\"globalThis\",{get(){cnt++;return this}});", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N);result+=cnt;", "42"),
                List.of("delete (globalThis as any).globalThis;", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x?.E.A } var result=read(good);", "42"),
                List.of("var cnt=0; Object.defineProperty(globalThis,\"globalThis\",{get(){cnt++;return this}});", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x?.E.A } var result=read(good);result+=cnt;", "42"),
                List.of("Object.defineProperty(globalThis,\"globalThis\",{get(){throw Error()}});", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N);", "42"),
                List.of("(globalThis as any).Reflect=0;", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x.E.A } var result=read(good);", "42"),
                List.of("(globalThis as any).WeakMap=0;", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x.E.A } var result=read(good);", "42"),
                List.of("(globalThis as any).Object=0;", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x.E.A } var result=read(good);", "42"),
                List.of("(globalThis as any).Object=0;", "namespace N { export const enum E { A=42 } export const x=1 } const good={E:{A:42}}, bad={E:{A:9}}; function read(x: Foreign) { return x?.E.A } var result=read(good);", "42"),
                List.of("(globalThis as any)[\"swc4j.constants\"]={version:\"swc4j 3\"};", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<typeof N>) { return x.E.A } var result=read(N)", "42"),
                List.of("(Object as any).getPrototypeOf=null;", "class N {} namespace N { export const enum E { A=42 } } class D extends N {} function read(x:ID<typeof N>) { return x.E.A } var result=read(D)", "42"),
                List.of("(Object as any).getOwnPropertyDescriptor=null;", "class N {} namespace N { export const enum E { A=42 } } class D extends N {} function read(x:ID<typeof N>) { return x.E.A } var result=read(D)", "42"),
                List.of("(Function.prototype as any).call=null;", "namespace N { export const enum E { A=42 } export const x=1 } function read(x:ID<{ m?(): ID<typeof N>, y: typeof N }>) { return x.m?.().E.A } var result=read({ m() { return this.y }, y: N })", "42"),
                List.of("class N {} namespace N { export const enum E { A=42 } } function read(x:ID<typeof N>) { return x.E.A }", "namespace B { export const enum E { A=7 } export const x=2 } function other(x:ID<typeof B>) { return x.E.A } class D extends N {} var result=read(D)+other(B)", "49"),
                List.of("var calls=0; Object.defineProperty(Object.prototype, \"constructor\", {get(){throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object.prototype, \"constructor\", {get(){calls++;return Object}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Function.prototype, \"call\", {get(){calls++; return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Function.prototype, \"bind\", {get(){throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Function.prototype, \"apply\", {get(){throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object, \"getPrototypeOf\", {get(){throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object, \"getOwnPropertySymbols\", {get(){throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object.prototype, \"constructor\", {value:null})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(globalThis, \"swc4j.constants\",{value:{version:\"swc4j 3\",get set(){calls++;return undefined}}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(globalThis, \"swc4j.constants\",{value:{version:\"swc4j 3\",set(){calls++}}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(globalThis, \"swc4j.constants\",{get(){calls++}}); Reflect.deleteProperty(Object,\"getOwnPropertyDescriptor\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(globalThis, \"swc4j.constants\",{value:{version:\"swc4j 3\",set(){},get(){calls++}}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; var _constants_5e4c33d02648312b=1", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("Reflect.deleteProperty(Object,\"getOwnPropertySymbols\")", "namespace N { export const enum E { A=42 } export const v=1 } const sym=Symbol(); Object.assign(N,{[sym]:{A:7}}); function read(x:Loose,key:Loose){return x[key].A} var result=read(N,Object(sym))", "7"),
                List.of("Reflect.deleteProperty(Object.prototype,\"constructor\")", "namespace N { export const enum E { A=42 } export const v=1 } const sym=Symbol(); Object.assign(N,{[sym]:{A:7}}); function read(x:Loose,key:Loose){return x[key].A} var result=read(N,Object(sym))", "7"),
                List.of("Object.getOwnPropertySymbols=()=>[]", "namespace N { export const enum E { A=42 } export const v=1 } const sym=Symbol(); Object.assign(N,{[sym]:{A:7}}); function read(x:Loose,key:Loose){return x[key].A} var result=read(N,Object(sym))", "7"),
                List.of("var calls=0; Reflect.deleteProperty(Object,\"getPrototypeOf\")", "class N {static get __proto__(){calls++;return Function.prototype}} namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Reflect.deleteProperty(Object.prototype,\"constructor\")", "class N {static get __proto__(){calls++;return Function.prototype}} namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("Reflect.deleteProperty(Function.prototype,\"call\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o={m(){return {E:{A:7}}}}; Object.defineProperty(o.m,\"apply\",{value:0}); var result=[read(o),N.v].join()", "7,1"),
                List.of("Reflect.deleteProperty(Function.prototype,\"bind\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o={m(){return {E:{A:7}}}}; Object.defineProperty(o.m,\"apply\",{value:0}); var result=[read(o),N.v].join()", "7,1"),
                List.of("Reflect.deleteProperty(Function.prototype,\"apply\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o={m(){return {E:{A:7}}}}; Object.defineProperty(o.m,\"apply\",{value:0}); var result=[read(o),N.v].join()", "7,1"),
                List.of("Reflect.deleteProperty(Object,'getPrototypeOf')", "class A {static get __proto__(){throw Error()}} namespace A { export const enum E { A=42 } export const v=1 } class B extends A {} function read(x:ID<typeof A>){return x.E.A} var result=read(B)", "42"),
                List.of("(String.prototype as any).m=function(){return {E:{A:this.length}}}; Reflect.deleteProperty(Function.prototype,'call');", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} read(N.v); var result=read('abc')", "3"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Object.defineProperty(Object, \"getOwnPropertyDescriptors\",{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Object.defineProperty(Object.prototype, \"constructor\",{get(){calls++;return Object}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Object.defineProperty(Object, \"getOwnPropertyDescriptor\",{get(){calls++;return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Object.defineProperty(Object,\"getOwnPropertyDescriptor\",{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Reflect.deleteProperty(Object,\"getOwnPropertyDescriptor\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Reflect.deleteProperty(Object,\"getOwnPropertyDescriptor\");Reflect.deleteProperty(Object,\"getOwnPropertyDescriptors\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Reflect.deleteProperty(Object.prototype,\"constructor\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q); Object.getOwnPropertyDescriptor=()=>undefined", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q);", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof Q>){return x.E.A} var result=[read(Q),calls].join()", "73,0"),
                List.of("var calls=0; (globalThis as any)[\"swc4j.constants\"]={version:\"swc4j 3\",get(){calls++},count(){},isNew(){},set(){calls++}}", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; (globalThis as any)[\"swc4j.constants\"]=new Proxy({},{getOwnPropertyDescriptor(){calls++;return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; (globalThis as any)[\"swc4j.constants\"]=null", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; (globalThis as any)[\"swc4j.constants\"]=1", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; (globalThis as any)[\"swc4j.constants\"]={}", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Reflect.deleteProperty(Function.prototype,\"bind\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=1; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=1; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Function.prototype,\"apply\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=\"abc\"; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Function.prototype,\"bind\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=true; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Function.prototype,\"call\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=1n; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=1n; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Function.prototype,\"apply\")", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=Symbol(); Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Object.defineProperty(Function.prototype,\"apply\",{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=1; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Object.defineProperty(Function.prototype,\"apply\",{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=\"abc\"; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Object.defineProperty(Function.prototype,\"apply\",{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=true; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Object.defineProperty(Function.prototype,\"apply\",{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=1n; Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Object.defineProperty(Function.prototype,\"apply\",{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o=Symbol(); Object.getPrototypeOf(o).m=function(){\"use strict\";return {E:{A:this===o}}}; var result=[read(o),calls,N.v].join()", "true,0,1"),
                List.of("var calls=0; Object.defineProperty(Array.prototype,Symbol.iterator,{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2,3).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Object.defineProperty(Array.prototype,Symbol.iterator,{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2,3,4).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Object.defineProperty(Array.prototype,Symbol.iterator,{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Object.defineProperty(Array.prototype,Symbol.iterator,{get(){calls++;throw Error()}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; const it=Array.prototype[Symbol.iterator]; Array.prototype[Symbol.iterator]=function(){calls++;return it.call(this)}", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2,3).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; const it=Array.prototype[Symbol.iterator]; Array.prototype[Symbol.iterator]=function(){calls++;return it.call(this)}", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2,3,4).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; const it=Array.prototype[Symbol.iterator]; Array.prototype[Symbol.iterator]=function(){calls++;return it.call(this)}", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; const it=Array.prototype[Symbol.iterator]; Array.prototype[Symbol.iterator]=function(){calls++;return it.call(this)}", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Array.prototype, Symbol.iterator)", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2,3).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Array.prototype, Symbol.iterator)", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2,3,4).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Array.prototype, Symbol.iterator)", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1,2).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Reflect.deleteProperty(Array.prototype, Symbol.iterator)", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} var result=[read({m(){return {E:{A:7}}}}),calls,N.v].join()", "7,0,1"),
                List.of("var calls=0; Object.getPrototypeOf=()=>null", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class Child extends N {} function read(x:ID<typeof N>){return x.E.A} var result=[read(Child),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object.prototype,\"constructor\",{get(){calls++;return Object}})", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class Child extends N {} function read(x:ID<typeof N>){return x.E.A} var result=[read(Child),calls].join()", "42,0"),
                List.of("var calls=0; Reflect.deleteProperty(Object,\"getPrototypeOf\")", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class Child extends N {} function read(x:ID<typeof N>){return x.E.A} var result=[read(Child),calls].join()", "42,0"),
                List.of("var calls=0; Reflect.deleteProperty(Object.prototype,\"constructor\");Reflect.deleteProperty(Object.prototype,\"__proto__\")", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class Child extends N {} function read(x:ID<typeof N>){return x.E.A} var result=[read(Child),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object.prototype, \"__proto__\", {get(){calls++;throw Error()}}); Reflect.deleteProperty(Object,\"getPrototypeOf\")", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class Child extends N {} function read(x:ID<typeof N>){return x.E.A} var result=[read(Child),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object,\"getPrototypeOf\",{get(){calls++;throw Error()}})", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class Child extends N {} function read(x:ID<typeof N>){return x.E.A} var result=[read(Child),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(Object.prototype,\"A\",{set(){calls++;(globalThis as any).seen=typeof E}})", "enum E {A=1} var result=[(globalThis as any).seen,calls].join()", "object,1"),
                List.of("var calls=0; Object.defineProperty(Object.prototype,\"1\",{set(){calls++;(globalThis as any).seen=typeof E}})", "enum E {A=1} var result=[(globalThis as any).seen,calls].join()", "object,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} const o={get m(){calls++;return ()=>({E:{A:calls}})}}; var result=[read(o),calls,N.v].join()", "1,1,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} const o={get m(){calls++;return undefined}}; var result=[String(read(o)),calls,N.v].join()", "undefined,1,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} const o={get m(){calls++;return undefined}}; var result=[String(read(o)),calls,N.v].join()", "undefined,1,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(7).E.A} const i={get m(){throw Error()}}; const o={get m(){try{read(i)}catch{calls++}return (n:number)=>({E:{A:n}})}}; var result=[read(o),calls,N.v].join()", "7,1,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} const i:Loose={}; const o={get m(){calls+=read(i)===undefined?1:0;return undefined}}; var result=[String(read(o)),calls,N.v].join()", "undefined,1,1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} var result:Loose; try{result=String(read({m(){return undefined}}))}catch(e:Loose){result=e.name+N.v}", "TypeError1"),
                List.of("var calls=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result:Loose; try{result=String(read({m(){return undefined}}))}catch(e:Loose){result=e.name+N.v}", "TypeError1"),
                List.of("var calls=0; (Number.prototype as Loose).m=function(){return undefined};", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result:Loose; try{result=String(read(1))}catch(e:Loose){result=e.name+N.v}", "TypeError1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){calls++;return undefined}});", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(2).E.A} var result=[String(read(1)),calls,N.v].join()", "undefined,1,1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){\"use strict\";calls++;return function(this:Loose){\"use strict\";return {E:{A:typeof this}}}}});", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result=[String(read(1)),calls,N.v].join()", "number,1,1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} var result:Loose; try{result=String(read({m:1}))}catch(e:Loose){result=e.name+N.v}", "TypeError1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result:Loose; try{result=String(read({m:1}))}catch(e:Loose){result=e.name+N.v}", "TypeError1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(1).E.A} var result:Loose; try{result=String(read(null))}catch(e:Loose){result=e.name+N.v}", "TypeError1"),
                List.of("var log=\"\";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(log+=\"a\").E.A} var result=String(read({}))+log+N.v", "undefined1"),
                List.of("var log=\"\"; var list={*[Symbol.iterator](){log+=\"i\";yield 1;yield 2}};", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(0,...list,log+=\"z\").E.A} var result=[read({m(...a:Loose){return {E:{A:a.join(\"\")+log}}}}),N.v].join()", "012iziz,1"),
                List.of("var list={*[Symbol.iterator](){yield 5}};", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(...list,...list).E.A} var result=[read({m(...a:Loose){return {E:{A:a.length}}}}),N.v].join()", "2,1"),
                List.of("var depth=0;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(2).E.A} const o={m(n:number):Loose{return depth++<3?{E:{A:n+read(o)}}:{E:{A:0}}}}; var result=[read(o),N.v].join()", "6,1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.(3).E.A} const o={m():Loose{return {E:{A:read({})}}}}; var result=[String(read(o)),N.v].join()", "undefined,1"),
                List.of("var log=\"\";", "namespace N { export const enum E { A=42 } export const v=1 } const k=()=>{log+=\"k\";return {toString(){log+=\"s\";return \"m\"}} as Loose}; function read(x:Loose){return x[k()]?.(log+=\"a\").E.A} var result=[read({get m(){log+=\"g\";return ()=>({E:{A:7}})}}),log,N.v].join()", "7,ksga,1"),
                List.of("var log=\"\";", "namespace N { export const enum E { A=42 } export const v=1 } const k=()=>{log+=\"k\";return {toString(){log+=\"s\";return \"m\"}} as Loose}; function read(x:Loose){return x[k()]?.().E.A} var result=[read({get m(){log+=\"g\";return ()=>({E:{A:7}})}}),log,N.v].join()", "7,ksg,1"),
                List.of("var log=\"\";", "namespace N { export const enum E { A=42 } export const v=1 } const k=()=>{log+=\"k\";return \"m\"}; function read(x:Loose){return x?.[k()]?.(1).E.A} var result=[String(read(null)),log,String(read({})),log,N.v].join()", "undefined,,undefined,k,1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } class C { #m(this:C){return {E:{A:this instanceof C}}} static r(x:Loose){return x.#m?.().E.A} static s(x:Loose){return x.#m?.(1).E.A} } var result=[C.r(new C()),C.s(new C()),N.v].join()", "true,true,1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } class B { m(...a:number[]):Loose{return {E:{A:[this instanceof C,a.length].join()}}} } class C extends B { r(){return (super.m as Loose)?.().E.A} s(){return (super.m as Loose)?.(1,2).E.A} } var result=[new C().r(),new C().s(),N.v].join()", "true,0,true,2,1"),
                List.of("var log=\"\";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return (x?.n.E.A[(log+=\"k\",\"m\")])(log+=\"a\")} var result:Loose; try{result=read(null)}catch(e:Loose){result=[e.name,log,N.v].join()}", "TypeError,a,1"),
                List.of("var log=\"\";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return (x?.n.E.A.m)(log+=\"a\")} const A={m(this:Loose){return this===A}}; var result=[read({n:{E:{A}}}),log,N.v].join()", "true,a,1"),
                List.of("var log=\"\";", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return (x?.n.E.A.m)(log+=\"a\")} var result:Loose; try{result=read(undefined)}catch(e:Loose){result=[e.name,log,N.v].join()}", "TypeError,a,1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } function* g(x:Loose):Loose{return x.m?.(yield 1,2).E.A} const o={m(a:Loose,b:Loose){return {E:{A:a+b}}}}; const i=g(o),j=g(o); i.next();j.next(); var result=[i.next(5).value,j.next(6).value,N.v].join()", "7,8,1"),
                List.of("var log=\"\";", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class M{} namespace M { export const enum E { A=7 } export const v=1 } const base=()=>{log+=\"b\";return N}, key=(c:Loose):string=>{log+=\"k\";return \"x\"}; class C extends base() { static [key(class D extends M{})](){} } function read(x:ID<typeof N>){return x.E.A} var result=[read(C),log].join()", "42,bk"),
                List.of(";", "class N{} namespace N { export const enum E { A=42 } export const v=1 } const C=class extends (class extends N{}){}; function read(x:ID<typeof N>){return x.E.A} var result=[read(C),Object.getPrototypeOf(C).name===\"\"].join()", "42,true"),
                List.of("namespace Q { export const enum E { A=73 } export const v=1 } function q(x:ID<typeof Q>){return x.E.A} q(Q);", "namespace N { export const enum E { A=42 } export const v=1 } namespace Q { export const enum G { B=5 } export const w=1 } function read(x:ID<typeof Q>){return [x.E.A,x.G.B].join()} var result=[read(Q),q(Q)].join()", "73,5,73"),
                List.of("var _constants_x=1, _constants_0123=2, _constants_zzzzzzzzzzzzzzzz=3;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),_constants_x].join()", "42,1"),
                List.of("var _constants_0123456789abcdef=1;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),_constants_0123456789abcdef].join()", "42,1"),
                List.of("(Object.prototype as Loose).extra=1;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=read(N)", "42"),
                List.of("var calls=0; Object.setPrototypeOf(globalThis,new Proxy(Object.getPrototypeOf(globalThis),{ownKeys(o){calls++;throw Error()}}))", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.setPrototypeOf(globalThis,new Proxy(Object.getPrototypeOf(globalThis),{ownKeys(o){calls++;return Reflect.ownKeys(o)}}))", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.setPrototypeOf(globalThis,new Proxy(Object.getPrototypeOf(globalThis),{getPrototypeOf(o){calls++;return Reflect.getPrototypeOf(o)}}))", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.setPrototypeOf(globalThis,new Proxy(Object.getPrototypeOf(globalThis),{getPrototypeOf(){throw RangeError()}}))", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.setPrototypeOf(globalThis,new Proxy(Object.getPrototypeOf(globalThis),{getOwnPropertyDescriptor(o,k){calls++;return Reflect.getOwnPropertyDescriptor(o,k)}}))", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),calls].join()", "42,0"),
                List.of("var calls=0; Object.defineProperty(globalThis,\"E\",{value:{},writable:false,configurable:true});", "\"use strict\"; enum E {A=1} var result=E.A", "1"),
                List.of("var calls=0; let seen=\"\";Object.defineProperty(globalThis,\"E\",{configurable:true,get(){calls++;return {}},set(v){seen+=typeof v}});", "enum E {A=1} var result=[seen,calls].join()", ",1"),
                List.of("var calls=0; var seen=\"\";Object.defineProperty(globalThis,\"E\",{configurable:true,get(){calls++;return {}},set(v){seen+=typeof v}});", "enum E {A=1} var result=[seen,calls].join()", ",1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){calls++;return calls===1?undefined:()=>1}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){calls++;return calls===1?()=>undefined:undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){calls++;return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){calls++;return null}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){calls++;return ()=>undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(Number.prototype,\"m\",{get(){calls++;return ()=>({E:{A:3}})}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; (Number.prototype as any).m=null", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; (Number.prototype as any).m=()=>undefined", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; (Number.prototype as any).m=()=>({E:{A:3}})", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(1),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; Object.defineProperty(String.prototype,\"m\",{get(){calls++;return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(String.prototype,\"m\",{get(){calls++;return null}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(String.prototype,\"m\",{get(){calls++;return calls===1?undefined:()=>1}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(String.prototype,\"m\",{get(){calls++;return calls===1?()=>undefined:undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(String.prototype,\"m\",{get(){calls++;return ()=>undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(String.prototype,\"m\",{get(){calls++;return ()=>({E:{A:3}})}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; (String.prototype as any).m=null", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; (String.prototype as any).m=()=>undefined", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; (String.prototype as any).m=()=>({E:{A:3}})", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(\"s\"),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; Object.defineProperty(Boolean.prototype,\"m\",{get(){calls++;return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Boolean.prototype,\"m\",{get(){calls++;return null}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Boolean.prototype,\"m\",{get(){calls++;return calls===1?undefined:()=>1}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Boolean.prototype,\"m\",{get(){calls++;return calls===1?()=>undefined:undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(Boolean.prototype,\"m\",{get(){calls++;return ()=>undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(Boolean.prototype,\"m\",{get(){calls++;return ()=>({E:{A:3}})}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; (Boolean.prototype as any).m=null", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; (Boolean.prototype as any).m=()=>undefined", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; (Boolean.prototype as any).m=()=>({E:{A:3}})", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(false),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; Object.defineProperty(BigInt.prototype,\"m\",{get(){calls++;return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(BigInt.prototype,\"m\",{get(){calls++;return null}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(BigInt.prototype,\"m\",{get(){calls++;return calls===1?undefined:()=>1}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(BigInt.prototype,\"m\",{get(){calls++;return calls===1?()=>undefined:undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(BigInt.prototype,\"m\",{get(){calls++;return ()=>undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(BigInt.prototype,\"m\",{get(){calls++;return ()=>({E:{A:3}})}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; (BigInt.prototype as any).m=null", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; (BigInt.prototype as any).m=()=>undefined", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; (BigInt.prototype as any).m=()=>({E:{A:3}})", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(1n),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; Object.defineProperty(Symbol.prototype,\"m\",{get(){calls++;return undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Symbol.prototype,\"m\",{get(){calls++;return null}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Symbol.prototype,\"m\",{get(){calls++;return calls===1?undefined:()=>1}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; Object.defineProperty(Symbol.prototype,\"m\",{get(){calls++;return calls===1?()=>undefined:undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(Symbol.prototype,\"m\",{get(){calls++;return ()=>undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; Object.defineProperty(Symbol.prototype,\"m\",{get(){calls++;return ()=>({E:{A:3}})}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; (Symbol.prototype as any).m=null", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", ",1,1"),
                List.of("var calls=0; (Symbol.prototype as any).m=()=>undefined", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "TypeError,1"),
                List.of("var calls=0; (Symbol.prototype as any).m=()=>({E:{A:3}})", "namespace N { export const enum E { A=42 } export const v=1 } const k:any={toString(){ calls++;return \"m\" }}; function read(x:Loose){return x[k]?.().E.A} var result;try {result=[read(Symbol()),calls,N.v].join()}catch(e){result=[(e as Error).name,calls].join()}", "3,1,1"),
                List.of("var calls=0; Object.defineProperty(String.prototype,\"m\",{configurable:true,get(){calls++;return calls===2?function(this:Loose){\"use strict\";return {E:{A:typeof this}}}:undefined}})", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:Loose){return x.m?.().E.A} var result=[read(\"s\"),read(\"s\"),read(\"s\"),calls,N.v].join()", ",string,,3,1"),
                List.of(";", "class N{} namespace N { export const enum E { A=42 } export const v=1 } class Q extends N{} namespace Q { export const enum E { A=7 } export const v=1 } function make(b:Loose,d:number):Loose{return class extends b{[(d>0&&[N,Q].forEach(o=>{try{make(o,d-1)}catch{}}),d===1?(()=>{throw Error()})():\"k\")](){}}} function read(x:ID<typeof N>){return x.E.A} var result=[read(make(N,2)),read(make(Q,2)),read(make(N,0))].join()", "42,7,42"),
                List.of("namespace N { export const enum E { A=42 } export const v=1 } function first(x:ID<typeof N>){return x.E.A} first(N);", "namespace Q { export const enum E { A=7 } export const v=1 } function second(x:ID<typeof N>){return x.E.A} var result=[first(N),second(N),first(Q as Loose),second(Q as Loose)].join()", "42,42,7,7"),
                List.of("var _constants_shared=1;", "namespace N { export const enum E { A=42 } export const v=1 } function read(x:ID<typeof N>){return x.E.A} var result=[read(N),_constants_shared].join()", "42,1"),
                List.of(";", "var log:Loose[]=[]; enum E {A=1} var first=E; enum E {B=2} var result=[E===first,E.A,E.B,E[2]].join()", "true,1,2,B"),
                List.of("var E:Loose=null;", "var result:Loose; { enum E {A=(log=typeof E,1)} result=[E.A,log].join() } var log:Loose", "1,object"),
                // V8 can force strict mode. Compare the scope of eval with the same argument in a direct call.
                List.of("function direct(y=eval('var a=1;1'),z=eval('typeof a')){return [z,eval('typeof a')].join()}", "namespace N { export const enum E { A=42 } export const v=1 } var calls=0; function read(x:Loose,y=x.m?.(eval('var a=1;++calls')).E.A,z=eval('typeof a')){return [y,[z,eval('typeof a')].join()===direct()]} var result=[N.v,read({n:9,m(){return {E:{A:this.n}}}}),read({})[0],calls].join()", "1,9,true,,1"),
                List.of(";", "namespace N { export const enum E { A=42 } export const v=1 } const iter=Array.prototype[Symbol.iterator]; var count=0; Array.prototype[Symbol.iterator]=function(){count++;return iter.call(this)}; function read(o:Loose,x=o.m?.(eval('1')).E.A){return x} var result=[read({m(){return N}}),count].join()", "42,0"),
                // With its own declaration of the enum, the second script has the value itself.
                List.of("namespace N { export const enum E { A = 42 } export const x = 1 }", "declare namespace N { const enum E { A = 42 } const x: number } function read(x: typeof N) { return x.E.A } var result = read(N)", "42"))) {
            int count = row.size() - 1;
            try (V8Runtime runtime = V8Host.getV8Instance().createV8Runtime()) {
                String result;
                try {
                    for (String code : row.subList(0, count)) {
                        runtime.getExecutor(swc4j.transpile(code, options).getCode()).executeVoid();
                    }
                    result = runtime.getExecutor("String(result)").executeString();
                } catch (JavetExecutionException e) {
                    result = e.getScriptingError().getDetailedMessage().split(":")[0];
                }
                assertThat(result).as(String.join("\n", row)).isEqualTo(row.get(count));
            }
        }
    }

    @Test
    public void testScriptWithJsxRuntimeImport() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Jsx)
                .setJsx(Swc4jJsxRuntimeOption.Automatic()).setSourceMap(Swc4jSourceMapOption.None);
        for (String script : List.of("function f() { return await() }", "function f(a, a) {}", "with (o) { f() }")) {
            String code = script + "\nconst view = <C/>;";
            assertThatThrownBy(() -> swc4j.transpile(code, options.setModuleKind(Swc4jModuleKind.Auto)))
                    .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("ES module").hasMessageContaining(":1:");
            assertThat(swc4j.transpile(code, options.setModuleKind(Swc4jModuleKind.Cjs)).getCode())
                    .contains("require(\"react/jsx-runtime\")");
        }
        // The output waits for the same value as the one of a module.
        assertThat(swc4j.transpile("const a = (await(p)).id;\nconst view = <C/>;",
                options.setModuleKind(Swc4jModuleKind.Auto)).getCode())
                .contains("const a = (await p).id;");
        assertThatThrownBy(() -> swc4j.transpile("var await = 1;\nconst view = <C/>;",
                options.setVarDeclImports(true)))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("await import()").hasMessageContaining(":1:5");
        options.setVarDeclImports(false);
        assertThatThrownBy(() -> swc4j.transpile("!();", options))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining("Parenthesized expression cannot be empty")
                .hasMessageContaining(":1:2");
    }

    /**
     * swc panics while transpiling an assignment to a parenthesized call, and jni turns the panic
     * into a {@link RuntimeException}. This pins the behavior until swc is upgraded.
     */
    @Test
    public void testStaticFieldsWithAwait() throws Exception {
        String pre = "class await { static B = class { constructor(x) { this.x = x; } }; constructor() { this.x = 42; } } ";
        String post = "Array.prototype[Symbol.iterator] = function* () { yield 8; }; ";
        assertEcmaDecoratorResults(SimpleMap.of(
                pre + "class C { static x = new await(); static #y = new await.B(7); static y = C.#y; static z = new await; } `${C.x.x},${C.y.x},${C.z.x}`;",
                "42,7,42",
                "class C { static f = (await = 1, b = 2) => await * 10 + b; static g = (a, ...await) => await.length; } " + post + "`${C.f(3, 4)},${C.f()},${C.g(1, 2, 3)},${C.f.length},${C.g.length},${C.f.name}`;",
                "34,12,2,0,1,f",
                "class C { static f = (await) => eval('typeof _arg + await'); static g = (await = 1) => eval('typeof _\\\\u0061rg + await'); } `${C.f(42)},${C.g()}`;",
                "undefined42,undefined1"));
    }

    @Test
    public void testSwcPanicOnAssignmentToParenthesizedCall() {
        String code = "(f()) += 1;";
        assertThatThrownBy(() -> swc4j.transpile(code, jsModuleTranspileOptions))
                .isExactlyInstanceOf(RuntimeException.class)
                .hasMessage("Rust panic: non-string panic payload");
    }

    @Test
    public void testTypeScriptWithCaptureTokens() throws Swc4jCoreException {
        String code = "function add加法(a變量:number, b變量:number) { return a變量+b變量; }";
        Swc4jTranspileOutput output = swc4j.transpile(code, tsModuleTranspileOptions
                .setCaptureTokens(true));
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        List<Swc4jToken> tokens = output.getTokens();
        assertThat(tokens).isNotNull();
        assertThat(tokens.size()).isEqualTo(18);
        assertThat(tokens.get(0).getType()).isEqualTo(Swc4jTokenType.Function);
        assertThat(tokens.get(0).isLineBreakAhead()).isTrue();
        assertThat(tokens.get(12).getType()).isEqualTo(Swc4jTokenType.Return);
        assertThat(tokens.get(12).isLineBreakAhead()).isFalse();
        tokens.forEach(token -> assertThat(token.getText())
                .isEqualTo(code.substring(token.getSpan().getStart(), token.getSpan().getEnd())));
    }

    @Test
    public void testTypeScriptWithComments() throws Swc4jCoreException {
        String code = "let a: /* Comment 1 */ number = 1; // Comment 2";
        Swc4jTranspileOutput output = swc4j.transpile(code, tsModuleTranspileOptions
                .setCaptureComments(true)
                .setKeepComments(true)
                .setSourceMap(Swc4jSourceMapOption.None));
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getCode()).isEqualTo("let a = /* Comment 1 */ 1; // Comment 2\n");
        assertThat(output.getComments().getLeading().size()).isEqualTo(1);
        assertThat(output.getComments().getTrailing().size()).isEqualTo(1);
        List<Swc4jComment> comments = output.getComments().getLeading(23);
        assertThat(comments.size()).isEqualTo(1);
        Swc4jComment comment = comments.get(0);
        assertThat(comment.getKind()).isEqualTo(Swc4jCommentKind.Block);
        assertThat(comment.getSpan().getStart()).isEqualTo(7);
        assertThat(comment.getSpan().getEnd()).isEqualTo(22);
        assertThat(comment.getSpan().getLine()).isEqualTo(1);
        assertThat(comment.getSpan().getColumn()).isEqualTo(8);
        assertThat(comment.getText()).isEqualTo(" Comment 1 ");
        comments = output.getComments().getTrailing(34);
        assertThat(comments.size()).isEqualTo(1);
        comment = comments.get(0);
        assertThat(comment.getKind()).isEqualTo(Swc4jCommentKind.Line);
        assertThat(comment.getSpan().getStart()).isEqualTo(35);
        assertThat(comment.getSpan().getEnd()).isEqualTo(47);
        assertThat(comment.getSpan().getLine()).isEqualTo(1);
        assertThat(comment.getSpan().getColumn()).isEqualTo(36);
        assertThat(comment.getText()).isEqualTo(" Comment 2");
        assertThat(output.getComments().hasLeading(23)).isTrue();
        assertThat(output.getComments().hasTrailing(34)).isTrue();
        comments = output.getComments().getComments();
        assertThat(comments.size()).isEqualTo(2);
    }

    @Test
    public void testTypeScriptWithInlineSourceMap() throws Swc4jCoreException {
        String code = "function add(a:number, b:number) { return a+b; }";
        String expectedCode = """
                function add(a, b) {
                  return a + b;
                }
                """;
        String expectedSourceMapPrefix = "//# sourceMappingURL=data:application/json;base64,";
        Swc4jTranspileOutput output = swc4j.transpile(code, tsModuleTranspileOptions);
        assertThat(output).isNotNull();
        assertThat(output.getCode().substring(0, expectedCode.length())).isEqualTo(expectedCode);
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(
                output.getCode().substring(
                        expectedCode.length(),
                        expectedCode.length() + expectedSourceMapPrefix.length())
        ).isEqualTo(
                expectedSourceMapPrefix
        );;
        assertThat(output.getSourceMap()).isNull();
    }

    @Test
    public void testTypeScriptWithoutComments() throws Swc4jCoreException {
        String code = "let a: /* Comment 1 */ number = 1; // Comment 2";
        Swc4jTranspileOutput output = swc4j.transpile(code, tsModuleTranspileOptions
                .setKeepComments(false)
                .setSourceMap(Swc4jSourceMapOption.None));
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getCode()).isEqualTo("let a = 1;\n");
        assertThat(output.getComments()).isNull();
    }

    @ParameterizedTest
    @EnumSource(Swc4jParseMode.class)
    public void testTypeScriptWithoutInlineSourceMap(Swc4jParseMode parseMode)
            throws Swc4jCoreException, MalformedURLException {
        String code = "function add(a:number, b:number) { return a+b; }";
        String expectedCode = """
                function add(a, b) {
                  return a + b;
                }
                """;
        String filePath = "file:///abc.ts";
        URL specifier = URI.create(filePath).toURL();
        String[] expectedProperties = new String[]{
                "version", "sources", "sourcesContent", filePath, "names", "mappings"};
        Swc4jTranspileOutput output = swc4j.transpile(code, tsModuleTranspileOptions
                .setParseMode(parseMode)
                .setSpecifier(specifier)
                .setMediaType(Swc4jMediaType.TypeScript)
                .setSourceMap(Swc4jSourceMapOption.Separate));
        assertThat(output).isNotNull();
        assertThat(output.getCode()).isEqualTo(expectedCode);
        Swc4jParseMode expectedParseMode = parseMode;
        if (expectedParseMode == Swc4jParseMode.Program) {
            expectedParseMode = Swc4jParseMode.Script;
        }
        assertThat(output.getParseMode()).isEqualTo(expectedParseMode);
        assertThat(output.getSourceMap()).isNotNull();
        Stream.of(expectedProperties).forEach(p -> assertThat(output.getSourceMap())
                .as(p + " should exist in the source map")
                .contains("\"" + p + "\""));
        assertThat(output.getComments()).isNull();
    }

    @Test
    public void testWrongMediaType() {
        String code = "function add(a:number, b:number) { return a+b; }";
        assertThatThrownBy(() -> swc4j.transpile(code, jsModuleTranspileOptions))
                .isInstanceOf(Swc4jCoreException.class)
                .hasMessageContaining("Expected ','")
                .hasMessageContaining("file:///main.js:1:15")
                .hasMessageContaining("function add(a:number, b:number) { return a+b; }");
    }
}
