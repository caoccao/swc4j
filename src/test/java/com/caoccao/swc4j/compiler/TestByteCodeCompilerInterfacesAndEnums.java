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
 * Tests for interfaces, object literals for interfaces, and enums in compiled programs.
 */
public class TestByteCodeCompilerInterfacesAndEnums extends BaseTestCompilePrograms {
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
                export function f(): int {
                  const p: P = {x: 3};
                  return p.y
                }""")).isEqualTo(0);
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
}
