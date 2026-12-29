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
 * Tests for accessors, constructors, overriding methods and member names in compiled programs.
 */
public class TestByteCodeCompilerMembers extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAbstractClassesAndHierarchies(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                abstract class A {}
                export function f(): int {
                  new A();
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class A extends java.lang.String {}
                export function f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class I {}
                class A implements I {}
                export function f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class A {
                  notify(): void {}
                }
                export function f(): int {
                  new A();
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                interface I {}
                class A extends I {}
                export function f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class A {
                  abstract g(): int
                }
                export function f(): int {
                  return 1
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class A {
                  abstract n(): String;
                  m(): String {
                    return this.n()+"A"
                  }
                }
                class B extends A {
                  n(): String {
                    return "B"
                  }
                }
                export function f(): String {
                  return new B().m()
                }""")).isEqualTo("BA");
        assertNotCompilable(jdkVersion, """
                abstract class A {
                  abstract n(): String
                }
                class B extends A {}
                export function f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                abstract class A {
                  abstract n(): String
                }
                export function f(): Object {
                  return new A()
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAccessors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  private v: int = 5;
                  get x(): int {
                    return this.v
                  }
                }
                export function f(): int {
                  return new A().x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 5;
                  set x(n: int) {
                    this.v = n
                  }
                }
                export function f(): int {
                  const a: A = new A();
                  a.x = 7;
                  return a.v
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static get x(): int {
                    return 5
                  }
                }
                export function f(): int {
                  return A.x
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  private _x: int = 1;
                  get x(): int {
                    return this._x
                  }
                  set x(v: int) {
                    this._x = v*2
                  }
                }
                export function f(): int {
                  const a = new A();
                  a.x = 5;
                  return a.x
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  private _x: int = 1;
                  get x(): int {
                    return this._x
                  }
                  set x(v: int) {
                    this._x = v
                  }
                }
                export function f(): int {
                  const a = new A();
                  a.x += 5;
                  a.x *= 2;
                  return a.x
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static get z(): int {
                    return 7
                  }
                }
                export function f(): int {
                  return A.z
                }""")).isEqualTo(7);
        assertNotCompilable(jdkVersion, """
                class A {
                  get x(): int {
                    return 1
                  }
                }
                export function f(): int {
                  const a = new A();
                  a.x = 2;
                  return a.x
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  get isOk(): boolean {
                    return true
                  }
                }
                export function f(): boolean {
                  return new A().isOk
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Acc {
                  private t: int = 0;
                  add(...n: int[]): Acc {
                    for (const x of n)this.t += x;
                    return this
                  }
                  get total(): int {
                    return this.t
                  }
                }
                export function f(): int {
                  return new Acc().add(1, 2).add(3, 4, 5).total
                }""")).isEqualTo(15);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAsyncAndGeneratorFunctions(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                export function* f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                export async function f(): int {
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class A {
                  async g(): int {
                    return 1
                  }
                }
                export function f(): int {
                  return new A().g()
                }""");
        assertNotCompilable(jdkVersion, """
                class A {
                  *g(): int {
                    return 1
                  }
                }
                export function f(): int {
                  return new A().g()
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testClassExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function a(): int {
                  return new (class {
                    v(): int {
                      return 1
                    }
                  })().v()
                }
                function b(): int {
                  return new (class {
                    v(): int {
                      return 2
                    }
                  })().v()
                }
                export function f(): int {
                  return a()*10+b()
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  a(): int {
                    return new (class {
                      v(): int {
                        return 1
                      }
                    })().v()
                  }
                  b(): int {
                    return new (class {
                      v(): int {
                        return 2
                      }
                    })().v()
                  }
                }
                export function f(): int {
                  return new A().a()*10+new A().b()
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = (): int => new (class {
                    v(): int {
                      return 1
                    }
                  })().v();
                  const h = (): int => new (class {
                    v(): int {
                      return 2
                    }
                  })().v();
                  return g()*10+h()
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: Object = new (class {
                    toString(): String {
                      return "1"
                    }
                  })()
                }
                class B {
                  x: Object = new (class {
                    toString(): String {
                      return "2"
                    }
                  })()
                }
                export function f(): String {
                  return ""+new A().x+new B().x
                }""")).isEqualTo("12");
        Assertions.assertThat(run(jdkVersion, "$", """
                function a(): int {
                  return new (class {
                    v(): int {
                      return 1
                    }
                  })().v()
                }
                function b(): int {
                  return new (class {
                    w(): int {
                      return 2
                    }
                  })().w()
                }
                export function f(): int {
                  return a()*10+b()
                }""")).isEqualTo(12);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstructorsWithBranches(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 0;
                  constructor(v: int = 9) {
                    this.v = v
                  }
                }
                class B extends A {
                  constructor(c: boolean) {
                    if (c) {
                      super(1)
                    } else {
                      super(2)
                    }
                  }
                }
                export function f(): int {
                  return new B(false).v
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int;
                  constructor(v: int = 9) {
                    this.v = v
                  }
                }
                class B extends A {
                  constructor(c: boolean) {
                    if (c)super(1);
                    else super(3)
                  }
                }
                export function f(): int {
                  return new B(false).v
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int;
                  constructor(v: int) {
                    this.v = v
                  }
                }
                class B extends A {
                  constructor(c: boolean) {
                    if (c) {
                      super(1)
                    } else {
                      super(2)
                    }
                  }
                }
                export function f(): int {
                  return new B(false).v
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int;
                  constructor(x: int) {
                    this.x = x
                  }
                }
                class B extends A {
                  constructor() {
                    super(5);
                    this.x++
                  }
                }
                export function f(): int {
                  return new B().x
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int = 1
                }
                class B extends A {
                  constructor(a: boolean) {
                    if (a) {
                      super();
                      this.x = 2
                    } else {
                      super()
                    }
                  }
                }
                export function f(): int {
                  return new B(true).x
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFieldInitializers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function n(): int {
                  return 3
                }
                class A {
                  y: int = n();
                  constructor(n: int) {}
                }
                export function f(): int {
                  return new A(9).y
                }""")).isEqualTo(3);
        assertNotCompilable(jdkVersion, """
                class A {
                  y: int = x;
                  constructor(x: int) {}
                }
                export function f(): int {
                  return new A(5).y
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  static v: int = 3
                }
                class A {
                  y: int = C.v;
                  constructor(C: int) {}
                }
                export function f(): int {
                  return new A(9).y
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionsInFields(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  g(x: int): int
                }
                class A implements P {
                  g = (x: int): int => x+1
                }
                export function f(): int {
                  const p: P = new A();
                  return p.g(2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  f1: (x: int) => int = x => x*2;
                  g(): int {
                    return this.f1(2)
                  }
                }
                export function f(): int {
                  return new A().g()
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedProtectedFields(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { AbstractList } from "java.util";
                class L extends AbstractList {
                  get(i: int): Object {
                    return null
                  }
                  size(): int {
                    return 0
                  }
                  g(): int {
                    return this.modCount
                  }
                }
                export function f(): int {
                  return new L().g()
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { AbstractList } from "java.util";
                class L extends AbstractList {
                  get(i: int): Object {
                    return null
                  }
                  size(): int {
                    return 0
                  }
                  g(): int {
                    const h = (): int => this.modCount;
                    return h()
                  }
                }
                export function f(): int {
                  return new L().g()
                }""")).isEqualTo(0);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMisplacedConstructorCalls(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class A {}
                class B extends A {
                  g(): void {
                    super()
                  }
                }
                export function f(): int {
                  new B();
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class A {}
                class B extends A {
                  constructor() {
                    super();
                    super()
                  }
                }
                export function f(): int {
                  new B();
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class A {}
                class B extends A {
                  constructor() {
                    try {
                      super()
                    } catch (e) {}
                  }
                }
                export function f(): int {
                  new B();
                  return 1
                }""");
        assertNotCompilable(jdkVersion, """
                class A {}
                class B extends A {
                  v: int = 1;
                  constructor() {
                    let x: int = this.v;
                    super()
                  }
                }
                export function f(): int {
                  return new B().v
                }""");
        assertNotCompilable(jdkVersion, """
                class A {
                  x: int = 1
                }
                class B extends A {
                  constructor(a: boolean) {
                    if (a) {
                      super()
                    }
                  }
                }
                export function f(): int {
                  return new B(true).x
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamedClassExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class X {
                  v(): int {
                    return 1
                  }
                }
                function b(): int {
                  return new (class X {
                    v(): int {
                      return 2
                    }
                  })().v()
                }
                export function f(): int {
                  return new X().v()*10+b()
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                function a(): int {
                  return new (class X {
                    v(): int {
                      return 1
                    }
                  })().v()
                }
                function b(): int {
                  return new (class X {
                    v(): int {
                      return 2
                    }
                  })().v()
                }
                export function f(): int {
                  return a()*10+b()
                }""")).isEqualTo(12);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamesOfMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  ["ab"]: int = 1
                }
                export function f(): int {
                  new A();
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  ["ab"](): int {
                    return 1
                  }
                }
                export function f(): int {
                  new A();
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  "a.b": int = 1;
                  g(): int {
                    return this["a.b"]
                  }
                }
                export function f(): int {
                  return new A().g()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  "a/b"(): int {
                    return 1
                  }
                }
                export function f(): int {
                  return new A()["a/b"]()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  ["ab"](): int {
                    return 1
                  }
                }
                export function f(): int {
                  return new A().ab()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  "a-b" = 1
                }
                export function f(): String {
                  return E["a-b"].name()
                }""")).isEqualTo("A-B");
        assertNotCompilable(jdkVersion, """
                class A {
                  ["a"+"b"]: int = 1
                }
                export function f(): String {
                  return "xy"
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverridingMethodsWithOtherSignatures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v(): Object {
                    return "a"
                  }
                }
                class B extends A {
                  v(): String {
                    return "b"
                  }
                }
                export function f(): Object {
                  let a: A = new B();
                  return a.v()
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T> {
                  get(): T {
                    return null
                  }
                }
                class SB extends Box<String> {
                  get(): String {
                    return "b"
                  }
                }
                export function f(): Object {
                  let a: Box<String >= new SB();
                  return a.get()
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v(): Object {
                    return "a"
                  }
                  w(): Object {
                    return this.v()
                  }
                }
                class B extends A {
                  v(): String {
                    return "b"
                  }
                }
                export function f(): Object {
                  return new B().w()
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v() {
                    return null
                  }
                  w(): Object {
                    return this.v()
                  }
                }
                class B extends A {
                  v() {
                    return "b"
                  }
                }
                export function f(): Object {
                  return new B().w()
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A<T> {
                  v(x: T): String {
                    return "a"
                  }
                }
                class B extends A<String> {
                  v(x: String): String {
                    return "b"
                  }
                }
                export function f(): String {
                  let a: A<String >= new B();
                  return a.v("q")
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v(x: int): String {
                    return "a"
                  }
                }
                class B extends A {
                  v(): String {
                    return "b"
                  }
                }
                export function f(): String {
                  let a: A = new B();
                  return a.v(1)
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 1;
                  equals(o: A): boolean {
                    return true
                  }
                }
                export function f(): boolean {
                  const a: Object = new A();
                  return a.equals(new A())
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testProtectedMethodsInArrowFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { AbstractList } from "java.util";
                class L extends AbstractList {
                  n: int = 0;
                  get(i: int): Object {
                    return null
                  }
                  size(): int {
                    return 0
                  }
                  g(): int {
                    const h = (): void => {
                      this.removeRange(0, 0);
                      this.n = 5
                    };
                    h();
                    return this.n
                  }
                }
                export function f(): int {
                  return new L().g()
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Object } from "java.lang";
                class A {
                  g(): int {
                    const h = (): void => {
                      this.finalize()
                    };
                    h();
                    return 1
                  }
                }
                export function f(): int {
                  return new A().g()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n(): String {
                    return "A"
                  }
                }
                class B extends A {
                  n(): String {
                    const g = (): String => super.n();
                    return g()
                  }
                }
                export function f(): String {
                  return new B().n()
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testProtectedMethodsOfOtherObjects(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class A {
                  f(): Object {
                    let o: Object = new Object();
                    return o.clone()
                  }
                }
                export function f(): Object {
                  return new A().f()
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  let o: Object = new Object();
                  return o.clone()
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReadonlyFields(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class A {
                  readonly x: int = 1
                }
                export function f(): int {
                  const a: A = new A();
                  a.x = 2;
                  return a.x
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReturnTypeThis(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: int = 1;
                  inc(): this {
                    this.n++;
                    return this
                  }
                }
                export function f(): int {
                  return new A().inc().n
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: int = 1;
                  inc(): this {
                    this.n++;
                    return this
                  }
                }
                export function f(): int {
                  return new A().inc().inc().n
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 2;
                  add(n: int): this {
                    this.v += n;
                    return this
                  }
                }
                class B extends A {
                  two(): int {
                    return this.v
                  }
                }
                export function f(): int {
                  return new B().add(3).two()
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStaticBlocks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static z: int = 1;
                  static {
                    if (A.z>5) {
                      var y: int = 3
                    }
                    A.z = y
                  }
                }
                export function f(): int {
                  return A.z
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static z: int = 0;
                  static {
                    for (let i: int = 0;i<2;i++) {
                      var k: int = i
                    }
                    A.z = k+1
                  }
                }
                export function f(): int {
                  return A.z
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static z: int = 1;
                  static {
                    var y: int = 3;
                    const g = (): void => {
                      y = 7
                    };
                    g();
                    A.z = y
                  }
                }
                export function f(): int {
                  return A.z
                }""")).isEqualTo(7);
    }
}
