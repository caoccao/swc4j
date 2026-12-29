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
    public void testObjectSpread(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const n: Object = null;
                  return {...n, a: 1}
                }""")).hasToString("{a=1}");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  return {...[1, 2]}
                }""");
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
}
