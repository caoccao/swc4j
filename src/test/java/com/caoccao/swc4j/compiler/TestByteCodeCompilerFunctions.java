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
                  const m: any = {a: "q"};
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
    public void testCallbackObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Comparator} from 'java.util';
                class C implements Comparator<int> {
                  compare(a: int, b: int): int {
                    return a-b
                  }
                }
                export function f(): Object {
                  const l = new java.util.ArrayList<int>();
                  l.add(3);
                  l.add(1);
                  l.add(2);
                  l.sort(new C());
                  return l
                }""")).hasToString("[1, 2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Function} from 'java.util.function';
                class G implements Function<int, int> {
                  apply(x: int): int {
                    return x+1
                  }
                }
                export function f(): Object {
                  return [1, 2].map(new G())
                }""")).hasToString("[2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface T {
                  (x: int): int
                }
                class G implements T {
                  call(x: int): int {
                    return x+1
                  }
                }
                export function f(): Object {
                  return [1, 2].map(new G())
                }""")).hasToString("[2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const c = {m: (x: int) => x+1};
                  return [1, 2].map(c.m)
                }""")).hasToString("[2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const c = {cmp: (a: int, b: int) => a-b};
                  return [3, 1, 2].sort(c.cmp)
                }""")).hasToString("[1, 2, 3]");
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
    public void testElementTypesOfFunctionTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<Record<string, string>> = [{k: "a"}];
                  return a.map(r => r.k.toUpperCase())[0] as string
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<Array<string>> = [["a"]];
                  return a.map(l => l[0].toUpperCase())[0] as string
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<[string, int]> = [["a", 1]];
                  return a.map(([s, n]) => s.toUpperCase())[0] as string
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const g: (b: Array<string>) => string = b => b[0].toUpperCase();
                  return g(["a"])
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const g = (): Array<string> => ["a"];
                  return g()[0].toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const g = (): Array<string> => ["a"];
                  const b = g();
                  return b[0].toUpperCase()
                }""")).isEqualTo("A");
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
    public void testIdentityOfFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g() {}
                export function f(): boolean {
                  const a = g;
                  const b = g;
                  return a === b
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  private cbs: Array<(x: int) => void> = [];
                  on(cb: (x: int) => void): void {
                    this.cbs.push(cb)
                  }
                  off(cb: (x: int) => void): void {
                    this.cbs = this.cbs.filter(c => c !== cb)
                  }
                  n(): int {
                    return this.cbs.length
                  }
                }
                function h(x: int): void {}
                export function f(): int {
                  const a = new A();
                  a.on(h);
                  a.off(h);
                  return a.n()
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static m(): int {
                    return 1
                  }
                }
                export function f(): boolean {
                  return A.m === A.m
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int): int {
                  return x
                }
                export function f(): int {
                  const l: Object[] = [];
                  const h = [g];
                  return h.indexOf(g)
                }""")).isEqualTo(0);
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
    public void testOmittedArgumentsOfSuperCalls(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: string, b: string = "-", c: string = "c"+b): string {
                    return a+b+c
                  }
                }
                class B extends A {
                  m(a: string, b: string = "+", c: string = "d"+b): string {
                    return super.m(a, undefined, c)+super.m(a, b)
                  }
                }
                export function f(): Object {
                  const a: A = new B();
                  return a.m("x", undefined, "z")+a.m("y")
                }""")).isEqualTo("x-zx+c+y-d+y+c+");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: string, b?: string): string {
                    return a+(b ?? "?")
                  }
                  k(a: number, b: number = 2): number {
                    return a*b
                  }
                }
                class B extends A {
                  m(a: string, b?: string): string {
                    return super.m(a)+super.m(a, b)+"B"
                  }
                  k(a: number, b: number = 3): number {
                    return super.k(a)*100+super.k(a, b)
                  }
                }
                export function f(): Object {
                  const a: A = new B();
                  return [a.m("x"), a.m("x", "y"), a.k(2), a.k(2, 5)]
                }""")).hasToString("[x?x?B, x?xyB, 406.0, 410.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: string, ...b: Array<string>): string {
                    return a+b.length
                  }
                }
                class B extends A {
                  m(a: string, ...b: Array<string>): string {
                    return super.m(a)+super.m(a, "p", "q")+"B"
                  }
                }
                export function f(): Object {
                  return new B().m("x")
                }""")).isEqualTo("x0x2B");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: number, b: number = 2): number {
                    return a*b
                  }
                }
                class B extends A {
                  g(): number {
                    return [1, 2].map(x => super.m(x)).reduce((p, q) => p+q, 0)
                  }
                  m(a: number, b: number = 5): number {
                    return -1
                  }
                }
                export function f(): Object {
                  return new B().g()
                }""")).isEqualTo(6.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRecursiveFunctionsWithoutReturnType(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function fact(n: int) {
                  return n <= 1?1: n*fact(n-1)
                }
                export function f(): int {
                  return fact(5)
                }""")).isEqualTo(120);
        Assertions.assertThat(run(jdkVersion, "$", """
                function fact(n: int) {
                  if (n <= 1)return 1;
                  return n*fact(n-1)
                }
                export function f(): int {
                  return fact(5)
                }""")).isEqualTo(120);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  fact(n: int) {
                    return n <= 1?1: n*this.fact(n-1)
                  }
                }
                export function f(): int {
                  return new A().fact(5)
                }""")).isEqualTo(120);
        Assertions.assertThat(run(jdkVersion, "$", """
                class N {
                  l: N = null;
                  r: N = null;
                  v: int = 1;
                  sum() {
                    return this.v+(this.l?this.l.sum(): 0)+(this.r?this.r.sum(): 0)
                  }
                }
                export function f(): int {
                  const n = new N();
                  n.l = new N();
                  n.r = new N();
                  return n.sum()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const fact = (n: int) => n <= 1?1: n*fact(n-1);
                  return fact(5)
                }""")).isEqualTo(120);
        Assertions.assertThat(run(jdkVersion, "$", """
                function a(n: int) {
                  if (n <= 0)return 1;
                  return b(n-1)
                }
                function b(n: int) {
                  return a(n-1)
                }
                export function f(): int {
                  return a(5)
                }""")).isEqualTo(1);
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

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUndefinedArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int, b: int = a*2, c: int = a+b): int {
                  return a+b+c
                }
                export function f(): int {
                  return g(1, undefined, 3)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: string, b: string = "-", c: string = "c"): string {
                  return a+b+c
                }
                export function f(): string {
                  return g("a", undefined, "z")
                }""")).isEqualTo("a-z");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  constructor(public a: number = 1, public b: string = "b", public c: number = a*2) {}
                  t(): string {
                    return this.a+this.b+this.c
                  }
                }
                export function f(): Object {
                  return [new A().t(), new A(undefined, "x").t(), new A(2, undefined, 5).t(), new A(3).t()]
                }""")).hasToString("[1b2, 1x2, 2b5, 3b6]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  constructor(public a: number = 1, public b: string = "b", public c: number = a*2) {}
                  t(): string {
                    return this.a+this.b+this.c
                  }
                }
                class B extends A {}
                export function f(): Object {
                  return [new B(undefined, "x", 9).t(), new B(2, undefined, 5).t()]
                }""")).hasToString("[1x9, 2b5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: number, b: number = a+1, c: number = a+b, ...r: Array<number>): number {
                  return a+b*10+c*100+r.length*1000
                }
                export function f(): Object {
                  return [g(1), g(1, undefined, 3), g(1, 5, undefined, 7, 8), g(1, 2, 3)]
                }""")).hasToString("[321.0, 321.0, 2651.0, 321.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVoidCallbacks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int): void {}
                export function f(): int {
                  [1, 2].forEach(x => g(x));
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const a: Array<() => void> = [() => {}];
                  a.forEach(g => g());
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  g(): void {}
                }
                export function f(): int {
                  const a: Array<A> = [new A()];
                  a.forEach(x => x.g());
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: int = 0;
                  g(x: int): void {
                    this.n += x
                  }
                  h(): int {
                    [1].forEach(x => this.g(x));
                    return this.n
                  }
                }
                export function f(): int {
                  return new A().h()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int): void {}
                export function f(): Object {
                  return [1].map(x => g(x))
                }""")).hasToString("[null]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(cb: () => Object): void {
                  cb()
                }
                function g(): void {}
                export function f(): int {
                  h(() => g());
                  return 1
                }""")).isEqualTo(1);
    }
}
