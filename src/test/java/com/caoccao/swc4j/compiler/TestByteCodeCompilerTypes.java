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
 * Tests for declared, inferred and narrowed types in compiled programs.
 */
public class TestByteCodeCompilerTypes extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAssertions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function assertS(x: any): asserts x is string {
                  if (typeof x !== "string")throw new TypeError("not s")
                }
                export function f(): Object {
                  const v: any = "abc";
                  assertS(v);
                  let m = "";
                  try {
                    assertS(3)
                  } catch (e: any) {
                    m = e.message
                  }
                  return [v.length, m]
                }""")).hasToString("[3, not s]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function check(c: any, m: string): asserts c {
                  if (!c)throw new Error(m)
                }
                export function f(): Object {
                  const v: string|number = "ab";
                  let r = 0;
                  const g = (x: string|number) => {
                    check(typeof x === "string", "no");
                    return x.trim().length
                  };
                  try {
                    r = g(5)
                  } catch (e: any) {
                    r = e.message.length
                  }
                  return [g(" a "), r]
                }""")).hasToString("[1, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2
                }
                function isB(x: A): asserts x is B {
                  if (!(x instanceof B)) {
                    throw new TypeError("nb")
                  }
                }
                export function f(): Object {
                  const x: A = new B();
                  isB(x);
                  let y = x.b;
                  try {
                    isB(new A())
                  } catch (e: any) {
                    y += 10
                  }
                  return y
                }""")).isEqualTo(12);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBrandedTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type B = string & {
                  __brand: "id"
                };
                function mk(s: string): B {
                  return s as B
                }
                export function f(): Object {
                  const b = mk("ab");
                  return [b.length, b+"c", b.toUpperCase(), b == "ab"]
                }""")).hasToString("[2, abc, AB, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type B = number & {
                  __brand: "id"
                };
                function mk(s: number): B {
                  return s as B
                }
                export function f(): Object {
                  const b = mk(4);
                  return [b+1, b*2, b>3, `${b}`]
                }""")).hasToString("[5.0, 8.0, true, 4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Id = string & {
                  __b: 1
                };
                class U {
                  constructor(public id: Id, public n: string) {}
                }
                export function f(): Object {
                  const u = new U("7" as Id, "x");
                  return u.id.concat(u.n)
                }""")).isEqualTo("7x");
        Assertions.assertThat(run(jdkVersion, "$", """
                function nn<T>(x: T): T & {} {
                  return x!
                }
                export function f(): Object {
                  return [nn("a").length, nn(4)+1]
                }""")).hasToString("[1, 5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type N = number & {
                  __brand: "n"
                };
                function add(a: N, b: N): N {
                  return (a+b) as N
                }
                export function f(): Object {
                  let s = 0 as N;
                  for (const v of [1, 2.5] as N[]) {
                    s = add(s, v)
                  }
                  return s
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type E = number & {};
                export function f(): Object {
                  const e: E = 5;
                  return e+1
                }""")).isEqualTo(6.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeclaredTypesNamedArrayAndRecord(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Record {
                  v: int = 1
                }
                export function f(): int {
                  const a: Record = new Record();
                  return a.v
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Array {
                  v: int = 1
                }
                function g(a: Array): int {
                  return a.v
                }
                export function f(): int {
                  return g(new Array())
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Array {
                  v: int
                }
                export function f(): int {
                  const a: Array = {v: 1};
                  return a.v
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Record = int;
                export function f(): int {
                  const a: Record = 1;
                  return a
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testElementTypesOfExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<number> = [1, 2];
                  return a.concat([3]).map(x => x/2)
                }""")).hasToString("[0.5, 1.0, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<number> = [1, 2];
                  return [...a, 3].map(x => x/2)
                }""")).hasToString("[0.5, 1.0, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<string> = ["a"];
                  const b = a ?? [];
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<string> = ["a"];
                  const c = true;
                  const b = c?a: [];
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Record<string, Array<string>> = {
                    k: ["a"]
                  };
                  const b = a.k ?? [];
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<string> = ["a"];
                  const b = [...a];
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<string> = ["a"];
                  const b = a.map(x => x);
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<string> = ["a"];
                  const b = a.concat(["b"]);
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<Array<string>> = [["a"]];
                  return a.flat()[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<string> = ["a"];
                  for (const [i, v] of a.entries()) {
                    return v.toUpperCase()
                  }
                  return ""
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  let a: Array<string> = null;
                  const b = (a = ["a"]);
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Record<string, string> = {
                    k: "a"
                  };
                  const b = {...a};
                  return b.k.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function ln(l: Array<number>, i: int): number {
                  return l[i] ?? 0.25
                }
                export function f(): Object {
                  const a: Array<number> = [1, 2];
                  return ln(a, 0)+ln(a, 9)
                }""")).isEqualTo(1.25D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<number> = [1, 2];
                  const b = a.map(x => x*2);
                  b.push(3);
                  return b.map(x => x/4)
                }""")).hasToString("[0.5, 1.0, 0.75]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<number> = [1, 2, 3];
                  return a.reduce((x, y) => x+y, 0)/4
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [{n: 1.5}, {n: 2}];
                  let s = 0;
                  for (const x of a) {
                    s += x.n
                  }
                  return s
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [{n: "b"}, {n: "a"}];
                  return a.sort((x, y) => x.n<y.n?-1: 1).map(x => x.n).join()
                }""")).isEqualTo("a,b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let v = [1, 2];
                  v = [0.5];
                  v = v.concat([1]);
                  return v
                }""")).hasToString("[0.5, 1]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFractionsInInferredVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let x = 0;
                  for (const y of [0.5, 1.0]) {
                    x += y
                  }
                  return x
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let m = 0;
                  for (const y of [0.5, 2.5]) {
                    if (y>m) {
                      m = y
                    }
                  }
                  return m
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function avg(a: number[]): number {
                  let s = 0;
                  for (const x of a) {
                    s += x
                  }
                  return s/a.length
                }
                export function f(): Object {
                  return avg([1, 2])
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  t = 0;
                  add(x: number): void {
                    this.t += x
                  }
                }
                export function f(): Object {
                  const a = new A();
                  a.add(0.5);
                  return a.t
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let t = 0;
                  const g = (x: number) => {
                    t += x
                  };
                  g(0.5);
                  return t
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                let t = 0;
                function g(x: number): void {
                  t += x
                }
                export function f(): Object {
                  g(0.5);
                  return t
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let x = 1;
                  x = x+1.5;
                  return x
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  let t = 1;
                  t += 0.5;
                  return `${t}`
                }""")).isEqualTo("1.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let t = 0;
                  t = 0.5;
                  return t
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o = {a: 1, b: "x", c: [1, 2]};
                  o.a = 2.5;
                  o.b = "y";
                  o.c.push(0.5);
                  return o
                }""")).hasToString("{a=2.5, b=y, c=[1, 2, 0.5]}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let v = {a: 1};
                  v = {a: 0.5};
                  return v.a
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const count = (n: int) => {
                    let c = 0;
                    const inc = () => {
                      c += 0.5
                    };
                    for (let i = 0;i<n;i++) {
                      inc()
                    }
                    return c
                  };
                  return count(3)
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 0, b = 0, c = 0, d = 0;
                  for (let i = 0;i<3;i++) {
                    a = b;
                    b = c+1;
                    c = -d;
                    d = i>0?1.5: d*2
                  }
                  return [a, b, c, d]
                }""")).hasToString("[1.0, 1.0, -1.5, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  p = 0;
                  q = 0;
                  r = 0;
                  m() {
                    this.p = this.q;
                    this.q = this.r;
                    this.r = 0.5
                  }
                }
                export function f(): Object {
                  const a = new A();
                  a.m();
                  a.m();
                  a.m();
                  return [a.p, a.q, a.r]
                }""")).hasToString("[0.5, 0.5, 0.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 0;
                  let b = a;
                  let c = 0;
                  c = b;
                  let d = c;
                  let e = 0;
                  e = d;
                  a = 2.5;
                  b = a;
                  c = b;
                  d = c;
                  e = d;
                  return [a, b, c, d, e]
                }""")).hasToString("[2.5, 2.5, 2.5, 2.5, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let s = "";
                  let a = 0;
                  let b = 0;
                  const x: any = 1.25;
                  b = a;
                  s = s+b;
                  a = x;
                  b = a;
                  return [s, a, b]
                }""")).hasToString("[0, 1.25, 1.25]");
        Assertions.assertThat(run(jdkVersion, "$", """
                let g = 0;
                let h = 0;
                class B {
                  static z = 0;
                  y = 0
                }
                export function f(): Object {
                  h = g;
                  B.z = h;
                  const b = new B();
                  b.y = B.z;
                  g = 0.5;
                  h = g;
                  B.z = h*3;
                  b.y = B.z+1;
                  return [g, h, B.z, b.y]
                }""")).hasToString("[0.5, 0.5, 1.5, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v = 1
                }
                class C extends A {
                  v = 2;
                  w = 0;
                  k() {
                    this.w = this.v;
                    this.v = 2.5;
                    this.w = this.v
                  }
                }
                export function f(): Object {
                  const c = new C();
                  c.k();
                  return [c.v, c.w, new A().v]
                }""")).hasToString("[2.5, 2.5, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 0;
                  let b = 0;
                  const g = () => {
                    b = a;
                    a += 0.5
                  };
                  g();
                  g();
                  g();
                  return [a, b]
                }""")).hasToString("[1.5, 1.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFractionsInPatterns(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1, b = 2;
                  [a, b] = [b, a+0.5];
                  return [a, b]
                }""")).hasToString("[2.0, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1;
                  ({a} = {a: 1.5});
                  return a
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1;
                  ({a = 2.5} = {} as {
                    a?: number
                  });
                  return a
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1;
                  [a = 2.5] = [] as Array<number>;
                  return a
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1;
                  const l: Array<number> = [1.5, 2.5];
                  for (a of l) {}
                  return a
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1;
                  for ([a] of [[1.5], [2.5]]) {}
                  return a
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v = 1;
                  m() {
                    [this.v] = [2.5]
                  }
                }
                export function f(): Object {
                  const a = new A();
                  a.m();
                  return a.v
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                let g = 1;
                export function f(): Object {
                  [g] = [2.5];
                  return g
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static v = 1
                }
                export function f(): Object {
                  ({v: A.v} = {v: 2.5});
                  return A.v
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1;
                  const x: any = 2.5;
                  [a] = [x];
                  return a
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1;
                  const g = () => {
                    [a] = [0.5]
                  };
                  g();
                  return a
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o = {n: 1};
                  [o.n] = [2.5];
                  return o.n
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 0, s = "";
                  [a, s] = [1, "x"];
                  return [a+1, s+a]
                }""")).hasToString("[2, x1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a = 1, r: any = {};
                  ({a, ...r} = {a: 2, b: 3.5});
                  return [a, r]
                }""")).hasToString("[2, {b=3.5}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIntersectionTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A1 {
                  a(): int
                }
                interface B1 {
                  b(): int
                }
                class C implements A1, B1 {
                  a(): int {
                    return 1
                  }
                  b(): int {
                    return 2
                  }
                }
                function u(x: A1&B1): int {
                  return x.a()+x.b()
                }
                export function f(): int {
                  return u(new C())
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = {a: number}& {
                  b: string
                };
                type C = A & {
                  c?: number
                };
                export function f(): Object {
                  const c: C = {a: 1, b: "x"};
                  c.c = 5;
                  return [c.a+1, c.b.length, c.c, JSON.stringify(c)]
                }""")).hasToString("[2.0, 1, 5.0, {\"a\":1,\"b\":\"x\",\"c\":5}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testListsOfStrings(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return "hello world".split(" ").map(w => w.toUpperCase()).join(" ")
                }""")).isEqualTo("HELLO WORLD");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return "hello world".split(" ").map(w => w.charAt(0).toUpperCase()+w.slice(1)).join(" ")
                }""")).isEqualTo("Hello World");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const [a, b] = "a,b".split(",");
                  return b.toUpperCase()
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const names = ["a", "b"];
                  return names[1].toUpperCase()
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const names = ["a", "b"];
                  let s = "";
                  for (const n of names) {
                    s += n.toUpperCase()
                  }
                  return s
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const m="k=v".match(/(\\w)=(\\w)/);return m[1].toUpperCase()
                }""")).isEqualTo("K");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNullableUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class N {
                  next: N|null = null;
                  v: int = 0;
                  constructor(v: int) {
                    this.v = v
                  }
                }
                export function f(): int {
                  const a = new N(1);
                  a.next = new N(2);
                  let s: int = 0;
                  let n: N|null = a;
                  while (n !== null) {
                    s += n.v;
                    n = n.next
                  }
                  return s
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: string|null): string {
                  return s === null?"": s.toUpperCase()
                }
                export function f(): string {
                  return g("a")
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v(): int {
                    return 2
                  }
                }
                function g(a: A|null): int {
                  return a?a.v(): 0
                }
                export function f(): int {
                  return g(new A())
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 2
                }
                class N {
                  a: A|null = null
                }
                export function f(): int {
                  const n = new N();
                  n.a = new A();
                  return n.a.v
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let x: number|null = 1;
                  return x/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number|null): number {
                  return x/2
                }
                export function f(): Object {
                  return g(1)
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<string>|null = ["a"];
                  return a[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = {v: int;kids: Array<T>};
                function sum(t: T): int {
                  let s = t.v;
                  for (const k of t.kids) {
                    s += sum(k)
                  }
                  return s
                }
                export function f(): Object {
                  return sum({v: 1, kids: [{v: 2, kids: []}, {v: 3, kids: [{v: 4, kids: []}]}]})
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Tree<T> = {
                  v: T;
                  l?: Tree<T>;
                  r?: Tree<T>
                };
                function sum(t: Tree<number>|undefined): number {
                  return t?t.v+sum(t.l)+sum(t.r): 0
                }
                export function f(): Object {
                  return sum({v: 1, l: {v: 2}, r: {v: 0.5}})
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Node2 {
                  v: number;
                  next?: Node2
                }
                export function f(): Object {
                  const l: Node2 = {v: 1, next: {v: 2, next: {v: 3}}};
                  let s = 0;
                  let n: Node2|undefined = l;
                  while (n) {
                    s = s*10+n.v;
                    n = n.next
                  }
                  return s
                }""")).isEqualTo(123.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testObjectTypeLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = {x: number;y: number};
                export function f(): Object {
                  const p: P = {x: 1, y: 2};
                  return p.x/p.y
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = {x: number;y: number};
                function g(p: P): number {
                  return p.x/p.y
                }
                export function f(): Object {
                  return g({x: 1, y: 2})
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = {x: number};
                export function f(): Object {
                  const l: Array<P> = [{x: 1}];
                  return l[0].x/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g({x}: {x: number}): number {
                  return x/2
                }
                export function f(): Object {
                  return g({x: 1})
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Record<string, {n: number}> = {
                    a: {
                      n: 1
                    }
                  };
                  return a.a.n/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type H = {h: (x: int) => int};
                function g(o: H): int {
                  return o.h(2)
                }
                export function f(): int {
                  return g({h: x => x+1})
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const o: {s: string} = {s: "a"};
                  return o.s.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g({s}: {s: string}): string {
                  return s.toUpperCase()
                }
                export function f(): string {
                  return g({s: "a"})
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type G = {(x: int): int};
                export function f(): int {
                  const g: G = x => x+1;
                  return g(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = {name: string;tags?: Array<string>};
                function g(p: P): string {
                  return p.name.toUpperCase()+(p.tags ?? []).map(t => t.toUpperCase()).join("|")
                }
                export function f(): Object {
                  return g({name: "a"})+g({name: "b", tags: ["x", "y"]})
                }""")).isEqualTo("ABX|Y");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Op = (a: number, b: number) => number;
                const ops: Record<string, Op> = {
                  add: (a, b) => a+b, sub: (a, b) => a-b
                };
                export function f(): Object {
                  let s = "";
                  for (const k in ops) {
                    s += k+ops[k](5, 2)
                  }
                  return s
                }""")).isEqualTo("add7sub3");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTupleElementsAfterListMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const t: [string, int] = ["a", 1];
                  const r = t.slice(1);
                  return r[0]
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const t: [string, int] = ["a", 1];
                  return t.reverse()[0]
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const t: [string, int] = ["a", 1];
                  return t.filter((x, i) => i == 1)[0]
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const t: [string, int] = ["a", 1];
                  return t.splice(1, 1)[0]
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const t: [string, int] = ["a", 1];
                  return t.slice(1)[0] as int
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T> {
                  constructor(private v: T) {}
                  get(): T {
                    return this.v
                  }
                }
                export function f(): Object {
                  const b = new B<number>(1);
                  return b.get()/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T> {
                  constructor(public v: T) {}
                }
                export function f(): Object {
                  const b = new B<number>(1);
                  return b.v/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class S<T> {
                  private a: Array<T> = [];
                  push(x: T): void {
                    this.a.push(x)
                  }
                  pop(): T {
                    return this.a.pop()
                  }
                }
                export function f(): Object {
                  const s = new S<number>();
                  s.push(1);
                  return s.pop()/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function id<T>(x: T): T {
                  return x
                }
                export function f(): Object {
                  return id<number>(1)/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T> {
                  constructor(private v: T) {}
                  get(): T {
                    return this.v
                  }
                }
                export function f(): string {
                  const b = new B<string>("a");
                  return b.get().toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T> {
                  constructor(public v: T) {}
                }
                export function f(): string {
                  const b = new B<string>("a");
                  return b.v.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T>(a: Array<T>): T {
                  return a[0]
                }
                export function f(): Object {
                  return first(["a", "b"]).toUpperCase()+first([1, 2])
                }""")).isEqualTo("A1");
        Assertions.assertThat(run(jdkVersion, "$", """
                function mapAll<T, U>(a: Array<T>, g: (x: T) => U): Array<U> {
                  const r: Array<U> = [];
                  for (const x of a) {
                    r.push(g(x))
                  }
                  return r
                }
                export function f(): Object {
                  return mapAll(["a", "bc"], s => s.toUpperCase()).map(s => s.length)
                }""")).hasToString("[1, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Stack<T> {
                  private items: Array<T> = [];
                  push(x: T): void {
                    this.items.push(x)
                  }
                  pop(): T|undefined {
                    return this.items.pop()
                  }
                  get size(): int {
                    return this.items.length
                  }
                }
                export function f(): Object {
                  const s = new Stack<string>();
                  s.push("a");
                  s.push("b");
                  return s.pop()!.toUpperCase()+s.size
                }""")).isEqualTo("B1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Node3<T> {
                  constructor(public v: T, public next: Node3<T>|null = null) {}
                }
                class L<T> {
                  head: Node3<T>|null = null;
                  size = 0;
                  push(v: T): this {
                    this.head = new Node3(v, this.head);
                    this.size++;
                    return this
                  }
                  toArray(): Array<T> {
                    const r: Array<T> = [];
                    let n = this.head;
                    while (n !== null) {
                      r.push(n.v);
                      n = n.next
                    }
                    return r
                  }
                }
                export function f(): Object {
                  const l = new L<string>().push("a").push("b");
                  return [l.toArray().map(x => x.toUpperCase()), l.size]
                }""")).hasToString("[[B, A], 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class M<K, V> {
                  private ks: Array<K> = [];
                  private vs: Array<V> = [];
                  set(k: K, v: V): void {
                    const i = this.ks.indexOf(k);
                    if (i<0) {
                      this.ks.push(k);
                      this.vs.push(v)
                    } else {
                      this.vs[i] = v
                    }
                  }
                  get(k: K): V|undefined {
                    const i = this.ks.indexOf(k);
                    return i<0?undefined: this.vs[i]
                  }
                }
                export function f(): Object {
                  const m = new M<string, number>();
                  m.set("a", 1);
                  m.set("b", 2);
                  m.set("a", 3);
                  return [(m.get("a") ?? 0)/2, m.get("c") === undefined]
                }""")).hasToString("[1.5, true]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeGuards(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class S {}
                class A extends S {
                  v: int = 3
                }
                export function f(): int {
                  const o: S = new A();
                  if (o instanceof A) {
                    return o.v
                  }
                  return 0
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class S {}
                class A extends S {
                  v: int = 3
                }
                export function f(): int {
                  const o: S = new A();
                  if (!(o instanceof A)) {
                    return 0
                  }
                  return o.v
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  g(): int {
                    return 3
                  }
                }
                export function f(): int {
                  const o: Object = new A();
                  if (o instanceof A) {
                    return o.g()
                  }
                  return 0
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const o: Object = "abc";
                  if (typeof o === "string") {
                    return o.toUpperCase()
                  }
                  return ""
                }""")).isEqualTo("ABC");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: string|number): string {
                  if (typeof s === "string") {
                    return s.toUpperCase()
                  }
                  return "n"
                }
                export function f(): string {
                  return g("a")
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class S {}
                class A extends S {
                  v: int = 3
                }
                export function f(): int {
                  const o: S = new A();
                  return (o instanceof A) && o.v>2?3: 0
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  constructor(m: string, public code: int) {
                    super(m)
                  }
                }
                export function f(): string {
                  try {
                    throw new E1("x", 5)
                  } catch (e) {
                    if (e instanceof E1) {
                      return e.message+e.code
                    }
                    return ""
                  }
                }""")).isEqualTo("x5");
        Assertions.assertThat(run(jdkVersion, "$", """
                class S {}
                class A extends S {
                  v: int = 3
                }
                function isA(x: S): x is A {
                  return x instanceof A
                }
                export function f(): int {
                  const o: S = new A();
                  if (isA(o)) {
                    return o.v
                  }
                  return 0
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Shape = {kind: "c";r: number}| {
                  kind: "s";
                  w: number
                };
                function area(s: Shape): number {
                  switch (s.kind) {
                    case "c": return s.r*s.r;
                    case "s": return s.w*s.w
                  }
                }
                export function f(): Object {
                  return area({kind: "c", r: 2})+area({kind: "s", w: 3})
                }""")).isEqualTo(13.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface C {
                  kind: "c";
                  r: number
                }
                interface S {
                  kind: "s";
                  w: number
                }
                type Sh = C|S;
                function area(s: Sh): number {
                  if (s.kind === "c") {
                    return s.r*s.r
                  }
                  return s.w*s.w
                }
                export function f(): Object {
                  const c: C = {kind: "c", r: 2};
                  const s: S = {kind: "s", w: 3};
                  return area(c)+area(s)
                }""")).isEqualTo(13.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function isStr(x: any): x is string {
                  return typeof x === "string"
                }
                export function f(): Object {
                  const a: Array<any> = ["a", 1];
                  return a.filter(x => isStr(x)).map(x => (x as string).toUpperCase())
                }""")).hasToString("[A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x: any = "abc";
                  return typeof x === "string"?x.length+x.toUpperCase(): 0
                }""")).isEqualTo("3ABC");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number|boolean): string {
                  if (typeof x === "string") {
                    return x.trim()
                  } else if (typeof x === "number") {
                    return "n"+x/2
                  }
                  return x?"T": "F"
                }
                export function f(): Object {
                  return g(" a ")+g(3)+g(true)
                }""")).isEqualTo("an1.5T");
        Assertions.assertThat(run(jdkVersion, "$", """
                type N = {t: "n";v: number}| {
                  t: "add";
                  l: N;
                  r: N
                }
                | {
                  t: "neg";
                  e: N
                };
                function ev(n: N): number {
                  if (n.t === "n")return n.v;
                  if (n.t === "add")return ev(n.l)+ev(n.r);
                  return -ev(n.e)
                }
                export function f(): Object {
                  return ev({t: "add", l: {t: "n", v: 1.5}, r: {t: "neg", e: {t: "n", v: 4}}})
                }""")).isEqualTo(-2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2
                }
                class C extends B {
                  c = 3
                }
                function g(x: A): number {
                  if (x instanceof C) {
                    return x.c+x.b
                  } else if (x instanceof B) {
                    return x.b
                  }
                  return x.a
                }
                export function f(): Object {
                  return [g(new A()), g(new B()), g(new C())]
                }""")).hasToString("[1.0, 2.0, 5.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: any, y: any): Object {
                  if (typeof x === "number" && typeof y === "number") {
                    return x-y
                  }
                  if (typeof x === "string" && typeof y === "string") {
                    return x<y?-1: 1
                  }
                  return 0
                }
                export function f(): Object {
                  return [g(3, 1.5), g("a", "b"), g(1, "a")]
                }""")).hasToString("[1.5, -1, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: unknown): Object {
                  switch (typeof x) {
                    case "string": return x.length;
                    case "number": return x+1;
                    case "boolean": return !x;
                    default: return "?"
                  }
                }
                export function f(): Object {
                  return [g("ab"), g(1), g(true), g(null)]
                }""")).hasToString("[2, 2, false, ?]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Sq {
                  k: 0;
                  s: number
                }
                interface Ci {
                  k: 1;
                  r: number
                }
                const a: Array<Sq|Ci> = [{k: 0, s: 2}, {k: 1, r: 3}];
                export function f(): Object {
                  return a.map(x => x.k === 0?x.s: x.r).concat(a.filter(x => x.k === 1).map(x => x.k))
                }""")).hasToString("[2.0, 3.0, 1]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeGuardsWithArrayCheck(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number|Array<number>): number {
                  const l = Array.isArray(x)?x: [x];
                  return l.reduce((a, b) => a+b, 0)
                }
                export function f(): Object {
                  return [g(3), g([1, 2.5])]
                }""")).hasToString("[3.0, 3.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number|Array<number>|string): Object {
                  if (Array.isArray(x)) {
                    return x.map(v => v*2)
                  }
                  if (!Array.isArray(x) && typeof x === "string") {
                    return x.trim()
                  }
                  return x+1
                }
                export function f(): Object {
                  return [g(3), g([1, 2.5]), g(" a")]
                }""")).hasToString("[4, [2.0, 5.0], a]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeGuardsWithAssignments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: any): Object {
                  if (typeof x === "string") {
                    x = 5;
                    return typeof x
                  }
                  return 0
                }
                export function f(): Object {
                  return g("a")
                }""")).isEqualTo("number");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number): Object {
                  if (typeof x === "string") {
                    x = x.length
                  }
                  return x+1
                }
                export function f(): Object {
                  return [g("abc"), g(5)]
                }""")).hasToString("[4, 6]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number): Object {
                  let r = "";
                  while (typeof x === "string") {
                    r += x;
                    x = r.length>2?0: x
                  }
                  return r+x
                }
                export function f(): Object {
                  return g("ab")
                }""")).isEqualTo("abab0");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: string|null = "abc";
                  n(): number {
                    if (this.v !== null) {
                      const l = this.v.length;
                      this.v = null;
                      return l+(this.v === null?10: 0)
                    }
                    return -1
                  }
                }
                export function f(): Object {
                  const a = new A();
                  return [a.n(), a.n()]
                }""")).hasToString("[13.0, -1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: any = "abc"
                }
                export function f(): Object {
                  const a = new A();
                  if (typeof a.v === "string") {
                    a.v = [1, 2];
                    return a.v.length
                  }
                  return 0
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2
                }
                export function f(): Object {
                  let x: A = new B();
                  let r = 0;
                  for (let i = 0;i<2;i++) {
                    if (x instanceof B) {
                      r += x.b;
                      x = new A()
                    } else {
                      r += x.a*10
                    }
                  }
                  return r
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2;
                  nx: A|null = null
                }
                function g(x: A|null): Object {
                  let r = "";
                  while (x instanceof B) {
                    r += x.b;
                    x = x.nx
                  }
                  return r+(x === null?"n": x.a)
                }
                export function f(): Object {
                  const p = new B();
                  const q = new B();
                  q.b = 3;
                  p.nx = q;
                  const s = new B();
                  s.nx = new A();
                  return [g(p), g(s), g(null)]
                }""")).hasToString("[23n, 21, n]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: any): Object {
                  if (typeof x !== "string") {
                    return 0
                  } else {
                    x = 5
                  }
                  return x
                }
                export function f(): Object {
                  return [g("a"), g(1)]
                }""")).hasToString("[5, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number): Object {
                  if (typeof x === "string") {
                    x = x.trim();
                    x = x+"!";
                    return x
                  }
                  return x
                }
                export function f(): Object {
                  return [g(" a "), g(1)]
                }""")).hasToString("[a!, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number|null): Object {
                  let r = "";
                  if (typeof x === "string") {
                    r += x.toUpperCase();
                    if (r === "A") {
                      x = 7
                    } else {
                      r += x.toLowerCase();
                      x = null
                    }
                    r += x
                  }
                  return r
                }
                export function f(): Object {
                  return [g("a"), g("b"), g(1)]
                }""")).hasToString("[A7, Bbnull, ]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2
                }
                function g(x: A): Object {
                  let r = 0;
                  if (x instanceof B) {
                    for (let i = 0;i<2;i++) {
                      r += x instanceof B?x.b: x.a*10;
                      x = new A()
                    }
                    r += x.a
                  }
                  return r
                }
                export function f(): Object {
                  return g(new B())
                }""")).isEqualTo(13);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2
                }
                function g(x: A): Object {
                  if (x instanceof B) {
                    try {
                      const y = x.b;
                      x = new A();
                      return y+x.a
                    } finally {
                      x = new B()
                    }
                  }
                  return 0
                }
                export function f(): Object {
                  return g(new B())
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(k: number, x: string|number): Object {
                  let r = "";
                  switch (k) {
                    case 1: if (typeof x !== "string")break;
                    r += x.trim();
                    case 2: const y = x;
                    r += y;
                    break;
                    default: r = "d"
                  }
                  return r+x
                }
                export function f(): Object {
                  return [g(1, " a "), g(1, 2), g(2, 3), g(3, "q")]
                }""")).hasToString("[a a  a , 2, 33, dq]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type E = {t: "n";v: number}| {
                  t: "l";
                  l: E
                };
                function g(e: E): number {
                  let d = 0;
                  while (e.t === "l") {
                    d++;
                    e = e.l
                  }
                  return d*10+e.v
                }
                export function f(): Object {
                  return g({t: "l", l: {t: "l", l: {t: "n", v: 3}}})
                }""")).isEqualTo(23.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2
                }
                export function f(): Object {
                  let x: A = new B();
                  const r: Array<any> = [];
                  if (x instanceof B) {
                    r.push(x.b);
                    [x] = [new A()];
                    r.push(x.a, x instanceof B)
                  }
                  let y: A = new B();
                  if (y instanceof B) {
                    r.push(y.b++, y.b);
                    y.b = 9;
                    r.push(y.b)
                  }
                  return r
                }""")).hasToString("[2, 1, false, 2, 3, 9]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a = 1
                }
                class B extends A {
                  b = 2
                }
                export function f(): Object {
                  let x: A = new B();
                  let r = 0;
                  if (x instanceof B && x.b === 2 && (x = new A(), true)) {
                    r = x.a
                  } else {
                    r = -1
                  }
                  return [r, x instanceof B?x.b: x.a]
                }""")).hasToString("[1, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number|Array<number>): Object {
                  if (typeof x === "number") {
                    x = [x]
                  } else if (typeof x === "string") {
                    x = [x.length]
                  }
                  const y = x as Array<number>;
                  return y.map(v => v+1)
                }
                export function f(): Object {
                  return [g(1), g("abc"), g([7])]
                }""")).hasToString("[[2.0], [4.0], [8.0]]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  p: string|null = null;
                  m() {
                    if (this.p === null) {
                      this.p = "x"
                    }
                    return this.p.length
                  }
                }
                export function f(): Object {
                  return new A().m()
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUnionsWithBoolean(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let x: number|boolean = true;
                  return x
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let x: boolean|int = true;
                  return x
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVoidOutsideOfResults(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function g(x: void): int {
                  return 1
                }
                export function f(): int {
                  return 1
                }""", "void is only allowed as the type of a result");
        assertNotCompilable(jdkVersion, """
                interface O {
                  on: void
                }
                export function f(): int {
                  return 1
                }""", "void is only allowed as the type of a result");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const g: (x: void) => int = null;
                  return 1
                }""", "void is only allowed as the type of a result");
        assertNotCompilable(jdkVersion, """
                let v: void;
                export function f(): int {
                  return 1
                }""", "void is only allowed as the type of a result");
        assertNotCompilable(jdkVersion, """
                class A {
                  v: void
                }
                export function f(): int {
                  return 1
                }""", "void is only allowed as the type of a result");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let a: void;
                  return 1
                }""", "void is only allowed as the type of a result");
    }
}
