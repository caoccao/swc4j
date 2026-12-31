/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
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

package com.caoccao.swc4j.compiler;

import com.caoccao.swc4j.exceptions.JsTypeError;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import java.util.List;

/**
 * Tests for the text of numbers, lists, objects and errors in compiled programs.
 */
public class TestByteCodeCompilerText extends BaseTestCompilePrograms {

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComputedTemplateArrayProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function tag(strings: TemplateStringsArray, ...values: Array<any>): String {
                  return strings["length"] + ":" + values["length"];
                }
                function f() {
                  return tag`a${1}b`;
                }""")).isEqualTo("2:1");
        Assertions.assertThat(run(jdkVersion, "$", """
                function tag(strings: TemplateStringsArray, ...values: any[]) { return strings["raw"][1]; }
                function f() { return tag`a${1}b`; }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMembersInText(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up = "UP", Down = "DOWN"
                }
                const T: Record<string, number> = {
                  [D.Up]: 1, [D.Down]: -1
                };
                export function f(): Object {
                  const d: D = D.Up;
                  return [T[d], d === D.Up, `${d}!`, JSON.stringify({d})]
                }""")).hasToString("[1.0, true, UP!, {\"d\":\"UP\"}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionValuesAsTags(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const count = (s: TemplateStringsArray, ...v: Array<number>) => v.length;
                function f() {
                  return count`${1}${2}`;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                const sql = { raw: (s: TemplateStringsArray, v: number) => s[0] + v / 2 };
                function f() {
                  return sql.raw`x${5}`;
                }""")).isEqualTo("x2.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function join(s: Array<string>, ...v: Array<any>) {
                  return s.join("|");
                }
                function f() {
                  return join`a${1}bc`;
                }""")).isEqualTo("a|bc");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testHooksInJson(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  toJSON(key: string): string {
                    return "key=" + key;
                  }
                }
                function f() {
                  return JSON.stringify({ a: new C() });
                }""")).isEqualTo("{\"a\":\"key=a\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x = 1;
                  toJSON = "data";
                }
                function f() {
                  return JSON.stringify(new C());
                }""")).isEqualTo("{\"x\":1,\"toJSON\":\"data\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let o = { a: 1, toJSON: () => "yes" };
                  return JSON.stringify(o);
                }""")).isEqualTo("\"yes\"");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x = 1;
                  toJSON(): C {
                    return this;
                  }
                }
                function f() {
                  return JSON.stringify(new C());
                }""")).isEqualTo("{\"x\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  toJSON(): string {
                    return "ok";
                  }
                }
                function f() {
                  return JSON.stringify([new C()], (k: string, v: any) => (k === "0" ? typeof v : v));
                }""")).isEqualTo("[\"string\"]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  toJSON(key: string) {
                    return "k=" + key;
                  }
                }
                class D {
                  x = 1;
                  toJSON() {
                    return { d: this.x };
                  }
                }
                function f() {
                  return JSON.stringify({ a: new C(), l: [new C(), new D()], d: new D() }) +
                    JSON.stringify(new C()) + JSON.stringify([new D()], null, 1);
                }"""))
                .isEqualTo("{\"a\":\"k=a\",\"l\":[\"k=0\",{\"d\":1}],\"d\":{\"d\":1}}\"k=\"[\n {\n  \"d\": 1\n }\n]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x = 1;
                  toJSON() {
                    return this;
                  }
                }
                class N {
                  n: any = null;
                  toJSON() {
                    return { n: this.n };
                  }
                }
                function f() {
                  let a = new N();
                  a.n = new N();
                  let r = "";
                  let o: any = {};
                  o.o = o;
                  try {
                    JSON.stringify(o);
                  } catch (e) {
                    r = "cyc";
                  }
                  return JSON.stringify([new C(), new C(), a]) + r;
                }""")).isEqualTo("[{\"x\":1},{\"x\":1},{\"n\":{\"n\":null}}]cyc");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let o = { a: 1, toJSON: (k: string) => "yes" + k };
                  return JSON.stringify(o) + JSON.stringify({ o }) + JSON.stringify([o]);
                }""")).isEqualTo("\"yes\"{\"o\":\"yeso\"}[\"yes0\"]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x = 1;
                  toJSON = "data";
                  f = () => 1;
                }
                function f() {
                  return JSON.stringify(new C()) + JSON.stringify([() => 1, undefined, null]) +
                    JSON.stringify({ a: () => 1, b: undefined ?? "u" });
                }""")).isEqualTo("{\"x\":1,\"toJSON\":\"data\"}[null,null,null]{\"b\":\"u\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  v = 2;
                  toJSON() {
                    return [this.v];
                  }
                }
                function f() {
                  let l: Array<string> = [];
                  let r = JSON.stringify({ c: new C(), n: 5 }, (k: string, v: any) => {
                    l.push(k + ":" + typeof v + Array.isArray(v));
                    return typeof v === "number" ? v * 2 : v;
                  });
                  return r + l.join();
                }""")).isEqualTo("{\"c\":[4],\"n\":10}:objectfalse,c:objecttrue,0:numberfalse,n:numberfalse");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInstancesInJson(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: string;
                  age: number
                }
                export function f(): string {
                  const u: User = {name: "Ada", age: 36};
                  return JSON.stringify(u)
                }""")).isEqualTo("{\"name\":\"Ada\",\"age\":36}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: string
                }
                export function f(): string {
                  const users: Array<User> = [{name: "Ada"}];
                  return JSON.stringify({users})
                }""")).isEqualTo("{\"users\":[{\"name\":\"Ada\"}]}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface B {
                  b: number
                }
                interface A {
                  a: B
                }
                export function f(): string {
                  const x: A = {a: {b: 1}};
                  return JSON.stringify(x)
                }""")).isEqualTo("{\"a\":{\"b\":1}}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number
                }
                class Point {
                  x: number = 1
                }
                export function f(): string {
                  const p: P = new Point();
                  return JSON.stringify(p)
                }""")).isEqualTo("{\"x\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: string;
                  age: number;
                  tags: Array<string>;
                  greet(): string
                }
                export function f(): Object {
                  const u: User = {name: "Ada", age: 36, tags: ["x"], greet() {
                    return "hi "+this.name
                  }
                  };
                  return JSON.stringify(u)+u.greet()
                }""")).isEqualTo("{\"name\":\"Ada\",\"age\":36,\"tags\":[\"x\"]}hi Ada");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  y?: number
                }
                export function f(): Object {
                  const p: P = {x: 1};
                  return JSON.stringify(p, ["x", "y"])+JSON.stringify({p, q: null})
                }""")).isEqualTo("{\"x\":1}{\"p\":{\"x\":1},\"q\":null}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  v: number
                }
                class B {
                  v: number = 2;
                  w: string = "w";
                  private s: number = 1
                }
                export function f(): Object {
                  const a: A = new B();
                  const o = {...a, z: 1};
                  return JSON.stringify(o)
                }""")).isEqualTo("{\"v\":2,\"w\":\"w\",\"z\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface N {
                  v: number;
                  p?: N;
                  kids: Array<N>
                }
                export function f(): Object {
                  const r: N = {v: 1, kids: []};
                  const c: N = {v: 2, kids: [], p: r};
                  r.kids.push(c);
                  let e = "";
                  try {
                    JSON.stringify(r)
                  } catch (x) {
                    e = x instanceof TypeError?"T": "?"
                  }
                  return [e, c.p!.v, r.kids[0].p === r]
                }""")).hasToString("[T, 1.0, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class T {
                  private s: number = 5;
                  d: number = 1;
                  toJSON() {
                    return {secs: this.s, d: [this.d, null]}
                  }
                }
                export function f(): Object {
                  return JSON.stringify([new T(), {t: new T()}])
                }""")).isEqualTo("[{\"secs\":5,\"d\":[1,null]},{\"t\":{\"secs\":5,\"d\":[1,null]}}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  a: number;
                  f(): number;
                  g: (x: number) => number
                }
                export function f(): Object {
                  const i: I = {a: 1, f: () => 2, g: x => x};
                  const o = {a: 1, h: (x: number) => x, l: [1, (x: number) => x]};
                  return JSON.stringify(i)+JSON.stringify(o)
                }""")).isEqualTo("{\"a\":1}{\"a\":1,\"l\":[1,null]}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceLiteralStringConversion(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Point {
                  x: int;
                }
                function f() {
                  const p: Point = { x: 3 };
                  return `${p}`;
                }""")).isEqualTo("[object Object]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Point {
                  x: int;
                }
                function f() {
                  const l: Array<Point> = [{ x: 3 }];
                  try {
                    throw new Error("bad " + l);
                  } catch (e) {
                    return (e as Error).message;
                  }
                }""")).isEqualTo("bad [object Object]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testListsAndObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return `${[1,2]}`
                }""")).isEqualTo("1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<int> = [1, 2];
                  return "x"+a
                }""")).isEqualTo("x1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return [1, [2, [3, 4]]].join()
                }""")).isEqualTo("1,2,3,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return ""+ {
                    a: 1
                  }
                }""")).isEqualTo("[object Object]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLoneSurrogatesInJson(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return JSON.stringify("\\ud800").length
                }""")).isEqualTo(8);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamesOfErrors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  constructor(m: string) {
                    super(m);
                    this.name = "E1"
                  }
                }
                export function f(): string {
                  try {
                    throw new E1("x")
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("E1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  name: string = "E1"
                }
                export function f(): string {
                  try {
                    throw new E1("x")
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("E1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  constructor(m: string, public code: number) {
                    super(m);
                    this.name = "E1"
                  }
                }
                function g(c: number): void {
                  if (c>1) {
                    throw new E1("big", c)
                  }
                  if (c>0) {
                    throw new TypeError("t")
                  }
                }
                export function f(): Object {
                  const r: Array<string> = [];
                  for (const c of [0, 1, 2]) {
                    try {
                      g(c);
                      r.push("ok")
                    } catch (e) {
                      if (e instanceof E1) {
                        r.push(e.name+e.code+e.message)
                      } else if (e instanceof Error) {
                        r.push(e.name+e.message)
                      }
                    }
                  }
                  return r
                }""")).hasToString("[ok, TypeErrort, E12big]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [new Error("a").name, new TypeError("a").name, new RangeError("a").name, new SyntaxError("a").name, new ReferenceError("a").name, new EvalError("a").name, new URIError("a").name]
                }""")).hasToString("[Error, TypeError, RangeError, SyntaxError, ReferenceError, EvalError, URIError]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const e = new RangeError("a");
                  e.name = "X";
                  e.message = "b";
                  return [`${e}`, e.name, e.message, `${new URIError("u")}`]
                }""")).hasToString("[X: b, X, b, URIError: u]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends TypeError {
                  constructor(m: string) {
                    super(m)
                  }
                }
                export function f(): Object {
                  const e = new E1("q");
                  const a = `${e}`;
                  e.name = "E1";
                  return [a, `${e}`]
                }""")).hasToString("[TypeError: q, E1: q]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNegativePaddingLengths(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const width: number = -Infinity;
                  return "abc".padStart(width, "x");
                }""")).isEqualTo("abc");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return "abc".padEnd(-2147483648);
                }""")).isEqualTo("abc");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  return `Total: ${t}`
                }""")).isEqualTo("Total: 5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function pct(a: number, b: number): string {
                  return a/b*100+"%"
                }
                export function f(): string {
                  return pct(1, 20)
                }""")).isEqualTo("5%");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<number> = [1, 2];
                  return a.join()
                }""")).isEqualTo("1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 10000000;
                  return ""+t
                }""")).isEqualTo("10000000");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 0.00001;
                  return ""+t
                }""")).isEqualTo("0.00001");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const t: number = 100;
                  return (""+t).length
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  return ""+(""+t === "5")
                }""")).isEqualTo("true");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  const o = {"5": "x"};
                  return o[t]
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  const o: Record<string, string> = {
                    "5": "x"
                  };
                  return o[t]
                }""")).isEqualTo("x");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testObjectPrimitiveConversion(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                function f() {
                  const a = { toString: "hi" };
                  return a.toString();
                }""",
                "toString is not a function");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  const a = { toString: "hi" };
                  return "" + a;
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("Cannot convert object to primitive value");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const a = { toString: () => 1.0 };
                  return ["" + a, "" + 1.0];
                }""")).isEqualTo(List.of("1", "1"));
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  const a = { toString: () => ({ x: 1 }) };
                  return "" + a;
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("Cannot convert object to primitive value");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOwnToStringReturnTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const x = { toString: () => 42 };
                  return x.toString() + 1;
                }""")).isEqualTo(43);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const a = { toString: () => 42 };
                  return typeof a.toString();
                }""")).isEqualTo("number");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const a = { toString: () => 42 };
                  return a.toString?.();
                }""")).isEqualTo(42);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const a = { toString: () => 1.0 };
                  return a.toString?.();
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const a = { toString: () => 42 };
                  return a["toString"]?.();
                }""")).isEqualTo(42);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const a = { toString: () => true };
                  return a.toString?.();
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPropertyListsInJson(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  y: number;
                }
                function f() {
                  let n = 0;
                  let a: P = {
                    get x() {
                      return ++n;
                    },
                    get y() {
                      return ++n;
                    }
                  };
                  let r = JSON.stringify(a, ["y"]);
                  return r + ":" + n;
                }""")).isEqualTo("{\"y\":1}:1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  y: number;
                }
                function f() {
                  let n = 0;
                  let a: P = {
                    get x() {
                      return ++n;
                    },
                    get y() {
                      return ++n;
                    }
                  };
                  let r = JSON.stringify(a, (k: string, v: any) => (k === "x" ? ++n : v));
                  return r + ":" + n;
                }""")).isEqualTo("{\"x\":2,\"y\":3}:3");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: Record<number, string> = { 1: "a", 2: "b" };
                  return JSON.stringify(x, ["2", "1"]);
                }""")).isEqualTo("{\"2\":\"b\",\"1\":\"a\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = { 1: "a", 2: "b" };
                  let i: number = 1;
                  return JSON.stringify(a, [i]);
                }""")).isEqualTo("{\"1\":\"a\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  y: number;
                }
                function f() {
                  let l: Array<string> = [];
                  let a: P = {
                    get x() {
                      l.push("x");
                      return 1;
                    },
                    get y() {
                      l.push("y");
                      return 2;
                    },
                  };
                  let r = JSON.stringify([a, a], ["y"]) + JSON.stringify(a, ["y", "x", "y", "zz"]);
                  return r + l.join("");
                }""")).isEqualTo("[{\"y\":2},{\"y\":2}]{\"y\":2,\"x\":1}yyyx");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: Record<number, string> = { 1: "a", 2: "b", 10: "c" };
                  let l: any[] = [10, "2", 1.0];
                  return JSON.stringify(x, l) + JSON.stringify({ a: 1, b: { a: 2, c: 3 } }, ["a", "b"], 2);
                }"""))
                .isEqualTo("{\"10\":\"c\",\"2\":\"b\",\"1\":\"a\"}{\n  \"a\": 1,\n  \"b\": {\n    \"a\": 2\n  }\n}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testShortestNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: number = 1e23;
                  return JSON.stringify([a, 5e-324]);
                }""")).isEqualTo("[1e+23,5e-324]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return JSON.stringify({ a: [], b: {}, c: [[1], { d: 1 }] }, null, "--") +
                    JSON.stringify([1.5, -0, 1e21, 1e-7, 123456789012345680000, 0.1 + 0.2, NaN]);
                }"""))
                .isEqualTo("{\n--\"a\": [],\n--\"b\": {},\n--\"c\": [\n----[\n------1\n----],\n----{\n------\"d\": 1\n---"
                        + "-}\n--]\n}[1.5,0,1e+21,1e-7,123456789012345680000,0.30000000000000004,null]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStringPositionConversions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return "hello".slice(1.5);
                }""")).isEqualTo("ello");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const n: number = NaN;
                  return "a,b,a".lastIndexOf("a", n);
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const n: number = Infinity;
                  return "a,b".split(",", n);
                }""")).hasToString("[]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTemplateIdentityAndTypeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function id(s: TemplateStringsArray) {
                  return s;
                }
                function same() {
                  return id`x`;
                }
                function f() {
                  return [same() === same(), id`x` === id`x`];
                }""")).hasToString("[true, false]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function list<T>(s: TemplateStringsArray, ...v: Array<T>): Array<T> {
                  return v;
                }
                function f() {
                  const r = list<number>`${5}${7}`;
                  return r[0] / 2;
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTemplateListMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function html(s: TemplateStringsArray, ...v: Array<any>) {
                  return s.reduce((all, part, i) => all + part + (i < v.length ? v[i] : ""), "");
                }
                function f() {
                  return html`a${1}b${"x"}c`;
                }""")).isEqualTo("a1bxc");
        Assertions.assertThat(run(jdkVersion, "$", """
                function tag(s: TemplateStringsArray, ...v: Array<any>) {
                  return s.map((x) => x.toUpperCase()).slice(1);
                }
                function f() {
                  return tag`a${1}b`;
                }""")).hasToString("[B]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTextOfErrors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  try {
                    throw new Error("x")
                  } catch (e) {
                    return `${e}`
                  }
                }""")).isEqualTo("Error: x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return new Error("x").toString()
                }""")).isEqualTo("Error: x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return new TypeError("x").toString()
                }""")).isEqualTo("TypeError: x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return new Error().message
                }""")).isEqualTo("");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Array<string> = [];
                  for (const s of ["{", "[1,", "1"]) {
                    try {
                      r.push(String2(JSON.parse(s)))
                    } catch (e: any) {
                      r.push(e.name)
                    }
                  }
                  return r
                }
                function String2(x: any): string {
                  return ""+x
                }""")).hasToString("[SyntaxError, SyntaxError, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let r = "";
                  try {
                    try {
                      throw new RangeError("a")
                    } finally {
                      r += "f"
                    }
                  } catch (e) {
                    r += e instanceof RangeError?"R": "?";
                    r += `${e}`
                  }
                  return r
                }""")).isEqualTo("fRRangeError: a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUnicodeCaseInsensitivePatterns(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return ["É".search(/é/i), "ÄB".search(/[à-ý]b/i)];
                }""")).hasToString("[0, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return "Привет МИР".match(/мир/i)?.[0];
                }""")).isEqualTo("МИР");
    }
}
