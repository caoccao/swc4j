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

import java.util.Arrays;

/**
 * Tests for interfaces, object literals for interfaces, and enums in compiled programs.
 */
public class TestByteCodeCompilerInterfacesAndEnums extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantsOfJavaEnumsAsCaseLabels(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import {TimeUnit} from 'java.util.concurrent';
                export function f(): int {
                  switch (TimeUnit.SECONDS) {
                    case TimeUnit.DAYS: return 2;
                    case TimeUnit.SECONDS: return 1
                  }
                  return 0
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumConstants(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                enum E {
                  A = 7/2
                }
                export function f(): int {
                  return E.A.getValue()
                }""");
        assertNotCompilable(jdkVersion, """
                enum E {
                  A = 2**40
                }
                export function f(): int {
                  return E.A.getValue()
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1_000
                }
                export function f(): int {
                  return E.A.getValue()
                }""")).isEqualTo(1000);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1, B = E.A
                }
                export function f(): int {
                  return E.B.getValue()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "x", B = A+"-y"
                }
                export function f(): String {
                  return E.B.getValue()
                }""")).isEqualTo("x-y");
        assertNotCompilable(jdkVersion, """
                enum E {
                  A = 1, A = 2
                }
                export function f(): int {
                  return 1
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1<<3, B = -A, C = ~B
                }
                export function f(): int {
                  return E.A.getValue()+E.B.getValue()+E.C.getValue()+1
                }""")).isEqualTo(8);
        assertNotCompilable(jdkVersion, """
                enum E {
                  A, A
                }
                export function f(): int {
                  return 1
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMembersAsKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up, Down
                }
                const T: Record<D, string> = {
                  [D.Up]: "u", [D.Down]: "d"
                };
                export function f(): Object {
                  const d: D = D.Up;
                  return [T[d], T[D.Down], JSON.stringify(T)]
                }""")).hasToString("[u, d, {\"0\":\"u\",\"1\":\"d\"}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up, Down
                }
                const T: Record<number, string> = {
                  [D.Up]: "u", [D.Down]: "d"
                };
                export function f(): Object {
                  const d: D = D.Up;
                  return [T[d], T[D.Down], T[0], JSON.stringify(T)]
                }""")).hasToString("[u, d, u, {\"0\":\"u\",\"1\":\"d\"}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up = 1, Down
                }
                const T: {[k: number]: string} = {[D.Up]: "u", 2: "d"};
                export function f(): Object {
                  const d: D = D.Up;
                  return [T[d], T[D.Down], T[2], JSON.stringify(T)]
                }""")).hasToString("[u, d, d, {\"1\":\"u\",\"2\":\"d\"}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type K = "a"|"b";
                const T: Record<K, number> = {
                  a: 1, b: 2
                };
                export function f(): Object {
                  let s = 0;
                  const ks: K[] = ["a", "b"];
                  for (const k of ks)s += T[k];
                  return [s, "a" in T]
                }""")).hasToString("[3.0, true]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMembersAsValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = "q", B = "r"
                }
                function g(s: string): boolean {
                  return s === F.A
                }
                export function f(): boolean {
                  return g("q")
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = 1, B = 2
                }
                function g(x: int): boolean {
                  return x === F.B
                }
                export function f(): boolean {
                  return g(2)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum C {
                  Red = "red"
                }
                export function f(): string {
                  return `${C.Red}`
                }""")).isEqualTo("red");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = 1, B = 2
                }
                export function f(): string {
                  return "x"+F.A
                }""")).isEqualTo("x1");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = 1, B = 2
                }
                export function f(): int {
                  const m = {[F.A]: 1, [F.B]: 2};
                  return m[F.B]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = "q"
                }
                export function f(): string {
                  return JSON.stringify({s: F.A})
                }""")).isEqualTo("{\"s\":\"q\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = 1, B = 2
                }
                export function f(): int {
                  return F.A|F.B
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = 1, B = 2
                }
                export function f(): boolean {
                  return F.A<F.B
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = 1, B = 2
                }
                export function f(): int {
                  return F.A
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  A = 1, B = 2, C = 4
                }
                function has(x: number, g: F): boolean {
                  return (x&g) !== 0
                }
                export function f(): Object {
                  const x = F.A|F.C;
                  return [x, has(x, F.B), has(x, F.C), F.B+1, F.C>F.B]
                }""")).hasToString("[5, false, true, 3, true]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionalInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  g(x: int): int
                }
                interface B extends A {
                  g(x: int): int
                }
                export function f(): int {
                  const b: B = (x: int) => x;
                  return b.g(5)
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  (x: int): int
                }
                interface B extends A {
                  (x: int): int
                }
                export function f(): int {
                  const b: B = x => x;
                  return b(5)
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Comparator} from 'java.util';
                interface C extends Comparator<Object> {}
                export function f(): int {
                  const b: C = (x: Object, y: Object) => -1;
                  return b.compare(1, 2)
                }""")).isEqualTo(-1);
        assertNotCompilable(jdkVersion, """
                interface A {
                  g(x: int): int;
                  h(): int
                }
                export function f(): int {
                  const a: A = (y: int) => y;
                  return a.g(1)
                }""", "A function cannot be converted to A, because A does not have exactly one abstract method");
        assertNotCompilable(jdkVersion, """
                interface A {
                  g(x: int): int;
                  h(): int
                }
                function k(a: A): int {
                  return a.g(1)
                }
                export function f(): int {
                  return k((y: int) => y)
                }""", "Method not found: k with argument types [function]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  g(x: int): int;
                  h?(): int
                }
                export function f(): int {
                  const a: A = (y: int) => y;
                  return a.g(1)
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                interface A {
                  g(x: int): int;
                  h(): int
                }
                function g1(y: int): int {
                  return y
                }
                export function f(): int {
                  const a: A = g1;
                  return a.g(1)
                }""", "A function cannot be converted to A, because A does not have exactly one abstract method");
        assertNotCompilable(jdkVersion, """
                interface A {
                  g(x: int): int;
                  h(): int
                }
                export function f(): int {
                  const o = {a: (y: int) => y};
                  const a: A = o.a;
                  return a.g(1)
                }""", "A function cannot be converted to A, because A does not have exactly one abstract method");
        assertNotCompilable(jdkVersion, """
                interface A {
                  (x: int): int;
                  n: string
                }
                export function f(): int {
                  const a: A = (y: int) => y;
                  return a(1)
                }""", "A function cannot be converted to A, because A does not have exactly one abstract method");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfacePropertiesThroughTheInterface(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  name: String
                }
                class A implements I {
                  name: String = "a"
                }
                export function f(): String {
                  const i: I = new A();
                  return i.name
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  name: String
                }
                class A implements I {
                  name: String = "a"
                }
                export function f(): String {
                  const i: I = new A();
                  i.name = "b";
                  return i.name
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  name: String
                }
                class A implements I {
                  name: String = "a"
                }
                export function f(): Object {
                  const i: I = new A();
                  return i?.name
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  readonly x: int;
                  y: int
                }
                class A implements P {
                  x: int = 1;
                  y: int = 2
                }
                export function f(): int {
                  const p: P = new A();
                  return p.x+p.y
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  y: int
                }
                class A implements P {
                  y: int = 2
                }
                export function f(): int {
                  const p: P = new A();
                  p.y = 9;
                  return p.y
                }""")).isEqualTo(9);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfacesThatExtendEachOther(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface A extends B {}
                interface B extends A {}
                export function f(): int {
                  return 1
                }""", "Interface A extends itself");
        assertNotCompilable(jdkVersion, """
                interface A extends A {}
                export function f(): int {
                  return 1
                }""", "Interface A extends itself");
        assertNotCompilable(jdkVersion, """
                interface A extends C {}
                interface B extends A {}
                interface C extends B {}
                export function f(): int {
                  return 1
                }""", "Interface A extends itself");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMembersOfObjectLiteralsForInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(): int
                }
                export function f(): int {
                  const i: I = {m() {
                    return 2
                  }
                  };
                  return i.m()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(): int;
                  v: int
                }
                export function f(): int {
                  const a = {v: 1};
                  const i: I = {...a, m: () => 2};
                  return i.m()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface D {
                  [k: string]: string
                }
                export function f(): string {
                  const d: D = {a: "v"};
                  return d["a"]
                }""")).isEqualTo("v");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface D {
                  [k: string]: string
                }
                export function f(): string {
                  const d: D = {};
                  d["a"] = "v";
                  return d["a"]
                }""")).isEqualTo("v");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const p: P = {x: 1};
                  const q = {...p, x: 2};
                  return q.x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): boolean {
                  const p: P = {x: 1};
                  return "x" in p
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testObjectLiteralsForInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const p: P = {x: 1};
                  return p.getX()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                function g(): P {
                  return {x: 1}
                }
                export function f(): int {
                  return g().getX()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                  y?: int
                }
                export function f(): int {
                  const p: P = {x: 3};
                  return p.x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                  y?: int
                }
                export function f(): Object {
                  const p: P = {x: 3};
                  return [p.y, p.y ?? 4, p.y === undefined]
                }""")).isEqualTo(Arrays.asList(null, 4, true));
        assertNotCompilable(jdkVersion, """
                interface P {
                  x: int
                }
                export function f(): int {
                  const p: P = {y: 3};
                  return p.x
                }""");
        assertNotCompilable(jdkVersion, """
                interface P {
                  x: int
                }
                export function f(): int {
                  const p: P = {x: 3, z: 1};
                  return p.x
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  g(a: int): int
                }
                export function f(): int {
                  const p: P = {g: (a: int) => a+1};
                  return p.g(4)
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                  q: P
                }
                export function f(): int {
                  const p: P = {x: 3, q: {x: 5, q: null}};
                  return p.x+p.q.x
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const p: P = {x: 3};
                  p.x = 7;
                  return p.x
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                function g(p: P): int {
                  return p.x
                }
                export function f(): int {
                  return g({x: 4})
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const a: Array<P >= [{x: 1}, {x: 2}];
                  return a[1].x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                function g(p: P): String {
                  return "p"
                }
                function g(m: Object): String {
                  return "o"
                }
                export function f(): String {
                  return g({y: 4})
                }""")).isEqualTo("o");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  l: Array<double>
                }
                export function f(): Object {
                  const p: P = {l: [1]};
                  return p.l[0]/2
                }""")).isEqualTo(0.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalParametersOfInterfaceMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int, b?: Integer): int {
                  return b == null?a: a+b
                }
                export function f(): int {
                  return g(1)
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  g(a: int, b?: Integer): int {
                    return b == null?a: a+b
                  }
                }
                export function f(): int {
                  return new A().g(1)
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int;
                  constructor(a: int, b?: Integer) {
                    this.v = b == null?a: a+b
                  }
                }
                export function f(): int {
                  return new A(1).v
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface L {
                  log(a: int, b?: Integer): int
                }
                class X implements L {
                  log(a: int, b?: Integer): int {
                    return a
                  }
                }
                export function f(): int {
                  const l: L = new X();
                  return l.log(1)
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  g(a?: String): String
                }
                class A implements I {
                  g(a?: String): String {
                    return a ?? "d"
                  }
                }
                export function f(): String {
                  const i: I = new A();
                  return i.g()
                }""")).isEqualTo("d");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalPrimitiveProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface O {
                  retries?: int
                }
                function g(o: O): int {
                  return o.retries ?? 10
                }
                export function f(): int {
                  return g({})
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface O {
                  on?: boolean
                }
                function g(o: O): boolean {
                  return o.on ?? true
                }
                export function f(): boolean {
                  return g({})
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface O {
                  retries?: int
                }
                function g({retries = 10}: O): int {
                  return retries
                }
                export function f(): int {
                  return g({})
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                class O {
                  retries?: int
                }
                function g(o: O): int {
                  const {retries = 10} = o;
                  return retries
                }
                export function f(): int {
                  return g(new O())
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  y?: int;
                  g(): boolean {
                    return this.y == null
                  }
                }
                export function f(): boolean {
                  return new A().g()
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  y?: int
                }
                class A implements P {
                  y?: int
                }
                export function f(): Object {
                  const p: P = new A();
                  return p.y
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  y?: int
                }
                export function f(): int {
                  return new A().y ?? 3
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                  y?: int
                }
                function g(p: P): int {
                  return p.x+(p.y ?? 2)
                }
                export function f(): int {
                  return g({x: 1})
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: {a?: number;b: string} = {b: "x"};
                  return [o.a ?? 5, o.a === undefined, "a" in o, o.b.length]
                }""")).hasToString("[5, true, false, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: {a?: number;b: string} = {b: "x"};
                  o.a = 2;
                  const {a = 7, b} = o;
                  delete o.a;
                  const {a: c = 8} = o;
                  return [a, b, c]
                }""")).hasToString("[2.0, x, 8.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRestParametersOfInterfaceMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface L {
                  log(...a: int[]): int
                }
                class X implements L {
                  log(...a: int[]): int {
                    return a.length
                  }
                }
                export function f(): int {
                  const l: L = new X();
                  return l.log(1, 2)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  s(...n: int[]): int
                }
                class A implements I {
                  s(...n: int[]): int {
                    let r: int = 0;
                    for (const x of n)r += x;
                    return r
                  }
                }
                export function f(): int {
                  const i: I = new A();
                  return i.s(1, 2, 3)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  s(...n: int[]): int
                }
                class A implements I {
                  s(...n: int[]): int {
                    return n.length
                  }
                }
                export function f(): int {
                  const i: I = new A();
                  return i.s()
                }""")).isEqualTo(0);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchWithEnumMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 10, B = 20
                }
                export function f(): int {
                  const n: int = 20;
                  switch (n) {
                    case E.B: return 1
                  }
                  return 0
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 10, B = 20
                }
                export function f(): int {
                  const n: int = 1;
                  switch (n) {
                    case E.B: return 1
                  }
                  return 0
                }""")).isEqualTo(0);
        assertNotCompilable(jdkVersion, """
                enum E {
                  A, B
                }
                enum F {
                  C, D
                }
                export function f(): int {
                  const e: E = E.B;
                  switch (e) {
                    case F.D: return 1
                  }
                  return 0
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace n {
                  export enum E {
                    A, B
                  }
                }
                export function f(): int {
                  const e = n.E.B;
                  switch (e) {
                    case n.E.B: return 1
                  }
                  return 0
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "x", B = "y"
                }
                export function f(): int {
                  const s: String = "x";
                  switch (s) {
                    case E.A: return 1
                  }
                  return 0
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                enum E {
                  A = "x"
                }
                export function f(): int {
                  switch (1) {
                    case E.A: return 1
                  }
                  return 0
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A, B
                }
                export function f(): int {
                  const e: E = E.B;
                  switch (e) {
                    case E.A: return 4;
                    case E.B: return 5
                  }
                  return 0
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeParametersOfInterfaceMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface G {
                  g<Item>(x: Item): Item
                }
                class X implements G {
                  g<Item>(x: Item): Item {
                    return x
                  }
                }
                export function f(): Object {
                  const c: G = new X();
                  return c.g("a")
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface G {
                  g<T>(x: T): T
                }
                class X implements G {
                  g<T>(x: T): T {
                    return x
                  }
                }
                export function f(): Object {
                  const c: G = new X();
                  return c.g("a")
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testValuesForInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const o = {x: 1};
                  const p: P = o;
                  return p.x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int = 1
                }
                interface P {
                  x: int
                }
                export function f(): int {
                  const p: P = new A();
                  return p.x
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                interface P {
                  x: int
                }
                class A {}
                export function f(): int {
                  const p: P = new A();
                  return 1
                }""", "Type A cannot be converted to P, because it has no public member x that fits");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const l: Array<int> = [1, 2];
                  const m: Array<P> = l.map(v => ({x: v}));
                  return m[1].x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): int {
                  const l: Array<P> = [{x: 1}];
                  const m: Array<P> = l.concat([{x: 2}]);
                  return m[1].x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int = 1
                }
                interface P {
                  x: int
                }
                function g(p: P): int {
                  return p.x
                }
                export function f(): int {
                  return g(new A())
                }""")).isEqualTo(1);
    }
}
