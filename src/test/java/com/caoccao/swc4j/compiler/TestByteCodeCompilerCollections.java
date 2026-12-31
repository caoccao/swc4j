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

import com.caoccao.swc4j.exceptions.JsRangeError;
import com.caoccao.swc4j.exceptions.JsTypeError;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

/**
 * Tests for lists, maps, Java arrays and destructuring in compiled programs.
 */
public class TestByteCodeCompilerCollections extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testArrayHoles(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [1, , 3]
                }""")).hasToString("[1, null, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = [1, , 3];
                  return a.length
                }""")).isEqualTo(3);
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const a: int[] = [1, , 3];
                  return a.length
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<int >= [1, , 3];
                  return a
                }""")).hasToString("[1, null, 3]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAssignmentsToMembersInPatterns(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  [a[0], a[1]] = [a[1], a[0]];
                  return a
                }""")).hasToString("[2, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int = 0
                }
                export function f(): int {
                  const a: A = new A();
                  [a.x] = [2];
                  return a.x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: Object = null
                }
                export function f(): Object {
                  const a: A = new A();
                  for (a.x of [1, 3]) {}
                  return a.x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int = 1;
                  let b: int = 2;
                  [a, b] = [b, a];
                  return a*10+b
                }""")).isEqualTo(21);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCallbackConversions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  a.push(2.5);
                  return a.map(x => x)
                }""")).hasToString("[1, 2, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [1];
                  const g = (): void => {
                    a = ["x"]
                  };
                  g();
                  return a.map(x => x)
                }""")).hasToString("[x]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  a[0] = "x";
                  return a.map(x => x)
                }""")).hasToString("[x, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = ["x"];
                  {
                    const a = [1];
                    a.push(2)
                  }
                  return a.map(x => x)
                }""")).hasToString("[x]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  a.push(2.5);
                  return a.find(x => x>2)
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  a.push(2.5);
                  return a.filter(x => x>2)
                }""")).hasToString("[2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1];
                  a.push(null);
                  return a.map(x => x)
                }""")).hasToString("[1, null]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [("c" as char), 1].map(x => x)
                }""")).hasToString("[c, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return ["a", "b"].map(x => x.concat("!"))
                }""")).hasToString("[a!, b!]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCallbackIndices(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  return a.map((x, i) => x+i)
                }""")).hasToString("[1, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1, 2];
                  let s: String = "";
                  a.forEach((x, i) => {
                    s += i
                  });
                  return s
                }""")).isEqualTo("01");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return ["a", "b"].map((x, i) => i)
                }""")).hasToString("[0, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return ["a", "b"].filter((x, i, l) => i == l.length-1)
                }""")).hasToString("[b]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharactersOfStrings(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: String, i: int): String {
                  return s[i]
                }
                export function f(): String {
                  return g("abc", 1)
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "abc"[1]
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "abc"[1]
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCopyAfterGetterDeletesKey(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  b?: int;
                }
                function f() {
                  let p: P = {
                    get a() {
                      let x: any = this;
                      delete x.b;
                      return 3;
                    },
                  };
                  p.b = 2;
                  return JSON.stringify({ ...p });
                }""")).isEqualTo("{\"a\":3}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x: int;
                  y?: int;
                }
                function f() {
                  let p: A = {
                    get x() {
                      let d: any = this;
                      delete d.y;
                      return 5;
                    },
                  };
                  p.y = 2;
                  let { ...b } = p;
                  return JSON.stringify(b);
                }""")).isEqualTo("{\"x\":5}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCopyOfIndexedValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let { length, ...b } = a;
                  return JSON.stringify(b);
                }""")).isEqualTo("{\"0\":1,\"1\":2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let x: any = a;
                  return JSON.stringify({ ...x });
                }""")).isEqualTo("{\"0\":1,\"1\":2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return JSON.stringify({ ..."xy" });
                }""")).isEqualTo("{\"0\":\"x\",\"1\":\"y\"}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeclaredElementTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<double >= [1];
                  return a[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Record<String, double >= {a: 1};
                  return r.a/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<number >= [1, 2];
                  return a[0]/a[1]
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(r: Record<String, double>): double {
                  return r.a/2
                }
                export function f(): double {
                  return g({a: 1})
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const t: [double, String] = [1, "a"];
                  return t[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const k: int = 1;
                  const r: Record<Long, String >= {[k]: "x"};
                  const q: long = 1;
                  return r[q]
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  l: Array<A >= [];
                  v: int = 1;
                  g: () => A = () => this
                }
                export function f(): int {
                  const a = new A();
                  a.l.push(a);
                  return a.l[0].l.slice(0)[0].g().l[0].v
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<double >= [];
                  a.push(1);
                  return a[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<double >= [3];
                  a[0] = 1;
                  return a[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Record<String, double >= {};
                  r["a"] = 3;
                  return r["a"]/2
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  let s: double = 0;
                  const a: Array<double >= [1, 2];
                  for (const x of a)s += x;
                  return s
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<Array<int >>= [[1, 2], [3]];
                  return a
                }""")).hasToString("[[1, 2], [3]]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  l: Array<double >= [1]
                }
                export function f(): Object {
                  const a = new A();
                  return a?.l[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  g(): Array<double> {
                    return [1]
                  }
                }
                export function f(): Object {
                  const a = new A();
                  return a?.g()[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface S {
                  area(): double
                }
                class Sq implements S {
                  constructor(private s: double) {}
                  area(): double {
                    return this.s*this.s
                  }
                }
                export function f(): double {
                  const l: Array<S >= [new Sq(1), new Sq(3)];
                  let t: double = 0;
                  l.forEach(s => {
                    t += s.area()
                  });
                  return t
                }""")).isEqualTo(10.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m: Record<String, int >= {};
                  put(k: String, v: int): void {
                    this.m[k] = v
                  }
                  get(k: String): int {
                    return this.m[k] ?? -1
                  }
                }
                export function f(): int {
                  const a = new A();
                  a.put("x", 6);
                  return a.get("x")+a.get("y")
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDelete(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const o = {a: 1};
                  delete o.a;
                  return "a" in o
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o = {a: {b: 1}};
                  delete o.a["b"];
                  return o
                }""")).hasToString("{a={}}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Array<string> = [];
                  const o = {a: 1, b: 2, c: 3};
                  for (const k in o) {
                    if (k === "a") {
                      delete o.a
                    }
                    r.push(k)
                  }
                  return r.join()+Object_keys(o)
                }
                function Object_keys(o: any): string {
                  let s = "";
                  for (const k in o) {
                    s += k
                  }
                  return s
                }""")).isEqualTo("a,b,cbc");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: Record<string, number> = {
                    a: 1, b: 2
                  };
                  let s = "";
                  for (const k in o) {
                    s += k;
                    o[k+"x"] = 1;
                    delete o.b
                  }
                  return [s, JSON.stringify(o)]
                }""")).hasToString("[a, {\"a\":1,\"ax\":1}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: Record<number, string> = {
                    1: "a", 2: "b", 3: "c"
                  };
                  let s = "";
                  for (const k in o) {
                    s += k;
                    delete o[2]
                  }
                  return s
                }""")).isEqualTo("13");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: any = {a: 1, b: 2, c: 3};
                  const r: Array<string> = [];
                  for (const k in o) {
                    if (k === "a") {
                      delete o.b;
                      o.b = 9
                    }
                    if (k === "b") {
                      delete o.c
                    }
                    r.push(k)
                  }
                  return r
                }""")).hasToString("[a, b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: Record<string, any> = {
                    x: null, y: undefined, z: 0
                  };
                  let s = "";
                  for (const k in o) {
                    s += k
                  }
                  return s
                }""")).isEqualTo("xyz");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeletedKeysInForIn(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  [k: string]: any;
                }
                function f() {
                  let p = new P();
                  p.a = 1;
                  p.b = 2;
                  let s = "";
                  for (let k in p) {
                    s += k;
                    delete p.b;
                  }
                  return s;
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  a = 1;
                  [k: string]: any;
                }
                function f() {
                  let c = new C();
                  c.b = 2;
                  c.d = 3;
                  let s = "";
                  for (let k in c) {
                    s += k;
                    if (k === "a") delete c.b;
                    c.e = 1;
                  }
                  return s + JSON.stringify(c) + ("b" in c) + ("toString2" in c);
                }""")).isEqualTo("ad{\"a\":1,\"d\":3,\"e\":1}falsefalse");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDestructureNumericRecordKey(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const r: Record<Object, String> = { 5: "a" };
                  const { 5: text } = r;
                  return text.toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDestructuredCollections(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  x: int = 1;
                  y: int = 2
                }
                export function f(): int {
                  const {x, y} = new P();
                  return (x as int)+(y as int)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { LinkedHashSet } from "java.util";
                export function f(): Object {
                  const m = new LinkedHashSet();
                  m.add(1);
                  const [a] = m;
                  return a
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const [a] = "abc";
                  return a
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r = [];
                  for (const [i, x] of [1, 2].entries()) {
                    r.push(i);
                    r.push(x)
                  }
                  return r
                }""")).hasToString("[0, 1, 1, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const {b, ...r} = {a: 1, b: 2};
                  return r
                }""")).hasToString("{a=1}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDynamicPatternDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const options: any = JSON.parse('{"page":2.5,"size":"10"}');
                  const { page = 1, size = 20, sort = "id" } = options;
                  return [page, size, sort];
                }""")).hasToString("[2.5, 10, id]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const file: any = { bytes: 3000000000 };
                  const { bytes = 0 } = file;
                  return bytes;
                }""")).isEqualTo(3000000000L);
        Assertions.assertThat(run(jdkVersion, "$", """
                function describe({ width = 1, label = "none" }: any): String {
                  return label + ":" + width;
                }
                function f() {
                  return [describe({}), describe({ width: 2.5 }), describe({ width: "100%" })];
                }""")).hasToString("[none:1, none:2.5, none:100%]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const cells: Array<Object> = ["a", 2.5];
                  const [first = 0, second = 0, third = 0] = cells;
                  return [first, second, third];
                }""")).hasToString("[a, 2.5, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const style: Record<String, Object> = { margin: "auto" };
                  const { margin = 0, padding = 4 } = style;
                  return [margin, padding];
                }""")).hasToString("[auto, 4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const flags: any = { debug: true };
                  const { debug = 0, ...rest } = flags;
                  return [debug, rest];
                }""")).hasToString("[true, {}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDynamicStringSubscripts(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "AB";
                  return a["01"];
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "abc";
                  let k = "+1";
                  return a[k];
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "abc";
                  let k = "length";
                  return a[k];
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "abc";
                  let k: any = "1";
                  return a[k];
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "abc";
                  let k: any = 1.5;
                  return a[k];
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "abc";
                  let k: any = "length";
                  return a[k];
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumRecordKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Color {
                  Red = "red",
                  Blue = "blue",
                }
                function f() {
                  const prices: Record<Color, number> = { [Color.Red]: 5, [Color.Blue]: 7 };
                  let sum = 0;
                  for (const c in prices) sum += prices[c as Color];
                  return sum;
                }""")).isEqualTo(12.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Day {
                  Mon,
                  Tue,
                }
                function f() {
                  const hours: Record<Day, number> = { [Day.Mon]: 5, [Day.Tue]: 7 };
                  const copy = { ...hours };
                  return copy[Day.Mon] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Color {
                  Red = "red",
                  Blue = "blue",
                }
                function f() {
                  const prices: Record<Color, number> = { [Color.Red]: 5, [Color.Blue]: 7 };
                  const { [Color.Red]: r, ...rest } = prices;
                  return ["red" in prices, prices["red" as Color], JSON.stringify(rest)];
                }""")).hasToString("[true, 5.0, {\"blue\":7}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFlattenDuringIteration(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let t = [0];
                  return JSON.stringify([1, 2].flatMap((x) => {
                    t[0] = x;
                    return t;
                  }));
                }""")).isEqualTo("[1,2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: int[] = [1, 2];
                  return JSON.stringify([a, a].flat());
                }""")).isEqualTo("[1,2,1,2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: int[] = [1, 2];
                  return JSON.stringify([1, 2].flatMap((x) => a));
                }""")).isEqualTo("[1,2,1,2]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testForIn(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const o = JSON.parse("{\\"a\\":1}");
                  let r = "";
                  for (const k in o) {
                    r += k
                  }
                  return r
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: int[] = [5, 6, 7];
                  let s = "";
                  for (const k in a) {
                    s += k
                  }
                  return s
                }""")).isEqualTo("012");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int = 1;
                  y: int = 2
                }
                export function f(): string {
                  let s = "";
                  for (const k in new A()) {
                    s += k
                  }
                  return s
                }""")).isEqualTo("xy");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  let s = "";
                  const o: Record<string, int> = null;
                  for (const k in o) {
                    s += k
                  }
                  return s
                }""")).isEqualTo("");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testImportsOfJavaCollections(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import {String} from 'java.lang';
                export function f(): Object {
                  const a = "a.b";
                  return a.split(".")
                }""")).hasToString("[a, b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {String} from 'java.lang';
                export function f(): string {
                  const a = "ab";
                  return a.substring(2, 1)
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from 'java.util';
                export function f(): Object {
                  const a = [3, 1, 2];
                  return a.sort((x: int, y: int) => x-y)
                }""")).hasToString("[1, 2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from 'java.util';
                export function f(): Object {
                  const r: Object[] = [0, 0];
                  const a = [7, 8];
                  a.forEach((x, i) => {
                    r[i] = i
                  });
                  return [r[0], r[1]]
                }""")).hasToString("[0, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from 'java.util';
                export function f(): string {
                  const a = [3, 1];
                  return a.toString()
                }""")).isEqualTo("3,1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIndexConversions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                export function f(): int {
                  const a: int[] = [7, 8];
                  const i: long = 4294967297;
                  return a[i]
                }"""))
                .isInstanceOf(ArithmeticException.class);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  return a["length"]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = [1, 2];
                  const k: String = "length";
                  return (a[k] as int)-1
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInvalidListLengths(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let n: number = 1.5;
                  a.length = n;
                  return a.length;
                }"""))
                .isInstanceOf(JsRangeError.class).hasMessage("Invalid array length 1.5");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let n: number = NaN;
                  a.length = n;
                  return a.length;
                }"""))
                .isInstanceOf(JsRangeError.class).hasMessage("Invalid array length NaN");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a: any = [1, 2];
                  a.length = 1.5;
                  return a.length;
                }"""))
                .isInstanceOf(JsRangeError.class).hasMessage("Invalid array length 1.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let l = [1, 2, 3];
                  let r = "";
                  for (const v of [1.5, -1, NaN, 4294967296]) {
                    try {
                      l.length = v;
                      r += "x";
                    } catch (e) {
                      r += (e as Error).name[0];
                    }
                  }
                  l.length = 2.0;
                  let a: any = l;
                  a.length = 1;
                  try {
                    a.length = "z";
                  } catch (e) {
                    r += "Z";
                  }
                  return r + l.join();
                }""")).isEqualTo("RRRRZ1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInvalidListProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let x: any = a;
                  x["01"] = 9;
                  return JSON.stringify(a) + x["01"];
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = [3, 4];
                  let k: any = 0.5;
                  a[k] = 7;
                  return JSON.stringify(a);
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  return delete a["length"];
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let l: any = a;
                  try {
                    delete l.length;
                    return 1;
                  } catch (e) {
                    return 0;
                  }
                }""")).isEqualTo(0);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = 1;
                  return [a].with(-2, 3)[0];
                }""")).isInstanceOf(JsRangeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2, 3];
                  let k: number = Infinity;
                  return JSON.stringify(a.with(k, 7));
                }""")).isInstanceOf(JsRangeError.class);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testKeysInPatterns(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const k: String = "q";
                  const {[k]: a} = {q: "x"};
                  return a
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const {0x10: a} = {16: "x"};
                  return a
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const k: String = "a";
                  const {[k]: x, ...r} = {a: 1, b: 2};
                  return r
                }""")).hasToString("{b=2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const k = "b";
                  const o = {a: "x", ["b"]: "c"};
                  const {[k]: v} = o;
                  return v
                }""")).isEqualTo("c");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLargeIndexesAsKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = { z: 1, "3000000000": 2, "1": 3 };
                  return JSON.stringify(a);
                }""")).isEqualTo("{\"1\":3,\"3000000000\":2,\"z\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = { b: 1, "4294967294": "m", "4294967295": "n", "007": "z", "10": 1, "9": 2, a: 3 };
                  let s = "";
                  for (let k in a) s += k + " ";
                  return s;
                }""")).isEqualTo("9 10 4294967294 b 4294967295 007 a ");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLargePositions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2, 3];
                  let k: long = 4294967296;
                  return JSON.stringify(a.splice(k, 1, 8)) + JSON.stringify(a);
                }""")).isEqualTo("[][1,2,3,8]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2, 3];
                  let k: long = 4294967296;
                  return JSON.stringify(a.splice(0, k));
                }""")).isEqualTo("[1,2,3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2, 3];
                  let k: long = 4294967296;
                  return a.indexOf(1, k);
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2, 3];
                  let k: long = 4294967296;
                  return a.lastIndexOf(3, k);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "abc";
                  let k: long = 4294967296;
                  return a.charAt(k);
                }""")).isEqualTo("");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "abc";
                  let k: long = 4294967296;
                  return a.endsWith("c", k);
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let k: long = 4294967296;
                  return a[k];
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = "AB";
                  return a[4294967296];
                }""")).isNull();
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testListsAsJavaArrays(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: string[] = "a,b".split(",");
                  return a
                }""")).isEqualTo(new String[]{"a", "b"});
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a: string[] = "a,b".split(",");
                  return a.length
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l = [1, 2];
                  const a: int[] = l;
                  return a
                }""")).isEqualTo(new int[]{1, 2});
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l = [1, 2];
                  const a: int[] = l.map(x => x+1);
                  return a
                }""")).isEqualTo(new int[]{2, 3});
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: string[]): int {
                  return a.length
                }
                export function f(): int {
                  const l: Array<string> = ["a"];
                  return g(l)
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMapRemoveWithValue(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { HashMap } from "java.util";
                function f() {
                  let m = new HashMap<string, number>();
                  m.put("x", 5);
                  return m.remove("x", 5);
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMemberTypesOfCopies(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Config {
                  a: number;
                  tags?: Array<string>;
                }
                function f() {
                  const c = JSON.parse('{"a":5}') as Config;
                  const copy = { ...c };
                  return [c.a / 2, copy.a / 2];
                }""")).hasToString("[2.5, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Point {
                  x: number = 5;
                  name = "p";
                }
                function f() {
                  const c = { ...new Point() };
                  return c.name.toUpperCase();
                }""")).isEqualTo("P");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Item {
                  n: number;
                  tags: Array<string>;
                }
                function f() {
                  const i: Item = { n: 5, tags: ["q"] };
                  const { n, ...rest } = i;
                  return rest.tags.map((t) => t.toUpperCase());
                }""")).hasToString("[Q]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMembersOfListsWithIn(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  return ["length" in a, "map" in a, "push" in a].join();
                }""")).isEqualTo("true,true,true");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let k = "01";
                  return (k in a) + ":" + a[k];
                }""")).isEqualTo("false:null");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2];
                  let o: any = { "01": "o" };
                  let k = "01";
                  return [
                    "0" in a,
                    "2" in a,
                    "01" in a,
                    "-1" in a,
                    "length" in a,
                    "map" in a,
                    "foo" in a,
                    (a as any)["1"],
                    (a as any)["01"],
                    o[k],
                    (a as any)["1.0"],
                  ].join();
                }""")).isEqualTo("true,false,false,false,true,true,false,2,,o,");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMutationDuringMapAndSort(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2, 3];
                  return JSON.stringify(a.map((x) => {
                    if (x === 1) a.pop();
                    return x;
                  }));
                }""")).isEqualTo("[1,2,null]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [1, 2, 3];
                  let b = a.map((x) => {
                    if (x === 1) a.length = 0;
                    return x;
                  });
                  return b.length;
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [2, 1];
                  let b = a.sort((x, y) => {
                    a[0] = 3;
                    return x - y;
                  });
                  return JSON.stringify(b);
                }""")).isEqualTo("[1,2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [3, 2, 1];
                  let b = a.sort((x, y) => {
                    a.length = 1;
                    return x - y;
                  });
                  return JSON.stringify(b);
                }""")).isEqualTo("[1,2,3]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const names = {0: "a", 1: "b"};
                  let r = "";
                  for (let i: int = 0;i<2;i++) {
                    r = names[i]
                  }
                  return r
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = {1: "x"};
                  return m[1]
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                const names = {200: "x"};
                export function f(): string {
                  const code: int = 200;
                  return names[code]
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const c = {};
                  for (const x of [1, 1, 2]) {
                    c[x] = (c[x] ?? 0)+1
                  }
                  let s = "";
                  for (const k in c) {
                    s += k+":"+c[k]+","
                  }
                  return s
                }""")).isEqualTo("1:2,2:1,");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const m = {"1": "x"};
                  m[1] = "y";
                  let n: int = 0;
                  for (const k in m) {
                    n++
                  }
                  return n
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const names: Record<number, string> = {
                    200: "x"
                  };
                  for (const k in names) {
                    return names[k]
                  }
                  return "none"
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = {1: "x"};
                  delete m[1];
                  return m
                }""")).hasToString("{}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = JSON.parse("{\\"1\\":\\"x\\"}");
                  return m[1]
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const c: Record<int, int> = {};
                  for (const x of [5, 5]) {
                    c[x] = (c[x] ?? 0)+1
                  }
                  let n: int = 0;
                  for (const k in c) {
                    n += c[k] ?? 0
                  }
                  return n-1
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericKeysAfterSpread(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Record<number, string> = {
                    1: "a"
                  };
                  const o = {x: "y", ...r};
                  return o[1]
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Record<number, string> = {
                    1: "a"
                  };
                  const o: Record<string, string> = {
                    x: "y", ...r
                  };
                  return o["1"]
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const r: Record<number, string> = {
                    1: "a"
                  };
                  const o = {x: "y", ...r};
                  return "1" in o
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Record<number, string> = {
                    1: "a", 2: "b"
                  };
                  const o = {x: "y", ...r};
                  const p: Record<string, string> = {
                    ...r, z: "q"
                  };
                  const q: Record<number, string> = {
                    ...r, 3: "c"
                  };
                  return [o[1], JSON.stringify(o), p["2"], JSON.stringify(p), q[3], "1" in p, 2 in q]
                }""")).hasToString("[a, {\"1\":\"a\",\"2\":\"b\",\"x\":\"y\"}, b, {\"1\":\"a\",\"2\":\"b\",\"z\":\"q\"}, c, true, true]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericKeysOfOrdinaryObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const names = JSON.parse('{"1":"one","2":"two"}') as Record<number, string>;
                  return [names[1], 2 in names];
                }""")).hasToString("[one, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const NAMES = { 1: "one", 2: "two" };
                function label(m: Record<number, string>, k: number) {
                  return m[k] ?? "?";
                }
                function f() {
                  return [label(NAMES, 1), label(NAMES, 3)];
                }""")).hasToString("[one, ?]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const scores = JSON.parse('{}') as Record<number, number>;
                  scores[1] = 5;
                  const hasKey = 1 in scores;
                  const half = scores[1] / 2;
                  delete scores[1];
                  return [hasKey, half, 1 in scores];
                }""")).hasToString("[true, 2.5, false]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericRecordKeyConversions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<number, number> = {};
                  let a: any = r;
                  a[1] = 7;
                  r[1] = 9;
                  return r.size() + ":" + r[1] + ":" + a[1];
                }""")).isEqualTo("1:9:9");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<number, number> = {};
                  let x: any = r;
                  x[1] = 7;
                  r[1] = 9;
                  return JSON.stringify(r) + " " + x[1] + " " + x["1"];
                }""")).isEqualTo("{\"1\":9} 9 9");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<byte, int> = { 1: 5 };
                  return r["257"];
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<byte, int> = { 1: 5 };
                  delete r["257"];
                  return r[1];
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<byte, int> = { 1: 5 };
                  let x: any = r;
                  return "257" in x;
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<long, int> = {};
                  let k: long = 9007199254740992;
                  k++;
                  r[k] = 1;
                  r[k - 1] = 2;
                  let a: Record<long, int> = { ...r };
                  return JSON.stringify(a);
                }""")).isEqualTo("{\"9007199254740993\":1,\"9007199254740992\":2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<long, int> = {};
                  let k: long = 9007199254740992;
                  k++;
                  r[k] = 1;
                  return r["9007199254740993"];
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<number, int> = {};
                  let z: number = -0.0;
                  r.put(z, 5);
                  return r.size() + ":" + r.get(z) + ":" + r[0];
                }""")).isEqualTo("1:5:5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let r: Record<number, int> = {};
                  r.put(-0.0, 5);
                  r.put(0, 6);
                  return JSON.stringify(r) + " " + r.size();
                }""")).isEqualTo("{\"0\":6} 1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericSpreadWidening(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const counts: Array<int> = [1, 2];
                  const all = [...counts, 2.5];
                  return all[1] / 4;
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const prices: Array<float> = [1.5];
                  const all = [...prices, 2.5];
                  return all[0] + all[1];
                }""")).isEqualTo(4.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const ids: Array<long> = [1, 2];
                  const all = [0.5, ...ids];
                  return all[2] / 4;
                }""")).isEqualTo(0.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testObjectPatternsOfLists(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2, 3];
                  const {0: x} = a;
                  return x
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testObjectRestWithGetters(JdkVersion jdkVersion) throws Exception {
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
                  let { x, ...r } = a;
                  return n * 100 + x * 10 + r.y;
                }""")).isEqualTo(212.0D);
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
                  let { x, ...r } = a;
                  return JSON.stringify(r);
                }""")).isEqualTo("{\"y\":2}");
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
                  let { x, ...r } = a;
                  let { y: yy, ...s } = a;
                  return l.join("") + JSON.stringify([x, r, yy, s]);
                }""")).isEqualTo("xyyx[1,{\"y\":2},2,{\"x\":1}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = { a: 1, b: 2, c: 3 };
                  const k = "b";
                  let { a: q, [k]: z, ...r } = a;
                  return JSON.stringify([q, z, r]);
                }""")).isEqualTo("[1,2,{\"c\":3}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testObjectSpread(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const n: Object = null;
                  return {...n, a: 1}
                }""")).hasToString("{a=1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return {...[1, 2]}
                }""")).hasToString("{0=1, 1=2}");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  return {...5}
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x: Record<String, int >= {a: 1};
                  return {...x, b: 2}
                }""")).hasToString("{a=1, b=2}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOperatorIn(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const r: Record<int, String >= {1: "a"};
                  return 1 in r
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { HashMap } from "java.util";
                export function f(): boolean {
                  const m = new HashMap();
                  m.put(1, "a");
                  return 1 in m
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalMemberDeletion(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let o: any = null;
                  let i = 0;
                  let v = delete o?.[i++];
                  return [v, i].join();
                }""")).isEqualTo("true,0");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let o: any = { x: { a: 1 } };
                  let i = 0;
                  let v = delete o.x?.a;
                  return [v, JSON.stringify(o)].join();
                }""")).isEqualTo("true,{\"x\":{}}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOrderOfKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const o = {b: 1, 2: 1, 1: 1};
                  const r = [];
                  for (const k in o) {
                    r.push(k)
                  }
                  return r.join(",")
                }""")).isEqualTo("1,2,b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  let s = "";
                  for (const k in {
                    2: 1, 0: 1
                  }) {
                    s += k
                  }
                  return s
                }""")).isEqualTo("02");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: {[k: string]: number} = {};
                  o["b"] = 1;
                  o["2"] = 2;
                  o["1"] = 3;
                  o["a"] = 4;
                  let s = "";
                  for (const k in o) {
                    s += k+o[k]+","
                  }
                  return s+JSON.stringify(o)
                }""")).isEqualTo("13,22,b1,a4,{\"1\":3,\"2\":2,\"b\":1,\"a\":4}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPredicates(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = ["", "a"];
                  return a.filter(x => x)
                }""")).hasToString("[a]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [0, 1, 2];
                  return a.filter(x => x)
                }""")).hasToString("[1, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const a = ["", "a"];
                  return a.some(x => x)
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReduce(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l = [1, 2].concat([2.5]);
                  return l.reduce((n, s) => n>s?n: s, 0)
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return ["a", "bb"].reduce((n: int, s: String): int => n+s.length, 0)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Object[] = [];
                  const l = Array.from([1.5, 2.5]);
                  return l.reduce((n, s) => n+s, 0)
                }""")).isEqualTo(4.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return ["a", "b"].reduce((n, s) => ""+n+s, 0)
                }""")).isEqualTo("0ab");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  return a.reduce((x, y) => x+y, "0")
                }""")).isEqualTo("012");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2, 3];
                  return a.reduce((p, c) => p+c)
                }""")).isEqualTo(6);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSearchesInDoubleArrays(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const z: double = 0;
                  const a: double[] = [0];
                  return a.indexOf(-z)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const z: double = 0;
                  const a: double[] = [z/z];
                  return a.indexOf(z/z)
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const z: double = 0;
                  const a: double[] = [0];
                  return a.includes(-z)
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSortWithComparison(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a: int[] = [1, 10, 2];
                  return a.sort((x, y) => y-x).join(",")
                }""")).isEqualTo("10,2,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: int[] = [3, 1, 2];
                  const b = a.toSorted((x, y) => x-y);
                  const r = [];
                  for (const x of b)r.push(x);
                  return r
                }""")).hasToString("[1, 2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: int[] = [3, 1, 2];
                  a.sort((x, y) => y-x);
                  const r = [];
                  for (const x of a)r.push(x);
                  return r
                }""")).hasToString("[3, 2, 1]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSortWithMissingElements(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l: Array<number> = [];
                  l[2] = 1;
                  l[1] = 5;
                  l.sort((a, b) => a-b);
                  return l
                }""")).hasToString("[1.0, 5.0, null]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const l: Array<string|undefined> = ["b", undefined, "a"];
                  l.sort((x, y) => x!<y!?-1: 1);
                  return l.join()
                }""")).isEqualTo("a,b,");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l: Array<number> = [1];
                  l[2] = 3;
                  return l.toSorted((a, b) => b-a)
                }""")).hasToString("[3.0, 1.0, null]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l: Array<number|undefined> = [3, undefined, 1, , 2] as any;
                  l.sort((a, b) => b!-a!);
                  return [l.length, l[0], l[2], l[4] === undefined]
                }""")).hasToString("[5, 3.0, 1.0, true]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpreadOfCodePoints(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return Array.from("😀").length
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return [..."😀"].length
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [...[1, 2], 3]
                }""")).hasToString("[1, 2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [..."ab"]
                }""")).hasToString("[a, b]");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  return [...5]
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testZerosAsKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: Record<number, string> = {};
                  let z: number = -0;
                  a[z] = "n";
                  a[0] = "p";
                  return a[z] + ":" + a[0] + ":" + JSON.stringify(a);
                }""")).isEqualTo("p:p:{\"0\":\"p\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: Record<number, string> = {};
                  a[0] = "a";
                  let z: number = -0;
                  return a[z] ?? "none";
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: Record<number, string> = {};
                  let z: number = -0;
                  a[z] = "n";
                  delete a[0];
                  a[0] = "p";
                  let s = z in a;
                  let b: Record<number, string> = { [z]: "q", ...{ 5: "f" } };
                  let c: any = { ...b };
                  return [s, a[z], b[0], c[0], JSON.stringify([a, b, c])].join();
                }""")).isEqualTo("true,p,q,q,[{\"0\":\"p\"},{\"0\":\"q\",\"5\":\"f\"},{\"0\":\"q\",\"5\":\"f\"}]");
    }
}
