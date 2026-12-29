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
 * Tests for calls, parameters and function values in compiled programs.
 */
public class TestByteCodeCompilerFunctions extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdditionalArguments(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  const g = (x: Object) => x;
                  return g(1, 2)
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                function a(g: (x: int, y: int) => int): int {
                  return g(1, 2)
                }
                export function f(): int {
                  return a(x => x)
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                function a(g: (x: int) => int): int {
                  return g(1)
                }
                export function f(): int {
                  return a((x, y) => x)
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testArgumentsOfUnknownType(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int): String {
                  return "i"
                }
                function g(x: double): String {
                  return "d"
                }
                export function f(): String {
                  const m = {a: 2.5};
                  return g(m.a)
                }""")).isEqualTo("d");
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Math } from "java.lang";
                export function f(): double {
                  const a = [2.5];
                  return Math.max(a[0], 1)
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Math } from "java.lang";
                export function f(): double {
                  const a = [-2.5];
                  return Math.abs(a[0])
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                function g(x: int): String {
                  return "i"
                }
                function g(x: String): String {
                  return "s"
                }
                export function f(): String {
                  const m = {a: "q"};
                  return g(m.a)
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: long): String {
                  return "long"
                }
                function g(a: double): String {
                  return "double"
                }
                export function f(): String {
                  return g(1)
                }""")).isEqualTo("long");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: long): String {
                  return "long"
                }
                function g(a: double): String {
                  return "double"
                }
                export function f(): String {
                  return g(1.5)
                }""")).isEqualTo("double");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBoxedArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int): String {
                  return "i"
                }
                function g(x: Object): String {
                  return "o"
                }
                export function f(): String {
                  const x: Integer = 1;
                  return g(x)
                }""")).isEqualTo("o");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int): String {
                  return "i"
                }
                function g(x: Object): String {
                  return "o"
                }
                export function f(): String {
                  const x: Integer = null;
                  return g(x)
                }""")).isEqualTo("o");
        Assertions.assertThat(run(jdkVersion, "$", """
                import { LinkedList } from "java.util";
                export function f(): Object {
                  const a = new LinkedList();
                  a.add(1);
                  a.add(2);
                  const i: Integer = 1;
                  a.remove(i);
                  return a
                }""")).hasToString("[2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: Object): String {
                  return "o"
                }
                function g(a: int): String {
                  return "i"
                }
                export function f(): String {
                  return g("x")
                }""")).isEqualTo("o");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: String): String {
                  return a === null?"n": "s"
                }
                export function f(): String {
                  return g(null)
                }""")).isEqualTo("n");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCompatibleFunctionTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (x: int): int => x+1;
                  const k: (x: int) => int = g;
                  return k(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(k: (x: int) => int): int {
                  return k(2)
                }
                export function f(): int {
                  const g = (x: int): int => x+1;
                  return h(g)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(): (x: int) => int {
                  const g = (x: int): int => x+1;
                  return g
                }
                export function f(): int {
                  return h()(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  k: (x: int) => int;
                  constructor(k: (x: int) => int) {
                    this.k = k
                  }
                }
                export function f(): int {
                  const g = (x: int): int => x+1;
                  return new A(g).k(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Supplier } from "java.util.function";
                function h(s: Supplier): Object {
                  return s.get()
                }
                export function f(): Object {
                  const g = () => 5;
                  return h(g)
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { IntUnaryOperator } from "java.util.function";
                export function f(): int {
                  const g: (x: int) => int = (x) => x+1;
                  const k: IntUnaryOperator = g;
                  return k.applyAsInt(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const g = (x: int): int => x+1;
                  return [1].map(g)
                }""")).hasToString("[2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Function} from "java.util.function";
                export function f(): Object {
                  const g: Function<int, int >= (x: int) => x*2;
                  return g.apply(2)
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultParametersOfArrowFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (x: int = 5): int => x;
                  return g()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (y: int, x: int = 5): int => x+y;
                  return g(3)
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (a: int, b: int = 4): int => a+b;
                  return g(1)
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDestructuredParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g({a, b}: Record<String, int>): int {
                  return (a as int)+(b as int)
                }
                export function f(): int {
                  return g({a: 1, b: 2})
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g([a, b]: Array<int>): int {
                  return (a as int)+(b as int)
                }
                export function f(): int {
                  return g([1, 2])
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  g({a, b}: Object): int {
                    return (a as int)+(b as int)
                  }
                }
                export function f(): int {
                  return new A().g({a: 1, b: 2})
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g({a, b}: {a: int, b: int}): int {
                  return a+b
                }
                export function f(): int {
                  return g({a: 1, b: 2})
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g([a, b]: int[]): int {
                  return a+b
                }
                export function f(): int {
                  return g([1, 2])
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const g = ([a, b]: Array<Object>) => ""+b+a;
                  return g([1, "b"])
                }""")).isEqualTo("b1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionReferences(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(h: (x: int) => int): int {
                  return h(2)
                }
                function k(x: int): int {
                  return x+1
                }
                export function f(): int {
                  return g(k)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: Object): Object {
                  return (x as int)+1
                }
                export function f(): Object {
                  return [1, 2].map(g)
                }""")).hasToString("[2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static g(x: Object): Object {
                    return (x as int)+1
                  }
                }
                export function f(): Object {
                  return [1, 2].map(A.g)
                }""")).hasToString("[2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int): int {
                  return x+1
                }
                export function f(): int {
                  const h = g;
                  return h(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function n(x: int): String {
                  return ""+x
                }
                function a(g: (x: int) => String): String {
                  return g(3)
                }
                export function f(): String {
                  return a(n)
                }""")).isEqualTo("3");
        Assertions.assertThat(run(jdkVersion, "$", """
                function d(x: int): int {
                  return x*2
                }
                export function f(): Object {
                  return [1, 2].map(d)
                }""")).hasToString("[2, 4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class M {
                  static d(x: int): int {
                    return x*2
                  }
                }
                export function f(): Object {
                  return [1, 2].map(M.d)
                }""")).hasToString("[2, 4]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLiteralsAsArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(b: int[]): int {
                  return b.length
                }
                export function f(): int {
                  return g([1, 2])
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(b: String[]): int {
                  return b.length
                }
                export function f(): int {
                  return g(["1", "2"])
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: int;
                  constructor(b: int[]) {
                    this.n = b.length
                  }
                }
                export function f(): int {
                  return new A([1, 2]).n
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(b: float): float {
                  return b
                }
                export function f(): float {
                  return g(1.5)
                }""")).isEqualTo(1.5F);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(b: char): char {
                  return b
                }
                export function f(): char {
                  return g("a")
                }""")).isEqualTo('a');
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(b: byte): int {
                  return b+1
                }
                export function f(): int {
                  return g(1)
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamedFunctionExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = function h(x: int): int {
                    return x <= 1?1: x*h(x-1)
                  };
                  return g(5)
                }""")).isEqualTo(120);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (n: int): int => n <= 1?1: n*g(n-1);
                  return g(5)
                }""")).isEqualTo(120);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRestParametersAfterDefaultParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int = 1, ...r: int[]): int {
                  return a+r.length
                }
                export function f(): int {
                  return g(5, 1, 2)
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int = 1, ...r: int[]): int {
                  return a+r.length
                }
                export function f(): int {
                  return g()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int, b: int = 2, ...c: int[]): int {
                  let s: int = a+b;
                  for (const x of c)s += x;
                  return s
                }
                export function f(): int {
                  return g(1, 2, 3)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int, b: int = 2, ...c: int[]): int {
                  return a+b+c.length
                }
                export function f(): int {
                  return g(1)
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReturnTypesOfFunctionVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const g = (x: String): String => x;
                  return g("a").trim()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (x: int) => (y: int): int => x+y;
                  return g(1)(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  const o = {inc: (): void => {
                    n++
                  }
                  };
                  for (let i: int = 0;i<3;i++) {
                    (o.inc as () => void)()
                  }
                  return n
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testThisInDefaultParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 6;
                  g(): int {
                    const h = (x: Integer = this.v): Integer => x;
                    return h()
                  }
                }
                export function f(): int {
                  return new A().g()
                }""")).isEqualTo(6);
    }
}
