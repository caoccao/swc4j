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
 * Tests for scopes, captured variables and arrow functions in compiled programs.
 */
public class TestByteCodeCompilerClosures extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCapturedParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from 'java.util.function';
                namespace n {
                  export class Test {
                    g(x: int): int {
                      const h: IntSupplier = () => x;
                      x++;
                      return h()
                    }
                    f(): int {
                      return this.g(2)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from 'java.util.function';
                namespace n {
                  export class Test {
                    g(x: int): int {
                      const h: IntSupplier = () => ++x;
                      return h()+x
                    }
                    f(): int {
                      return this.g(2)
                    }
                  }
                }""")).isEqualTo(6);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCapturesInAssignmentTargets(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = {};
                  const g = (): void => {
                    m.a = 1
                  };
                  g();
                  return m
                }""")).hasToString("{a=1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = [1];
                  const g = (): void => {
                    a[0] = 5
                  };
                  g();
                  return a
                }""")).hasToString("[5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int = 1
                }
                export function f(): int {
                  const a: A = new A();
                  const g = (): void => {
                    a.x = 5
                  };
                  g();
                  return a.x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const m = {};
                  ["a", "b"].forEach(k => {
                    m[k] = 1
                  });
                  return m
                }""")).hasToString("{a=1, b=1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const v: int = 5;
                  const g = (): Object => {
                    const [a = v] = [];
                    return a
                  };
                  return g()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const v: Integer = 5;
                  const g = (x: Integer = v): Integer => x;
                  return g()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  const g = (): int => n;
                  const [a = (n = 5)] = [];
                  return g()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  const g = (): int => n;
                  const [a = n++] = [];
                  return g()
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantVariables(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const x: int = 1;
                  x = 2;
                  return x
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const [a] = [1];
                  a = 3;
                  return 2
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  for (const x of [1]) {
                    x = 3
                  }
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const o = 1;
                  o++;
                  return o
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const o = [1];
                  o[0] = 3;
                  return o[0]
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultFunctionsCapturingLaterParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function run(action: () => int = () => count, count: int = 5): int {
                  return action() + count;
                }
                function f() {
                  return [run(), run(() => 1), run(undefined, 2)];
                }""")).isEqualTo(List.of(10, 6, 4));
        Assertions.assertThat(run(jdkVersion, "$", """
                const run = (action: () => int = () => count, count: int = 5) => action();
                function inferred(action = () => count, count: int = 6) { return action(); }
                function f() { return [run(), inferred()]; }""")).isEqualTo(List.of(5, 6));
        assertNotCompilable(jdkVersion, """
                function run(value: int = count, count: int = 5) { return value; }
                function f() { return run(); }""",
                "Unresolved identifier: count");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Function } from "java.util.function";
                namespace n {
                  export class Test {
                    f(): String {
                      const g: Function = (s) => s+"y";
                      return g("x")
                    }
                  }
                }""")).isEqualTo("xy");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = function(a: int): int {
                    return a+2
                  };
                  return g(5)
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let f: (x: int) => int = (x: int): int => x+1;
                  return f(3)
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function ap(g: (x: int) => int, v: int): int {
                  return g(v)
                }
                export function f(): int {
                  return ap((x: int): int => x+2, 3)
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface F {
                    (x: int): int
                  }
                  export class Test {
                    f(): int {
                      const g: F = (x: int): int => x+1;
                      return g(1)
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface F {
                    run(x: int): int
                  }
                  export class Test {
                    f(): int {
                      const g: F = (x: int): int => x+1;
                      return g.run(1)
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    f(): int {
                      let fs: IntSupplier[] = [() => 2];
                      return fs[0]()
                    }
                  }
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionsInStaticMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static s: int = 2;
                    static g(): int {
                      const h = (): int => Test.s+1;
                      return h()
                    }
                    f(): int {
                      return Test.g()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    static s: IntSupplier = () => 5;
                    f(): int {
                      return Test.s()
                    }
                  }
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testImmediatelyInvokedFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  let y: int = ((n: int): int => {
                    x = n;
                    return x;
                  })(4);
                  return x+y
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  let y: int = ((n: int): int => {
                    x++;
                    return x;
                  })(4);
                  return x+y
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 2;
                  (() => {
                    x = 5
                  })();
                  return x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return ((a: int, b: int = 4): int => a+b)(5, 4)
                }""")).isEqualTo(9);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredArrowFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      const h = (): int => 3;
                      return h()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      const h = (i: int): int => i+1;
                      return h(2)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      const h = (): int => 3;
                      return h.getAsInt()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const mul = (a: int, b: int): int => a*b;
                  return mul(2, 3)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const cc = (a: String, b: String): String => a+b;
                  return cc("a", "b")
                }""")).isEqualTo("ab");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const s = (a: int, b: int, c: int, d: int): int => a+b+c+d;
                  return s(1, 2, 3, 4)
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const p = (a: int): boolean => a>3;
                  return p(5)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const fact = (n: int): int => n <= 1?1: n*fact(n-1);
                  return fact(5)
                }""")).isEqualTo(120);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const o = (a: int[]): int => a.length+a[0];
                  return o([5, 6, 7])
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const f = (x: int): int => x*2;
                  let x: int = 33;
                  return f(x)
                }""")).isEqualTo(66);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredTypesOfLocalVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "";
                  for (const c of "abc") {
                    const u = c.toUpperCase();
                    s += u
                  }
                  return s
                }""")).isEqualTo("ABC");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  for (const i in [5]) {
                    const k = i.trim();
                    return k
                  }
                  return ""
                }""")).isEqualTo("0");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v(): int {
                    return 3
                  }
                }
                export function f(): int {
                  const a: A[] = [new A()];
                  for (const x of a) {
                    const v = x.v();
                    return v
                  }
                  return 0
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  const g = (): String => {
                    for (const c of "a") {
                      const u = c.toUpperCase();
                      return u
                    }
                    return ""
                  };
                  return g()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  try {
                    throw new Error("x")
                  } catch ({message}) {
                    const l = message.toUpperCase();
                    return l
                  }
                }""")).isEqualTo("X");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g() {
                  for (const c of "a") {
                    return c.toUpperCase()
                  }
                  return ""
                }
                export function f(): Object {
                  return g()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let c: int = 5;
                  for (const c of "abc") {
                    const u = c;
                    return u
                  }
                  return ""
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let a: int = 5;
                  {
                    const {a} = {a: "q"};
                    const b = a;
                    return b
                  }
                }""")).isEqualTo("q");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  if (true) {
                    var [a] = [1]
                  }
                  return a
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIteratedStrings(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  for (let c of "a😀") x++;
                  return x
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let r: String = "";
                  for (const c of "a😀")r = c;
                  return r
                }""")).isEqualTo("😀");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLexicalThis(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from 'java.util.function';
                namespace n {
                  export class Test {
                    private x: int = 3;
                    f(): int {
                      const h: IntSupplier = () => this.x;
                      return h()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    g(): int {
                      return 3;
                    }
                    f(): int {
                      const h: IntSupplier = (): int => this.g();
                      return h()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    x: int = 3;
                    f(): int {
                      const h: IntSupplier = (): int => {
                        this.x = 4;
                        return this.x;
                      };
                      return h()
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    #x: int = 3;
                    f(): int {
                      const h: IntSupplier = (): int => this.#x;
                      return h()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntUnaryOperator } from "java.util.function";
                namespace n {
                  export class Test {
                    k: int = 4;
                    mk(): IntUnaryOperator {
                      return (x: int): int => x+this.k
                    }
                    f(): int {
                      const g: IntUnaryOperator = this.mk();
                      this.k = 6;
                      return g(3)
                    }
                  }
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    v: int = 1;
                    f(): int {
                      const self: Test = this;
                      const g = function(): int {
                        return self.v+11
                      };
                      return g()
                    }
                  }
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    x: int = 8;
                    h: IntSupplier = () => this.x;
                    f(): int {
                      return this.h()
                    }
                  }
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    x: int = 8;
                    h: IntSupplier = () => this.x;
                    f(): int {
                      return this.h.getAsInt()
                    }
                  }
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Runnable } from "java.lang";
                namespace n {
                  export class Test {
                    c: int = 0;
                    f(): int {
                      const r: Runnable = () => this.c++;
                      r();
                      return this.c
                    }
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamesOfTemporaryVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let $i: int = 19;
                  let a: int[] = [1, 2];
                  for (let x of a) {}
                  return $i
                }""")).isEqualTo(19);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let $length: int = 19;
                  let a: int[] = [1, 2];
                  for (let x of a) {}
                  return $length
                }""")).isEqualTo(19);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let $array: int = 9;
                  let a: int[] = [1, 2, 3];
                  for (let x of a) {}
                  return $array
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let $temp: int = 1;
                  let $tempList: int = 2;
                  let [a, b] = [100, $temp];
                  return a+$tempList+b
                }""")).isEqualTo(103);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNestedCaptures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    f(): int {
                      const x: int = 3;
                      const g: IntSupplier = (): int => {
                        const h: IntSupplier = () => x;
                        return h()
                      };
                      return g()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from 'java.util.function';
                namespace n {
                  export class Test {
                    f(): int {
                      let x: int = 3;
                      const g: IntSupplier = (): int => {
                        const h: IntSupplier = () => x;
                        return h()
                      };
                      return g()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const add = (a: int) => {
                    const g = (b: int): int => a+b;
                    return g(10)
                  };
                  return add(5)
                }""")).isEqualTo(15);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    k: int = 1;
                    f(): int {
                      const a = (): int => {
                        const b = (): int => {
                          this.k += 6;
                          return this.k
                        };
                        return b()
                      };
                      return a()
                    }
                  }
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      let x: int = 1;
                      const s = (): void => {
                        const t = (): void => {
                          x++
                        };
                        t()
                      };
                      s();
                      return x
                    }
                  }
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReassignedParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: int, b: int, c: int): int {
                  const g = () => {
                    a = a+1
                  };
                  g();
                  return a+b
                }
                export function f(): int {
                  return h(1, 3, 100)
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: int, b: string, c: string): string {
                  const g = () => {
                    a = a+1
                  };
                  g();
                  return b
                }
                export function f(): string {
                  return h(1, "b", "c")
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  h(a: int, b: string, c: string): string {
                    [1].forEach(x => {
                      a += x
                    });
                    return b
                  }
                }
                export function f(): string {
                  return new A().h(1, "b", "c")
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  constructor(a: int, public b: int, c: int) {
                    const g = () => {
                      a++
                    };
                    g()
                  }
                }
                export function f(): int {
                  return new A(1, 3, 100).b
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(n: int, k: int, z: int): int {
                  let r: int = k;
                  const step = () => {
                    n--;
                    r += 5
                  };
                  while (n>0) {
                    step()
                  }
                  return r
                }
                export function f(): int {
                  return h(2, 3, 50)
                }""")).isEqualTo(13);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: int, b: int): int {
                  const g = () => {
                    a = a+1
                  };
                  g();
                  return a+b
                }
                export function f(): int {
                  return h(2, 3)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const h = (a: int, b: int) => {
                    const g = () => {
                      a = a+1
                    };
                    g();
                    return a+b
                  };
                  return h(2, 3)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: int, b: int = 3): int {
                  const g = () => {
                    a = a+1
                  };
                  g();
                  return a+b
                }
                export function f(): int {
                  return h(2)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: int, ...b: int[]): int {
                  const g = () => {
                    a = a+1
                  };
                  g();
                  return a+b[0]
                }
                export function f(): int {
                  return h(2, 3)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r = [3, 1];
                  return r.sort((a, b) => {
                    const g = () => {
                      a = a
                    };
                    g();
                    return a-b
                  })
                }""")).hasToString("[1, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const l: Array<int> = [1, 2];
                  return l.reduce((acc, x) => {
                    [1, 1].forEach(y => {
                      acc += x
                    });
                    return acc
                  }, 1)
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: int, b: int, z: int = b, c: () => int = () => {
                  a = a+1;
                  return a
                }): int {
                  return z
                }
                export function f(): int {
                  return h(0, 2)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: number, b: string, c: Array<number>, d: boolean): string {
                  const g = () => {
                    a += 1;
                    c = [a];
                    d = !d
                  };
                  g();
                  b += "!";
                  return a+b+c.join()+d
                }
                export function f(): Object {
                  return h(1, "b", [2, 3], true)
                }""")).isEqualTo("2b!2false");
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(a: number, b: number, c: number): number {
                  const g = () => {
                    b = b*2
                  };
                  g();
                  const k = () => {
                    c++;
                    a--
                  };
                  k();
                  k();
                  return a*100+b*10+c
                }
                export function f(): Object {
                  return h(5, 2, 1)
                }""")).isEqualTo(343.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const g = (a: number, b: number, c: number) => {
                    const k = () => {
                      a = c;
                      c = b;
                      b = 0
                    };
                    k();
                    return [a, b, c]
                  };
                  return g(1, 2, 3)
                }""")).hasToString("[3.0, 0.0, 2.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReturnTypesOfArrowFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from 'java.util.function';
                namespace n {
                  export class Test {
                    f(): int {
                      const g: IntSupplier = () => {
                        try {
                          throw new Error("b")
                        } catch (e) {
                          return 6;
                        }
                      };
                      return g()
                    }
                  }
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const g = (x: Object): Object => {
                    return null
                  };
                  return g(1)
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Function } from "java.util.function";
                namespace n {
                  export class Test {
                    f(): Object {
                      let k: int = 0;
                      const g: Function = (x) => {
                        if (x == null)return;
                        k++;
                      };
                      g(1);
                      return g(null)
                    }
                  }
                }""")).isNull();
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testScopesOfLoops(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int[] = [1, 2, 3];
                  let x: int = 9;
                  for (let x of a) {}
                  return x
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let x: String = "hello";
                  for (let x in "ab") {}
                  return x
                }""")).isEqualTo("hello");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let x: String = "hello";
                  for (let x in [1, 2]) {}
                  return x
                }""")).isEqualTo("hello");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int = 0;
                  for (let x of [10, 20]) {
                    a += x
                  }
                  return a
                }""")).isEqualTo(30);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 5;
                  for (let x: int = 0;x<3;x++) {}
                  return x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  var s: int = 0;
                  for (var i: int = 0;i<4;i++) {
                    s += i
                  }
                  return s
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  var s: int = 0;
                  for (var i: int = 0;i<4;i++) {
                    s = i
                  }
                  return i
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testScopesOfTryAndSwitch(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  let y: int = 0;
                  try {
                    let x: int = 2;
                    y = x;
                  } finally {
                    y += x;
                  }
                  return y
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  try {
                    throw new Error("b")
                  } catch (x) {}
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  switch (1) {
                    case 1: let x: int = 2;
                    break;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 10;
                  {
                    let x: int = 1;
                    {
                      let x: String = "s";
                    }
                    x++
                  }
                  return x
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let r: int = 0;
                  for (let i: int = 0;i<3;i++) {
                    let t: int;
                    t = t+1;
                    r = r+t
                  }
                  return r
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  var s: int = 0;
                  if (true) {
                    var k: int = 5
                  }
                  s = k+1;
                  return s
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let e: String = "b";
                  try {
                    throw new Error("x")
                  } catch (e) {
                    let y: int = 1;
                  }
                  return e+1
                }""")).isEqualTo("b1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSharedParameterInDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int, next = () => ++x) {
                  return [next(), x, next(), x];
                }
                function f() {
                  return g(2);
                }""")).isEqualTo(List.of(3, 3, 4, 4));
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int, next: () => int = () => x) {
                  x = 7;
                  return next();
                }
                function f() {
                  return g(2);
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int;
                  constructor(x: int, next: () => int = () => x) {
                    x = 7;
                    this.v = next();
                  }
                }
                function f() {
                  return new A(2).v;
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int, y: () => int = () => x) {
                  const z = () => ++x;
                  return [y(), z(), y()];
                }
                function f() {
                  return g(2);
                }""")).isEqualTo(List.of(2, 3, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int, fn: () => int = () => ++x, z = fn()) {
                  return [x, z, fn(), x];
                }
                function f() {
                  return g(2);
                }""")).isEqualTo(List.of(3, 3, 4, 4));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSharedVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let c: int = 0;
                  const inc = (): void => {
                    c++
                  };
                  inc();
                  inc();
                  inc();
                  return c*2
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let c: int = 0;
                  const inc = (): int => c++;
                  inc();
                  inc();
                  inc();
                  return c
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let s: int = 0;
                  const fs: Object[] = [1, 2];
                  for (let i: int = 0;i<2;i++) {
                    const g = (): int => i;
                    s += g()-i
                  }
                  return s
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let r: String = "";
                  const g = (s: String): void => {
                    r = s.toUpperCase()
                  };
                  g("t");
                  return r
                }""")).isEqualTo("T");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: int = 1;
                  const g = (): int => {
                    let a: int = 3;
                    return a
                  };
                  return g()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (x: int): int => {
                    try {
                      return x
                    } finally {
                      x = 9
                    }
                  };
                  return g(4)
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let l: long = 1;
                  const g = (x: long): long => x+l;
                  l = 4;
                  return g(2)
                }""")).isEqualTo(6L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  let d: double = 1.5;
                  const g = (): void => {
                    d += 2
                  };
                  g();
                  return d
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  let b: boolean = false;
                  const g = (): void => {
                    b = true
                  };
                  g();
                  return b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  let g: () => int = (): int => {
                    n++;
                    return n
                  };
                  g();
                  return g()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      let a: int = 1;
                      {
                        const g = (): int => a;
                        a = 2;
                        return g()
                      }
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      let x: int = 1;
                      const g = (): void => {
                        try {
                          x = 5;
                          throw new Error("a")
                        } catch (e) {
                          x = x+1
                        } finally {
                          x = x+3
                        }
                      };
                      g();
                      return x
                    }
                  }
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      let t: int = 0;
                      const add = (n: int): void => {
                        t += n;
                        if (n>0)add2(n-1)
                      };
                      const add2 = (n: int): void => {
                        t += n;
                        if (n>0)add(n-1)
                      };
                      add(5);
                      return t
                    }
                  }
                }""")).isEqualTo(15);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVarInLoops(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { IntSupplier } from "java.util.function";
                export function f(): int {
                  let g: IntSupplier = null;
                  for (var i: int = 0;i<3;i++) {
                    if (i == 0)g = (): int => i
                  }
                  return g.getAsInt()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { IntSupplier } from "java.util.function";
                export function f(): int {
                  let g: IntSupplier = null;
                  for (let k: int = 0;k<3;k++) {
                    var j: int = k+1;
                    if (k == 0)g = (): int => j
                  }
                  return g.getAsInt()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { IntSupplier } from "java.util.function";
                export function f(): Object {
                  const fs = [];
                  for (var i: int = 0;i<3;i++) {
                    fs.push((): int => i)
                  }
                  const r = [];
                  for (const g of fs) {
                    r.push((g as IntSupplier).getAsInt())
                  }
                  return r
                }""")).hasToString("[3, 3, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {IntSupplier} from "java.util.function";
                export function f(): Object {
                  const fs = [];
                  for (let i: int = 0;i<3;i++) {
                    fs.push((): int => i)
                  }
                  const r = [];
                  for (const g of fs) {
                    r.push((g as IntSupplier).getAsInt())
                  }
                  return r
                }""")).hasToString("[0, 1, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {IntSupplier} from "java.util.function";
                export function f(): Object {
                  const fs = [];
                  for (const x of [1, 2]) {
                    fs.push((): Object => x)
                  }
                  const r = [];
                  for (const g of fs) {
                    r.push((g as () => Object)())
                  }
                  return r
                }""")).hasToString("[1, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  var x: int = 1;
                  {
                    var x: int = 9
                  }
                  return x
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  var x: int = 1;
                  const g = (): void => {
                    x = 9
                  };
                  g();
                  return x
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  if (false) {
                    var x: int = 1
                  }
                  return x
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const fs = [];
                  for (let [i, j] = [0, 0];i<2;i++) {
                    fs.push((): Object => i)
                  }
                  const r = [];
                  for (const g of fs)r.push((g as () => Object)());
                  return r
                }""")).hasToString("[0, 1]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVariablesDeclaredAfterFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = () => h();
                  const h = () => 5;
                  return g()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const get = () => x;
                  let x = 1;
                  x = 2;
                  return get()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const isEven = (n: int) => n === 0 || isOdd(n-1);
                  const isOdd = (n: int) => n !== 0 && isEven(n-1);
                  return isEven(4)
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const get = () => o.v;
                  const o = {v: 3};
                  return get() as int
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const g = () => h(3);
                  const k = 2;
                  const h = (n: number): number => n/k;
                  const even = (n: number): boolean => n === 0?true: odd(n-1);
                  const odd = (n: number): boolean => n === 0?false: even(n-1);
                  return [g(), even(7), odd(7)]
                }""")).hasToString("[1.5, false, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const log: Array<string> = [];
                  const start = () => {
                    log.push("s");
                    stop()
                  };
                  const stop = () => {
                    log.push("e"+cnt)
                  };
                  let cnt = 0;
                  cnt++;
                  start();
                  return log.join()
                }""")).isEqualTo("s,e1");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = () => b();
                  const b = () => c();
                  const c = () => 7;
                  return a()
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a = () => b()+1;
                  const k = 3;
                  const b = () => k*2;
                  return a()
                }""")).isEqualTo(7);
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  const a = () => b();
                  const b = () => a();
                  return a()
                }""", "The type of the result of a cannot be inferred, because it depends on a function that depends on it");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a = (n: int) => n>0?b(n-1): 0;
                  const b = (n: int) => n>0?c(n-1): 1;
                  const c = (n: int) => a(n);
                  return a(5)
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = () => x+1;
                  const {x} = {x: 4};
                  return g() as int
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  run(): string {
                    const g = () => this.n+h();
                    const h = () => "!";
                    return g()
                  }
                  n: string = "q"
                }
                export function f(): string {
                  return new A().run()
                }""")).isEqualTo("q!");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVariablesOfLoopIterations(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    f(): int {
                      let a: IntSupplier = null;
                      let b: IntSupplier = null;
                      for (let i: int = 0;i<2;i++) {
                        if (i == 0)a = () => i+10;
                        else b = () => i;
                      }
                      return a()+b()+1
                    }
                  }
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    f(): int {
                      let fs: IntSupplier[] = [null, null, null];
                      for (let i: int = 0;i<3;i++) {
                        if (i == 1) {
                          fs[i] = () => 9;
                          continue
                        }
                        fs[i] = () => i
                      }
                      let a: IntSupplier = fs[0];
                      let b: IntSupplier = fs[2];
                      return a()+b()+1
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      let r: int = 0;
                      for (const x of [1, 2]) {
                        const g = (): void => {
                          r += x as int
                        };
                        g()
                      }
                      return r
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): String {
                      let r: String = "";
                      for (const k in {
                        a: 1, b: 2
                      }) {
                        const g = (): void => {
                          r = k+r
                        };
                        g()
                      }
                      return r
                    }
                  }
                }""")).isEqualTo("ba");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      let s: int = 0;
                      let i: int = 0;
                      do {
                        i++;
                        if (i == 2)continue;
                        const g = (): int => i;
                        s += g()
                      } while (i<4);
                      return s-2
                    }
                  }
                }""")).isEqualTo(6);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVariablesOfSwitchClauses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  switch (1) {
                    case 0: let y: int = 1;
                    break;
                    case 1: y = 5;
                    const g = (): void => {
                      y = 7
                    };
                    g();
                    return y
                  }
                  return 0
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  switch (1) {
                    case 1: const g = (): int => h();
                    const h = (): int => 3;
                    return g()
                  }
                  return 0
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  switch (1) {
                    case 1: const g = (): int => y;
                    let y: int = 3;
                    return g()
                  }
                  return 0
                }""")).isEqualTo(3);
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  switch (1) {
                    case 0: let y: int = 1;
                    break;
                    case 1: return y
                  }
                  return 0
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let r: int = 0;
                  for (let i: int = 0;i<3;i++) {
                    switch (i) {
                      case 0: let k: int = 10;
                      const g = (): void => {
                        k++
                      };
                      g();
                      r += k;
                      break;
                      case 1: k = 1;
                      r += k;
                      break
                    }
                  }
                  return r
                }""")).isEqualTo(12);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVariablesUsedBeforeTheirDeclaration(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { AutoCloseable } from "java.lang";
                class R implements AutoCloseable {
                  v: int = 1;
                  close(): void {}
                }
                export function f(): int {
                  const h = (): int => r.v;
                  using r: R = new R();
                  return h()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { AutoCloseable } from "java.lang";
                class R implements AutoCloseable {
                  v: int = 1;
                  close(): void {}
                }
                export function f(): int {
                  {
                    const h = (): int => r.v;
                    using r: R = new R();
                    return h()
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { AutoCloseable } from "java.lang";
                class R implements AutoCloseable {
                  static s: String = "";
                  close(): void {
                    R.s += "x"
                  }
                }
                function g(): int {
                  const h = (): Object => r;
                  using r: R = new R();
                  h();
                  return 1
                }
                export function f(): String {
                  g();
                  return R.s
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const g = (): Object => a;
                  const {a} = {a: 1};
                  return g()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const h = (): int => y;
                  let y: int = 3;
                  return h()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let r: int = 0;
                  for (let i: int = 0;i<2;i++) {
                    const h = (): int => z;
                    const z: int = i+2;
                    r += h()
                  }
                  return r
                }""")).isEqualTo(5);
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const a = x+1;
                  let x: int = 1;
                  return a
                }""");
    }
}
