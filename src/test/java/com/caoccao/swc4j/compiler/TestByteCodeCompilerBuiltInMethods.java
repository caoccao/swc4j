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

import java.util.List;

/**
 * Tests for the methods of lists, arrays and strings in compiled programs.
 */
public class TestByteCodeCompilerBuiltInMethods extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdditionalArgumentsOfIsArray(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let n = 0;
                  Array.isArray([], ++n);
                  return n;
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCallbackOfReplace(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return "hello world".replace("world", w => w.toUpperCase())
                }""")).isEqualTo("hello WORLD");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return "a-b".replaceAll("a", m => m.toUpperCase())
                }""")).isEqualTo("A-b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return "hello world foo".replace("world", m => m.toUpperCase()+m.length)+"a.b.a".replaceAll("a", (m, i) => m+i)
                }""")).isEqualTo("hello WORLD5 fooa0.b.a4");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCallbacks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2, 3].filter((x: int): boolean => x>1);
                  return a.length
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return [3, 4].findIndex((x: int): boolean => x == 4)
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [3, 4].find((x: int): boolean => x == 4)
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return [3, 4].every((x: int): boolean => x>2) && [3, 4].some((x: int): boolean => x>3)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 2].flatMap((x: int) => [x, x]).join(",")
                }""")).isEqualTo("1,1,2,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, null, 2].filter((x) => x != null).join("-")
                }""")).isEqualTo("1-2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let t: int = 0;
                  [1, 2, 3, 4].forEach((x: int) => {
                    t += x*2
                  });
                  return t
                }""")).isEqualTo(20);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 2, 3].map((x: int): int => x*2).join(",")
                }""")).isEqualTo("2,4,6");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 2, 3].map(x => x*2).join(",")
                }""")).isEqualTo("2,4,6");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return [1, 2, 3, 4].reduce((a: int, b: int): int => a+b, 0)
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 3, 2].sort((a: int, b: int): int => b-a).join(",")
                }""")).isEqualTo("3,2,1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCodePointAtOutsideOfText(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".codePointAt(9) === undefined
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const s = "a😀b";
                  const r: Array<number> = [];
                  let i = 0;
                  let c: number|undefined;
                  while ((c = s.codePointAt(i)) !== undefined) {
                    r.push(c);
                    i += c>65535?2: 1
                  }
                  return r
                }""")).hasToString("[97.0, 128512.0, 98.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConcatAndSplice(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let n: int = 12;
                  return "ab".concat(n)
                }""")).isEqualTo("ab12");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 2].concat("x", [3]).join(",")
                }""")).isEqualTo("1,2,x,3");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1, 2, 3, 4];
                  return a.splice(1, 2).join(",")
                }""")).isEqualTo("2,3");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1, 2, 3, 4];
                  a.splice(1, 2, 9, 8);
                  return a.join(",")
                }""")).isEqualTo("1,9,8,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1, 2, 3, 4];
                  a.splice(1);
                  return a.join(",")
                }""")).isEqualTo("1");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1, 2, 3, 4];
                  return a.toSpliced(1, 2, 9).join(",")
                }""")).isEqualTo("1,9,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 2, 3, 4].slice(1, -1).join(",")
                }""")).isEqualTo("2,3");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 2, 3, 4].slice().join(",")
                }""")).isEqualTo("1,2,3,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [1, 2, 3, 4].slice(-2).join(",")
                }""")).isEqualTo("3,4");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDestructuring(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let s: int = 0;
                  for (const [a, b] of [[1, 2], [1, 2]]) {
                    s += (a as int)+(b as int)
                  }
                  return s
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "";
                  const m = {a: 1, b: 2};
                  for (const k in m) {
                    s += k+m[k]
                  }
                  return s
                }""")).isEqualTo("a1b2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "";
                  for (const k in [5, 6, 7]) {
                    s += k
                  }
                  return s
                }""")).isEqualTo("012");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let {a, ...r} = {a: 1, b: 2, c: 3};
                  return (a as int)+3
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let [a, ...r] = [1, 2, 3];
                  return r.join(",")
                }""")).isEqualTo("2,3");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let [a = 5] = [];
                  return a
                }""")).isEqualTo(5);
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
    public void testElementTypesOfArrayFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = Array.of<number>(5);
                  return x[0] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = Array.from<number>([5]);
                  return x[0] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = Array.of<{ x: number }>({ x: 5 });
                  return a[0].x / 2;
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                function f() {
                  let a = Array.of<string>(1);
                  return JSON.stringify(a);
                }""", "Type int cannot be converted to String");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = Array.of<number>(5, 6);
                  let b = Array.from<number>([5, 7]);
                  let c: Array<number> = Array.of(3);
                  let d: any = c;
                  let e = Array.from("ab");
                  let n = 0;
                  Array.isArray([], ++n, ++n);
                  let g = Array.from<string>("xy");
                  return [a[0] / 2, b[1] / 2, d[0] / 2, e.join("-"), n, g[1].toUpperCase()].join();
                }""")).isEqualTo("2.5,3.5,1.5,a-b,2,Y");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testElementTypesOfSpreadLists(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: Array<number> = [...[5]];
                  let y: any = x;
                  return y[0] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = { x: 5 };
                  let x: Record<string, number> = { ...a };
                  let y: any = x;
                  return y.x / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = [5];
                  let x: Array<number> = [...a];
                  let y: any = x;
                  return (y[0] as Object).getClass().getName();
                }""")).isEqualTo("java.lang.Double");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = { x: 5 };
                  let x: Record<string, number> = { ...a };
                  let y: any = x;
                  return (y.x as Object).getClass().getName();
                }""")).isEqualTo("java.lang.Double");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: Array<number> = [...["wrong"]];
                  return JSON.stringify(x);
                }""", "Type String cannot be converted to Double");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: Record<string, number> = { ...{ a: "wrong" } };
                  return JSON.stringify(x);
                }""", "Property 'a' has type String, but Record requires double");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: Array<number> = [...[5], ...[1, 2].map((v) => v), 7];
                  let y: any = x;
                  let z: number[] = [1];
                  let w: Array<number> = [...z, 3];
                  let q: any = w;
                  let n: Array<Array<number>> = [...[[5]]];
                  let m: any = n;
                  return [y[0] / 2, y[1] / 2, y[3] / 2, q[0] / 2, q[1] / 2, m[0][0] / 2].join();
                }""")).isEqualTo("2.5,0.5,3.5,0.5,1.5,2.5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFill(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a: int[] = [0, 0, 0];
                  a.fill(7, 1);
                  return a.join(",")
                }""")).isEqualTo("0,7,7");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a: int[] = [0, 0, 0];
                  a.fill(7, 1, -1);
                  return a.join(",")
                }""")).isEqualTo("0,7,0");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInconsistentSortComparator(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const l: Array<{ key: number }> = [];
                  for (let i = 0; i < 64; i++) l.push({ key: (i * 7) % 5 });
                  return l.toSorted((a, b) => a.key > b.key ? 1 : -1).map((x) => x.key).join("");
                }""")).isEqualTo("0000000000000111111111111122222222222223333333333334444444444444");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testJsonCollectionValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { ArrayList } from "java.util";
                class A extends ArrayList<int> {
                  toJSON() {
                    return 5;
                  }
                }
                function f() {
                  return JSON.stringify(new A());
                }""")).isEqualTo("5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface L {
                  length: int;
                }
                function f() {
                  let a: L = ["a"];
                  return JSON.stringify({ a: 5, b: 1 }, a);
                }""")).isEqualTo("{\"a\":5}");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 2,
                }
                function f() {
                  return JSON.stringify({ x: 1 }, null, E.A);
                }""")).isEqualTo("{\n  \"x\": 1\n}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface L {
                  length: int;
                }
                function f() {
                  let l: L = "  ";
                  return JSON.stringify({ x: 1 }, null, l);
                }""")).isEqualTo("{\n  \"x\": 1\n}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testJsonFunctionRootAndBigIntSelector(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: any = {};
                  x.toJSON = () => () => 3;
                  return JSON.stringify(x) === "null";
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a = () => 3;
                  return JSON.stringify(a) === "undefined";
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: any = { "5": 7 };
                  return JSON.stringify(a, [5n]);
                }""")).isEqualTo("{}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testJsonReplacerAfterDeletion(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: any = {};
                  let o: any = { a: 1, b: 2 };
                  let r = JSON.stringify(o, (k: string, v: any) => {
                    if (k === "a") delete o.b;
                    if (k === "b") return 9;
                    return v;
                  });
                  return r;
                }""")).isEqualTo("{\"a\":1,\"b\":9}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: any = (k: string, v: any) => v;
                  let s = "";
                  let p: any = { a: 1, b: 2 };
                  let r = JSON.stringify(p, (k: string, v: any) => {
                    s += k;
                    if (k === "a") delete p.b;
                    return v;
                  });
                  return s;
                }""")).isEqualTo("ab");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testListLength(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { ArrayList } from "java.util";
                namespace n {
                  export class Test {
                    x: int = 0;
                    g(): ArrayList {
                      this.x++;
                      return [1, 2, 3];
                    }
                    f(): int {
                      this.g().length = 1;
                      return this.x;
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [5];
                  a.length = 3;
                  return a.length
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [5];
                  a[1] = 2;
                  return a[1]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [5];
                  return a[1]
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2];
                  a[3] = 4;
                  return a.length
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [1, 2];
                  a[3] = 4;
                  return a[2]
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2, 3];
                  a.length -= 2;
                  return a.length
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNullArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const x: String = null;
                  return "a".concat(x)
                }""")).isEqualTo("anull");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPadding(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a".padStart(3, "")
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a".padEnd(3, "")
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a".padStart(3)
                }""")).isEqualTo("  a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPopAndShift(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [];
                  return a.pop()
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = [];
                  return a.shift()
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  return a.pop()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1, 2];
                  return a.shift()
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPushAndUnshift(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2];
                  return a.push(3)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1];
                  return a.unshift(2)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1];
                  return a.push()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1];
                  let i: int = 0;
                  a.push(i++, i++);
                  return i
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1];
                  let i: int = 0;
                  a.unshift(i++, i++);
                  return i
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let a = [1, 2];
                  return a.concat([3], [4]).join(",")
                }""")).isEqualTo("1,2,3,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1];
                  a.unshift(3);
                  return a.join(",")
                }""")).isEqualTo("3,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1];
                  a.push(2, 3, 4);
                  return a.join(",")
                }""")).isEqualTo("1,2,3,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const a = [1];
                  a.unshift(4, 5);
                  return a.toString()
                }""")).isEqualTo("4,5,1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRegexFlags(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return "ABC".match(/b/i)
                }""")).hasToString("[B]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return "ABC".search(/b/i)
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return "ABC".matchAll(/b/gi)
                }""")).hasToString("[[B]]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "ABC".test(/b/i)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return "a\\nb".match(/a.b/s)
                }""")).hasToString("[a\nb]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return "aba".match(/a/g)
                }""")).hasToString("[a, a]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const p=/b/i;return "ABC".match(p)
                }""")).hasToString("[B]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return "a1b2".match(/\\d/g)
                }""")).hasToString("[1, 2]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRegexSemantics(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /\\\\v/.matcher("\\\\v").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /^\\d$/u.matcher("\\u0663").find()
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /a$/.matcher("a\\n").find()
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /[[]/.matcher("[").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /^[a&&b]$/.matcher("&").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /[^]/.matcher("a").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /\\u{61}/u.matcher("a").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /(?<my_n>a)/.matcher("a").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /(a)?\\1b/.matcher("b").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return /\\s/.matcher("\\u00a0").find()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "xaay".match(/(a)\\1/)[0]
                }""")).isEqualTo("aa");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReplace(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a".replace("a", "$&!")
                }""")).isEqualTo("a!");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a".replaceAll("a", "$&!")
                }""")).isEqualTo("a!");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "axc".replace("x", "-$`-").replace("a-", "b-")
                }""")).isEqualTo("b-a-c");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "xax".replaceAll("a", "$$")
                }""")).isEqualTo("x$x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "aa".replaceAll("a", "[$&]")
                }""")).isEqualTo("[a][a]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "ab".replaceAll("", "-")
                }""")).isEqualTo("-a-b-");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a".replace("a", "$1")
                }""")).isEqualTo("$1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReplacementFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "ab".replace("a", (m: String): String => "x")
                }""")).isEqualTo("xb");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSearchInLists(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2, 3];
                  let i: int = 0;
                  a.includes(2, i++);
                  return i
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2, 3];
                  let i: int = 0;
                  a.indexOf(2, i++);
                  return i
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let a = [1, 2, 3];
                  return a.includes(1, 1)
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2, 3, 1];
                  return a.indexOf(1, 1)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a = [1, 2, 3, 1];
                  return a.lastIndexOf(1, 2)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let a: int[] = [1, 2, 3];
                  return a.includes(1, 1)
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [1, 2, 3, 1];
                  return a.indexOf(1, 1)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [1, 2, 3, 1];
                  return a.lastIndexOf(1, 2)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = [1, 2, 1];
                  return a.lastIndexOf(1)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = [1, 2, 1];
                  return a.indexOf(1, -0+3)
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = [1, 2, 1];
                  return a.indexOf(1, -1)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const a = [1, 2.5, "x"];
                  return a.includes("x")
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const a: String[] = ["a", "b"];
                  return a.includes("b", 1)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a: double[] = [1.5, 2.5];
                  return a.indexOf(1.5, 1)
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a: double[] = [1.5, 2.5];
                  return a.lastIndexOf(1.5, -1)
                }""")).isEqualTo(0);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSearchInStrings(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  "abc".includes("a", i++);
                  return i
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  "abc".endsWith("a", i++);
                  return i
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".includes("a", 1)
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".endsWith("a", 1)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".startsWith("a", -1)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return "abcabc".indexOf("a", 4)
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return "abcabc".indexOf("a", -5+3)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return "abcabc".lastIndexOf("a")
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return "abcabc".lastIndexOf("a", 2)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return "abc".lastIndexOf("a", -1)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".startsWith("b", 1)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".endsWith("bc")
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".endsWith("abcd", 3)
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  return "abc".includes("")
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSplit(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return "aaa".split("a", 0).length
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return "abc".split("", 0)
                }""")).isEqualTo(List.of());
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a,b,c".split(",", 2).join("|")
                }""")).isEqualTo("a|b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "a,b,c".split(",", -1).join("|")
                }""")).isEqualTo("a|b|c");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpread(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const f = (...a: int[]): int => a.length;
                  return f(4, 5)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return [...[1, 2], 3].length
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return [..."ab", "c"].join(",")
                }""")).isEqualTo("a,b,c");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTrim(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "\\u00a0a\\u00a0".trim()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "\\u2003a".trim()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "\\u00a0a".trimStart()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  return "\\u0001a".trim()
                }""")).isEqualTo("\u0001a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUndefinedArgumentsOfMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: string, end?: number): string {
                  return s.slice(1, end)
                }
                export function f(): string {
                  return g("abc")
                }""")).isEqualTo("bc");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return "abc".substring(1, undefined)
                }""")).isEqualTo("bc");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(l: Array<string>, sep?: string): string {
                  return l.join(sep)
                }
                export function f(): string {
                  return g(["a", "b"])
                }""")).isEqualTo("a,b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: string, p?: string): string {
                  return s.padStart(5, p)
                }
                export function f(): string {
                  return g("abc")
                }""")).isEqualTo("  abc");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(l: Array<int>, end?: int): Array<int> {
                  return l.slice(0, end)
                }
                export function f(): Object {
                  return g([1, 2, 3])
                }""")).hasToString("[1, 2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l: Array<int> = [1, 2, 3];
                  l.fill(9, 1, undefined);
                  return l
                }""")).hasToString("[1, 9, 9]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: string, from?: number): int {
                  return s.indexOf("b", from)
                }
                export function f(): int {
                  return g("abc")
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return ["abc".slice(1, undefined), "a-b".split(undefined as any).length, "abcabc".indexOf("c", undefined), "x".padEnd(3, undefined)+"|", [1, 2, 3].slice(undefined, 2).join(), [3, 1].join(undefined), "abc".substring(0, undefined)]
                }""")).hasToString("[bc, 1, 2, x  |, 1,2, 3,1, abc]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function cut(s: string, n?: number, e?: string): string {
                  return s.substring(0, n)+(e ?? "")+s.lastIndexOf("a", n)+s.startsWith("a", n)
                }
                function pg<T>(l: Array<T>, o?: number, n?: number): Array<T> {
                  return l.slice(o, n)
                }
                export function f(): Object {
                  return cut("banana")+cut("banana", 3, "~")+pg([1, 2, 3]).join()+pg([1, 2, 3], 1).join()+pg([1, 2, 3], 0, 2).join()
                }""")).isEqualTo("banana5falseban~3true1,2,32,31,2");
    }
}
