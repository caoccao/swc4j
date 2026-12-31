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
 * Tests for namespaces, imports, type aliases, module variables and global names in compiled programs.
 */
public class TestByteCodeCompilerNames extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDottedNamespaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "a.b.C", """
                namespace a.b {
                  export class C {
                    f(): int {
                      return 3
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace a.b {
                  export class C {
                    v(): int {
                      return 3
                    }
                  }
                }
                export function f(): int {
                  return new a.b.C().v()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace a {
                  export namespace b {
                    export class C {
                      v: int = 3
                    }
                  }
                }
                export function f(): int {
                  const c: a.b.C = new a.b.C();
                  return c.v
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDuplicateDeclarations(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let a: int = 1;
                  let a: int = 2;
                  return a
                }""", "Duplicate declaration of a in the same scope");
        assertNotCompilable(jdkVersion, """
                function g(a: int, a: int): int {
                  return a
                }
                export function f(): int {
                  return g(1, 2)
                }""", "Duplicate declaration of a in the same scope");
        assertNotCompilable(jdkVersion, """
                class A {
                  x: int = 1;
                  x: int = 2
                }
                export function f(): int {
                  return new A().x
                }""", "Duplicate field x in A");
        assertNotCompilable(jdkVersion, """
                class A {
                  x: int = 1;
                  x(): int {
                    return 2
                  }
                }
                export function f(): int {
                  return new A().x()
                }""", "Duplicate member x in A: a field and a method have the same name");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const a: int = 1;
                  let a: string = "x";
                  return 1
                }""", "Duplicate declaration of a in the same scope");
        assertNotCompilable(jdkVersion, """
                function g(a: int): int {
                  let a: int = 2;
                  return a
                }
                export function f(): int {
                  return g(1)
                }""", "Duplicate declaration of a in the same scope");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const [a, a] = [1, 2];
                  return a
                }""", "Duplicate declaration of a in the same scope");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGlobalConstants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): boolean {
                  const a: Object = null;
                  return a === undefined
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return undefined
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: int = 5): int {
                  return a
                }
                export function f(): int {
                  return g(undefined)
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  return NaN
                }""")).isEqualTo(Double.NaN);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  return Infinity
                }""")).isEqualTo(Double.POSITIVE_INFINITY);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testImports(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { ArrayList as AL } from "java.util";
                export function f(): int {
                  const a: AL = new AL();
                  a.add(1);
                  return a.size()
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                import * as util from "java.util";
                export function f(): int {
                  const a = new util.ArrayList();
                  a.add(1);
                  return a.size()
                }""");
        assertNotCompilable(jdkVersion, """
                import ArrayList from "java.util";
                export function f(): int {
                  const a = new ArrayList();
                  a.add(1);
                  return a.size()
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList as AL, HashMap} from "java.util";
                export function f(): int {
                  const a = new AL();
                  a.add(1);
                  const m = new HashMap();
                  return a.size()+m.size()
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                import {Nope} from "java.util";
                export function f(): int {
                  return 1
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInstanceOfQualifiedNames(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace n {
                  export class A {}
                }
                export function f(): boolean {
                  return new n.A() instanceof n.A
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {}
                export function f(): boolean {
                  return new A() instanceof (A)
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMembersNamedLikeGeneratedOnes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  m(x: int = 5, y: int = 4) {
                    return x + y;
                  }
                }
                class D extends C {
                  m$default(x: int, y: int, n: int) {
                    return 9;
                  }
                }
                function f() {
                  let c: C = new D();
                  return c.m(undefined, 6);
                }""")).isEqualTo(11);
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  m(x: int = 5) {
                    return x;
                  }
                }
                class D extends C {
                  m$default(x: int, n: int) {
                    return 9;
                  }
                }
                function f() {
                  let x: any = undefined;
                  let c: C = new D();
                  return c.m(x);
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  getAdaptedValue(): any;
                }
                class C {
                  getAdaptedValue(): any {
                    return 1;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.getAdaptedValue();
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  getIndexedMembers(): java.util.Map {
                    return new java.util.HashMap();
                  }
                  [k: string]: any;
                }
                function f() {
                  return new A().x;
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  [k: string]: any;
                }
                function f() {
                  let a = new A();
                  a.foo = 7;
                  return "indexedMembers" in a;
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  [k: string]: any;
                }
                function f() {
                  let a = new A();
                  a.indexedMembers = 42;
                  return a.indexedMembers;
                }""")).isEqualTo(42);
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  indexedMembers = 5;
                  [k: string]: any;
                }
                function f() {
                  let c = new C();
                  c.getIndexedMembers = "x";
                  c.foo = 1;
                  return JSON.stringify(c) + c.indexedMembers + ("adaptedValue" in c);
                }""")).isEqualTo("{\"indexedMembers\":5,\"getIndexedMembers\":\"x\",\"foo\":1}5false");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testModuleVariables(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                class A {
                  static n: int = 0
                }
                A.n = 5;
                export function f(): int {
                  return A.n
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export default function f(): int {
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "C", """
                export default class C {
                  f(): int {
                    return 1
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const X: int = 5;
                export function f(): int {
                  return X
                }""")).isEqualTo(5);
        assertNotCompilable(jdkVersion, """
                namespace a {
                  const k: int = 7
                }
                export function f(): int {
                  return a.k
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                let n: int = 2
                function inc(): void {
                  n += 3
                }
                export function f(): int {
                  inc();
                  return n
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export default class D {
                  v(): int {
                    return 4
                  }
                }
                export function f(): int {
                  return new D().v()
                }""")).isEqualTo(4);
        assertNotCompilable(jdkVersion, """
                export default class {
                  v(): int {
                    return 4
                  }
                }
                export function f(): int {
                  return 1
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                const k: int = 1
                class A {
                  static v: int = k+1
                }
                export function f(): int {
                  return A.v
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamesInNamespaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class X {
                  v(): int {
                    return 1
                  }
                }
                namespace b {
                  export class X {
                    v(): int {
                      return 2
                    }
                  }
                }
                export function f(): int {
                  return new X().v()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v(): int {
                    return 1
                  }
                }
                class C extends A {}
                namespace b {
                  export class A {
                    v(): int {
                      return 2
                    }
                  }
                }
                export function f(): int {
                  return new C().v()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  v(): int
                }
                class A implements I {
                  v(): int {
                    return 1
                  }
                }
                namespace b {
                  export interface I {
                    w(): int
                  }
                }
                export function f(): int {
                  let i: I = new A();
                  return i.v()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { ArrayList } from "java.util";
                namespace n {
                  export class ArrayList {
                    size(): int {
                      return 7
                    }
                  }
                }
                export function f(): int {
                  return new ArrayList().size()
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                class X {
                  v(): int {
                    return 1
                  }
                }
                namespace b {
                  export class X {
                    v(): int {
                      return 2
                    }
                  }
                }
                function g(x: X): int {
                  return x.v()
                }
                export function f(): int {
                  return g(new X())
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamespacesAndFunctionsShadowingJavaNames(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace Number {
                  export const max: int = 5;
                  export function clamp(value: int): int {
                    return value > max ? max : value;
                  }
                }
                function f() {
                  return [Number.clamp(9), Number.clamp(2)];
                }""")).isEqualTo(java.util.List.of(5, 2));
        Assertions.assertThat(run(jdkVersion, "$", """
                function equals(value: int): boolean {
                  return value === 1;
                }
                function f() {
                  return [1, 2].map(equals);
                }""")).isEqualTo(java.util.List.of(true, false));
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace JSON { export function say(value: String) { return value; } }
                function f() { return JSON.say("Joe"); }""")).isEqualTo("Joe");
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace Array { export function pick() { return "ok"; } }
                function f() { return Array.pick(); }""")).isEqualTo("ok");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNestedJavaClasses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Map} from 'java.util';
                export function f(): string {
                  for (const e of Map.of("a", "b").entrySet()) {
                    return (e as Map.Entry).getValue() as string
                  }
                  return ""
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testQualifiedStaticMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return java.lang.Integer.parseInt("5")
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return java.lang.Integer.MAX_VALUE
                }""")).isEqualTo(2147483647);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testQualifiedTypeNames(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace n {
                  export class A {
                    v: int = 5
                  }
                }
                function g(a: n.A): int {
                  return a.v
                }
                export function f(): int {
                  return g(new n.A())
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace n {
                  export class A {
                    v(): int {
                      return 5
                    }
                  }
                }
                export function f(): int {
                  let a: n.A = new n.A();
                  return a.v()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let a: java.util.ArrayList = new java.util.ArrayList();
                  a.add("x");
                  return a.size()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace n {
                  export class A {
                    v(): int {
                      return 5
                    }
                  }
                }
                function g(): n.A {
                  return new n.A()
                }
                export function f(): int {
                  return g().v()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace n {
                  export class A {
                    v(): int {
                      return 5
                    }
                  }
                }
                class B {
                  a: n.A = new n.A()
                }
                export function f(): int {
                  return new B().a.v()
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testScopesOfTypeAliases(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = int;
                namespace n {
                  export type T = String
                }
                export function f(): T {
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = int;
                namespace n {
                  type T = String;
                  export function g(): T {
                    return "a"
                  }
                }
                export function f(): T {
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type First = Second;
                type Second = int;
                export function f(): int {
                  const g: First = 1;
                  return g
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = B;
                type B = String;
                export function f(): A {
                  return "b"
                }""")).isEqualTo("b");
        assertNotCompilable(jdkVersion, """
                type A = B;
                type B = A;
                export function f(): A {
                  return "b"
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeAliases(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type U = string|null;
                export function f(): Object {
                  const g: U = "a";
                  return g
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                type S = string;
                export function f(): S {
                  return "a"
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                type S = number;
                export function f(): S {
                  return 1.5
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type U = "a"|"b";
                export function f(): String {
                  const g: U = "a";
                  return g
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                type SS = int[];
                export function f(): int {
                  const a: SS = [1];
                  return a[0]
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Fn = (x: int) => int;
                export function f(): int {
                  const g: Fn = (x: int): int => x+1;
                  return g(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                type L<T >= Array<T>;
                export function f(): int {
                  const l: L<int >= [1, 2];
                  return l[1]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                type L<T >= Array<T>;
                export function f(): Object {
                  const l: L<double >= [1, 2];
                  return l
                }""")).hasToString("[1.0, 2.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUnknownClassNames(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  new Foo();
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  return new Foo(1)
                }""");
        assertNotCompilable(jdkVersion, """
                class A extends Foo {}
                export function f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                import { Foo } from "java.util";
                export function f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  class A {}
                }
                export function f(): Object {
                  return new n.A()
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUnknownNamesInCalls(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  const x = zz.max(1, 2);
                  return 1
                }""", "Unresolved identifier: zz");
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace N {
                  export function g(): int {
                    return 3
                  }
                }
                export function f(): int {
                  return N.g()
                }""")).isEqualTo(3);
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  return Math.max(1, 2)
                }""", "Unresolved identifier: Math");
    }
}
