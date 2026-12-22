/*
 * Copyright (c) 2024-2026. caoccao.com Sam Cao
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
                List.of("z", method + pollution + "import V = F.name; export = V;", "exports "))) {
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
    public void testCommonJsParseModes() throws Swc4jCoreException {
        String code = "import \"./dep7.mjs\";";
        for (var mediaType : List.of(Swc4jMediaType.Cjs, Swc4jMediaType.Cts)) {
            var options = new Swc4jTranspileOptions().setMediaType(mediaType).setSourceMap(Swc4jSourceMapOption.None);
            for (var mode : List.of(Swc4jParseMode.Program, Swc4jParseMode.Module)) {
                options.setParseMode(mode);
                if (mediaType == Swc4jMediaType.Cjs && mode == Swc4jParseMode.Program) {
                    assertThatThrownBy(() -> swc4j.transpile(code, options)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("module");
                } else {
                    assertThat(swc4j.transpile(code, options).getCode()).isEqualTo("require(\"./dep7.mjs\");\n");
                }
            }
        }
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
                // A nested namespace uses an existing setter.
                "namespace A { export const a = 1 } let v: any; Object.defineProperty(A, 'x', { set(x) { v = x } }); "
                        + "namespace A { export namespace x { export const y = 1 } } export = [v.y];",
                "[1]",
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
