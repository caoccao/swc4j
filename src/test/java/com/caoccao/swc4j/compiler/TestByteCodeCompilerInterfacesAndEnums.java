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

import com.caoccao.swc4j.exceptions.JsTypeError;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import java.util.List;

import java.util.Arrays;

/**
 * Tests for interfaces, object literals for interfaces, and enums in compiled programs.
 */
public class TestByteCodeCompilerInterfacesAndEnums extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAccessorCollisionsWithDefaultOverloads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                class C implements P {
                  x = 2;
                  getX(a: int = 5) {
                    return a;
                  }
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  return c.getX() * 10 + p.x;
                }""")).isEqualTo(52);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                class A implements P {
                  x = 2;
                }
                class C extends A {
                  getX(i: int = 9) {
                    return i;
                  }
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  return c.getX() * 10 + p.x;
                }""")).isEqualTo(92);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                class C implements P {
                  x = 2;
                  setX(v: int, y: int = 3): void {
                    this.x = v + y;
                  }
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  p.x = 4;
                  return c.x;
                }""")).isEqualTo(4);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                class C implements P {
                  readonly x = 2;
                  setX(v: int, y: int = 3): void {}
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  p.x = 4;
                  return c.x;
                }""")).isInstanceOf(JsTypeError.class);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAccessorNamesOfOtherMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  x: int;
                  getX(): int;
                  get$x(): int;
                }
                function f() {
                  const p: X = {
                    x: 1,
                    getX() {
                      return 2;
                    },
                    get$x() {
                      return 3;
                    }
                  };
                  return p.x * 100 + p.getX() * 10 + p.get$x();
                }""")).isEqualTo(123);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  a: number;
                  getA(): number;
                  get$a(): number;
                }
                function f() {
                  let a: A = {
                    a: 1,
                    getA() {
                      return 2;
                    },
                    get$a() {
                      return 3;
                    }
                  };
                  return a.get$a();
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x: number;
                  getX(n?: int): number;
                }
                function f() {
                  let a: A = {
                    x: 1,
                    getX(n?: int) {
                      return 2;
                    }
                  };
                  return a.x;
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  get x(): number {
                    return 1;
                  }
                }
                class B extends A {
                  getX(): number {
                    return 2;
                  }
                }
                function f() {
                  let b = new B();
                  return b.x * 10 + b.getX();
                }""")).isEqualTo(12.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  get x(): int {
                    return 2;
                  }
                }
                class Q extends P {
                  getX() {
                    return 7;
                  }
                }
                function f() {
                  let q = new Q();
                  return q.x + ":" + q.getX();
                }""")).isEqualTo("2:7");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  x: int;
                  get$x(): int;
                  getX(): int;
                  get$$x(): int;
                  setX(v: int): void;
                }
                function f() {
                  const p: X = {
                    x: 1,
                    getX() {
                      return 2;
                    },
                    get$x() {
                      return 3;
                    },
                    get$$x() {
                      return 4;
                    },
                    setX(v) {
                      this.x = v * 2;
                    },
                  };
                  p.setX(5);
                  return [p.x, p.getX(), p.get$x(), p.get$$x()].join();
                }""")).isEqualTo("10,2,3,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  get x() {
                    return 1;
                  }
                  set x(v: int) {
                    this.l += v;
                  }
                  l = 0;
                }
                class B extends A {
                  getX() {
                    return 2;
                  }
                  setX(v: int) {
                    this.l += v * 100;
                  }
                }
                class C extends B {
                  getX() {
                    return 3;
                  }
                }
                function f() {
                  let c = new C();
                  c.x = 1;
                  c.setX(1);
                  let a: A = c;
                  let b: B = c;
                  return [a.x, b.x, c.x, b.getX(), c.getX(), c.l].join();
                }""")).isEqualTo("1,1,1,3,3,101");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  getX() {
                    return 1;
                  }
                }
                class B extends A {
                  get x() {
                    return 2;
                  }
                }
                function f() {
                  let b = new B();
                  let a: A = b;
                  return [a.getX(), b.getX(), b.x].join();
                }""")).isEqualTo("1,1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                class A {
                  getX() {
                    return 1;
                  }
                }
                class B extends A implements P {
                  x = 5;
                  getX() {
                    return 2;
                  }
                }
                function f() {
                  let b = new B();
                  let a: A = b;
                  let p: P = b;
                  p.x = 7;
                  return [a.getX(), b.getX(), p.x, b.x].join();
                }""")).isEqualTo("2,2,7,7");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                class C implements P {
                  get x() {
                    return 1;
                  }
                  getX() {
                    return 2;
                  }
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  let q: any = c;
                  return [c.x, p.x, c.getX(), q.x, "x" in c, "getX" in c].join();
                }""")).isEqualTo("1,1,2,1,true,true");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAccessorNamesThatCollide(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Shape {
                  a: string;
                  A: string
                }
                export function f(): string {
                  const s: Shape = {a: "a", A: "b"};
                  return s.A
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  ok: boolean;
                  isOk: boolean
                }
                export function f(): boolean {
                  const i: I = {ok: true, isOk: false};
                  return i.isOk
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  getValue(): string;
                  value: string
                }
                export function f(): string {
                  const i: I = {getValue: () => "a", value: "b"};
                  return i.getValue()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: number
                }
                class C implements I {
                  x: number = 1;
                  setX(v: number): void {
                    this.x = v*100
                  }
                }
                export function f(): number {
                  const c: I = new C();
                  c.x = 5;
                  return c.x
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  get x(): int {
                    return 1
                  }
                  get X(): int {
                    return 5
                  }
                }
                export function f(): int {
                  const c = new C();
                  return c.x+c.X
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Point {
                  x: number;
                  X: number;
                  getX(): string
                }
                export function f(): Object {
                  const p: Point = {x: 1, X: 2, getX: () => "g"};
                  p.X = 7;
                  p.x = 5;
                  return p.x+","+p.X+p.getX()+JSON.stringify(p)
                }""")).isEqualTo("5,7g{\"x\":5,\"X\":7}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x: number = 1;
                  X: number = 2;
                  get y(): number {
                    return 3
                  }
                  get Y(): number {
                    return 4
                  }
                  getY(): number {
                    return 5
                  }
                }
                interface I {
                  x: number;
                  X: number;
                  y: number;
                  Y: number
                }
                export function f(): Object {
                  const c = new C();
                  const i: I = c;
                  return [i.x, i.X, i.y, i.Y, c.getY()]
                }""")).hasToString("[1.0, 2.0, 3.0, 4.0, 5.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  isOk: boolean;
                  ok: boolean;
                  hasX: boolean
                }
                class C implements I {
                  isOk: boolean = true;
                  ok: boolean = false;
                  hasX: boolean = true
                }
                export function f(): Object {
                  const i: I = new C();
                  i.ok = true;
                  i.isOk = false;
                  return [i.ok, i.isOk, i.hasX]
                }""")).hasToString("[true, false, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  name: string
                }
                interface B extends A {
                  Name: string;
                  setName(s: string): void
                }
                class C implements B {
                  name: string = "n";
                  Name: string = "N";
                  setName(s: string): void {
                    this.name = "set"+s
                  }
                }
                export function f(): Object {
                  const b: B = new C();
                  b.name = "x";
                  b.Name = "y";
                  const r = b.name+b.Name;
                  b.setName("q");
                  return r+b.name
                }""")).isEqualTo("xysetq");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAccessorNamesThatDifferInCase(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  x: int;
                }
                interface Y {
                  X: int;
                }
                interface Z extends X, Y {}
                function f() {
                  const p: Z = { x: 1, X: 2 };
                  return p.x * 10 + p.X;
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                interface Q {
                  X: int;
                }
                class C implements P, Q {
                  x = 1;
                  X = 2;
                }
                function g(p: P, q: Q) {
                  return p.x * 10 + q.X;
                }
                function f() {
                  let c = new C();
                  return g(c, c);
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                interface Q {
                  X: int;
                }
                interface R extends P, Q {}
                function f() {
                  let p: R = { x: 1, X: 2 };
                  p.X = 4;
                  return JSON.stringify(p);
                }""")).isEqualTo("{\"x\":1,\"X\":4}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  x: int;
                }
                interface Y {
                  X: int;
                }
                function f() {
                  const p: X & Y = { x: 1, X: 2 };
                  p.x = 5;
                  p.X = 6;
                  let a: X = p;
                  let b: Y = p;
                  return [a.x, b.X, JSON.stringify(p)].join();
                }""")).isEqualTo("5,6,{\"x\":5,\"X\":6}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAccessorsReplacedBySpread(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                function f() {
                  let a: P = { x: 2 };
                  let p: P = {
                    get x() {
                      return 5;
                    },
                    ...a
                  };
                  return p.x;
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                function f() {
                  let a: P = { x: 2 };
                  let p: P = {
                    get x() {
                      return 5;
                    },
                    ...a,
                  };
                  p.x = 9;
                  let q: P = {
                    ...a,
                    get x() {
                      return 6;
                    },
                  };
                  return [p.x, q.x, JSON.stringify([p, q])].join();
                }""")).isEqualTo("9,6,[{\"x\":9},{\"x\":6}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x?: number;
                  y: number;
                }
                function f() {
                  let a: { x?: number } = {};
                  let p: P = {
                    get x() {
                      return 5;
                    },
                    y: 1,
                    ...a,
                  };
                  let b: { x?: number } = { x: 3 };
                  let q: P = {
                    get x() {
                      return 5;
                    },
                    y: 1,
                    ...b,
                  };
                  return [p.x, q.x].join();
                }""")).isEqualTo("5,3");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdaptedCallsWithAdditionalArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: number): number;
                }
                class C {
                  m(): number {
                    return 7;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m(1);
                }""")).isEqualTo(7.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(x?: number): number;
                }
                class C {
                  m() {
                    return 4;
                  }
                }
                function f() {
                  let c: I = new C();
                  return c.m(2);
                }""")).isEqualTo(4.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: number): number;
                }
                class C {
                  m() {
                    return 7;
                  }
                }
                function f() {
                  let p: P = new C();
                  let q: P = { m: () => 8 };
                  return p.m(1) + q.m(2);
                }""")).isEqualTo(15.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(a: number, b: number, c: number): string;
                }
                class C {
                  m(a: number) {
                    return "a" + a;
                  }
                }
                function f() {
                  let n = 0;
                  let p: P = new C();
                  return p.m(++n, ++n, ++n) + n;
                }""")).isEqualTo("a13");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdaptedListsInBuiltInFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  length: number;
                }
                function f() {
                  let p: P = [1, 2];
                  return Array.isArray(p);
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  length: number;
                }
                function f() {
                  let p: P = [1, 2];
                  return Array.from(p).join();
                }""")).isEqualTo("1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  length: number;
                }
                function f() {
                  let p: P = "abc";
                  return typeof p;
                }""")).isEqualTo("string");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  length: number;
                }
                function f() {
                  let p: P = "";
                  return p ? 1 : 0;
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  length: number;
                }
                function f() {
                  let a = [1, 2];
                  let p: P = a;
                  let x: any = p;
                  return (x as Array<number>).length;
                }""")).isEqualTo(2);
        assertNotCompilable(jdkVersion, """
                interface P {
                  length: string;
                }
                function f() {
                  let p: P = "abc";
                  return p.length.toUpperCase();
                }""", "Type String cannot be converted to P");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  length: number;
                }
                function g(p: P) {
                  return p.length + typeof p + Array.isArray(p);
                }
                function f() {
                  return g("abc") + g([1, 2]) + g({ length: 9 });
                }""")).isEqualTo("3stringfalse2objecttrue9objectfalse");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  length: number;
                }
                function f() {
                  let p: P = [3, 4];
                  let s = 0;
                  for (const x of p as Array<number>) s += x;
                  let q: P = "héy";
                  return s + (q as string).toUpperCase() + JSON.stringify([p, q]) + `${p}`;
                }""")).isEqualTo("7HÉY[[3,4],\"héy\"]3,4");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdaptedMembersWithOtherInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                interface Q {
                  m(x: C): number;
                }
                class C {
                  x: number = 1;
                }
                class D {
                  m(x: P) {
                    return x.x;
                  }
                }
                function f() {
                  let a: Q = new D();
                  return a.m(new C());
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                interface Q {
                  p: P;
                }
                class C {
                  x: number = 1;
                }
                class D {
                  p: C = new C();
                }
                function f() {
                  let d = new D();
                  let a: Q = d;
                  let c = new C();
                  a.p = c;
                  return d.p === c;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                interface Q {
                  m(x: C): number;
                }
                class C {
                  x: number = 1;
                }
                class D implements Q {
                  m(x: P) {
                    return x.x;
                  }
                }
                function f() {
                  let a: Q = new D();
                  return a.m(new C());
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                interface Q {
                  m(): P;
                }
                class C {
                  x: number = 1;
                }
                class D implements Q {
                  m() {
                    return new C();
                  }
                }
                function f() {
                  let a: Q = new D();
                  return a.m().x;
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                interface Q {
                  get(): P;
                  set(p: P): void;
                  list: Array<P>;
                }
                class C {
                  x = 1;
                }
                class D {
                  c = new C();
                  list: Array<C> = [this.c];
                  get() {
                    return this.c;
                  }
                  set(p: C) {
                    this.c = p;
                  }
                }
                function f() {
                  let d = new D();
                  let q: Q = d;
                  let c = new C();
                  c.x = 9;
                  q.set(c);
                  q.get().x += 1;
                  return [d.c === c, c.x, q.get().x, q.list.length].join();
                }""")).isEqualTo("true,10,10,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface N {
                  v: number;
                  next: N | null;
                }
                class A {
                  v = 1;
                  next: A | null = null;
                }
                function sum(n: N | null): number {
                  let s = 0;
                  while (n) {
                    s += n.v;
                    n = n.next;
                  }
                  return s;
                }
                function f() {
                  let a = new A();
                  a.next = new A();
                  a.next.v = 5;
                  return sum(a);
                }""")).isEqualTo(6.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                interface Q {
                  m(x: C): number;
                  n(): P;
                }
                class C {
                  x = 1;
                }
                class D implements Q {
                  m(x: P) {
                    return x.x;
                  }
                  n() {
                    return new C();
                  }
                }
                class E extends D {
                  n() {
                    let c = new C();
                    c.x = 4;
                    return c;
                  }
                }
                function f() {
                  let q: Q = new E();
                  return q.m(new C()) + q.n().x;
                }""")).isEqualTo(5.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdaptedOverloads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m(x: int): int;
                  m(x: number): int;
                }
                class C {
                  m(x: int): int {
                    return 10;
                  }
                  m(x: number): int {
                    return 2;
                  }
                }
                function f() {
                  let c: A = new C();
                  return c.m(1) + c.m(1.5);
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int): string;
                  m(x: string): string;
                }
                class C {
                  m(x: int): string {
                    return "int";
                  }
                  m(x: string): string {
                    return "str";
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m(5) + p.m("a");
                }""")).isEqualTo("intstr");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: string): string;
                  m(x: number): string;
                  m(x: boolean): string;
                }
                class C {
                  m(x: any): string {
                    return typeof x + x;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m("a") + p.m(1.5) + p.m(true);
                }""")).isEqualTo("stringanumber1.5booleantrue");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdaptersForJavaInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Runnable } from "java.lang";
                interface I extends Runnable {
                  n: number;
                }
                class C {
                  n = 1;
                  run(): void {
                    this.n++;
                  }
                }
                function f() {
                  let p: I = new C();
                  p.run();
                  return p.n;
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Runnable } from "java.lang";
                interface I extends Runnable {
                  m(): int;
                }
                class C {
                  m() {
                    return 2;
                  }
                  run(): void {}
                }
                function f() {
                  let p: I = new C();
                  p.run();
                  return p.m();
                }""")).isEqualTo(2);
        assertNotCompilable(jdkVersion, """
                import { Runnable } from "java.lang";
                interface I extends Runnable {
                  n: number;
                }
                class C {
                  n = 1;
                }
                function f() {
                  let p: I = new C();
                  p.run();
                  return p.n;
                }""", "Type C cannot be converted to I, because it has no public member run that fits");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdaptersWithFunctionConstants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                  age: int;
                }
                const show = (user: User): String => user.name + user.age;
                function f() {
                  const users = [{ name: "a", age: 30 }, { name: "b", age: 20 }];
                  return users.map(show);
                }""")).hasToString("[a30, b20]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                }
                const isAdmin = (user: User): boolean => user.name === "root";
                function greet(user: User): String {
                  return "hi " + user.name;
                }
                function f() {
                  const user = { name: "a" };
                  return greet(user);
                }""")).isEqualTo("hi a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: String;
                }
                const length: (item: Named) => int = (item) => item.name.length;
                class Person {
                  constructor(readonly name: String) {}
                }
                function f() {
                  const people: Array<Named> = [new Person("abc")];
                  return people[0].name;
                }""")).isEqualTo("abc");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Tree {
                  value: int;
                  children: Array<Tree>;
                }
                const sum = (tree: Tree): int =>
                  tree.value + tree.children.reduce((total, child) => total + sum(child), 0);
                function f() {
                  return sum(JSON.parse('{"value":1,"children":[{"value":2,"children":[]}]}') as Tree);
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Event {
                  name: String;
                }
                const HANDLERS: Record<String, (event: Event) => String> = { text: (event) => event.name };
                function f() {
                  const event = { name: "open" };
                  return HANDLERS["text"](event);
                }""")).isEqualTo("open");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Point {
                  x: double;
                  y: double;
                }
                const distance = (a: Point, b: Point): double =>
                  (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y);
                function f() {
                  const start = { x: 0, y: 0 };
                  const end = { x: 3, y: 4 };
                  return distance(start, end);
                }""")).isEqualTo(25.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAssertedObjectLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface O {
                  a: number;
                  b: string
                }
                export function f(): string {
                  const o = {} as O;
                  o.a = 5;
                  o.b = "z";
                  return o.a+o.b
                }""")).isEqualTo("5z");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface O {
                  a: number
                }
                class C {
                  o: O = {} as O;
                  set(): number {
                    this.o.a = 1;
                    return this.o.a
                  }
                }
                export function f(): number {
                  return new C().set()
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface S {
                  name: string;
                  age: number
                }
                export function f(): Object {
                  const s = {} as S;
                  s.name = "n";
                  s.age = 1;
                  const t = {name: "q"} as S;
                  return [JSON.stringify(s), t.name, "age" in t]
                }""")).hasToString("[{\"name\":\"n\",\"age\":1}, q, false]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Acc {
                  sum: number;
                  max?: number
                }
                export function f(): Object {
                  const r = [3, 1, 2].reduce((a, x) => {
                    a.sum += x;
                    a.max = Math2(a.max, x);
                    return a
                  }, {sum: 0} as Acc);
                  return [r.sum, r.max]
                }
                function Math2(a: number|undefined, b: number): number {
                  return a === undefined || b>a?b: a
                }""")).hasToString("[6.0, 3.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCalculatedEnumMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  A, B, C
                }
                export function f(): string {
                  let r = "";
                  for (let d = D.A;d <= D.C;d++)r += d;
                  return r
                }""")).isEqualTo("012");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  A, B, C
                }
                export function f(): boolean {
                  let d: D = D.A;
                  d = d+1;
                  return d === D.B
                }""")).isEqualTo(true);
        assertNotCompilable(jdkVersion, """
                enum Flag {
                  Read = 1, Write = 2, Run = 4
                }
                export function f(): boolean {
                  const p: Flag = Flag.Read|Flag.Run;
                  return (p&Flag.Run) === Flag.Run
                }""", "Type int cannot be converted to Flag, because a combination of flags is no member of the enum");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  N, E, S, W
                }
                function turn(d: D): D {
                  return (d+1)%4
                }
                export function f(): Object {
                  let d = D.N;
                  const r: Array<string> = [];
                  for (let i = 0;i<5;i++) {
                    r.push(""+d);
                    d = turn(d)
                  }
                  return r.join()+(d === D.E)
                }""")).isEqualTo("0,1,2,3,0true");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  A, B, C
                }
                export function f(): Object {
                  let r = "";
                  for (let d = D.A;d <= D.C;d++)r += d+(d === D.B?"b": "");
                  let e: D = D.A;
                  e++;
                  e += 1;
                  return r+(e === D.C)+e
                }""")).isEqualTo("01b2true2");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum F {
                  R = 1, W = 2, X = 4
                }
                export function f(): Object {
                  let p: number = F.R|F.X;
                  p |= F.W;
                  p &= ~F.R;
                  const has = (f: F): boolean => (p&f) === f;
                  return [p, has(F.W), has(F.R)]
                }""")).hasToString("[6.0, true, false]");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum P {
                  R = 1, W = 2, X = 4
                }
                function has(p: number, q: P): boolean {
                  return (p&q) !== 0
                }
                export function f(): Object {
                  const p = P.R|P.X;
                  return [has(p, P.R), has(p, P.W), p, p&~P.R, P.W<<1]
                }""")).hasToString("[true, false, 5, 4, 4]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCallsOfMissingOptionalMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  m?(): number;
                }
                function f() {
                  let p: P = {};
                  return p.m!();
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("m is not a function");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  m?(x: int): int;
                }
                function f() {
                  let p: P = {};
                  let n = 0;
                  let r = p.m!(++n);
                  return n + ":" + (r ?? 99);
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("m is not a function");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(): string;
                }
                class C {
                  get m(): () => string {
                    this.n++;
                    return () => "ok";
                  }
                  n = 0;
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  let a = p.m!();
                  return a + ":" + c.n;
                }""")).isEqualTo("ok:1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(): number;
                  n?: number;
                  g?(x: int): int;
                }
                function f() {
                  let p: P = {};
                  let q: P = {
                    m() {
                      return 3;
                    },
                    g: (x) => x * 2,
                  };
                  return [
                    p.m?.() ?? "none",
                    q.m?.() ?? "none",
                    p.g?.(2) ?? "none",
                    q.g?.(2),
                    "m" in p,
                    "m" in q,
                    p.n ?? "u",
                  ].join();
                }""")).isEqualTo("none,3,none,4,false,true,u");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCastsFromInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Shape {
                  x: number
                }
                class Circle {
                  x: number = 1;
                  r: number = 2
                }
                function radius(s: Shape): number {
                  if (s instanceof Circle)return s.r;
                  return 0
                }
                export function f(): number {
                  return radius(new Circle())
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Shape {
                  x: number
                }
                class Circle {
                  x: number = 1;
                  r: number = 2
                }
                export function f(): number {
                  const s: Shape = new Circle();
                  return (s as Circle).r
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Base {
                  id: number = 1
                }
                interface HasId {
                  id: number
                }
                class User extends Base {
                  name: string = "u";
                  toJSON(): Object {
                    return {n: this.name}
                  }
                }
                export function f(): Object {
                  const u = new User();
                  const h: HasId = u;
                  return [JSON.stringify(u), JSON.stringify([h]), JSON.stringify({u}), (h as User).name]
                }""")).hasToString("[{\"n\":\"u\"}, [{\"n\":\"u\"}], {\"u\":{\"n\":\"u\"}}, u]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCastsToOtherInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x: number;
                }
                interface B extends A {
                  m(): string;
                }
                class C {
                  x = 1;
                  m() {
                    return "yes";
                  }
                }
                function f() {
                  let x: A = new C();
                  let y = x as B;
                  return y.m();
                }""")).isEqualTo("yes");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x: number;
                }
                interface B extends A {
                  m(): string;
                }
                function f() {
                  let o = { x: 1, m: () => "yes" };
                  let a: A = o;
                  return (a as B).m();
                }""")).isEqualTo("yes");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x: number;
                }
                interface B extends A {
                  m(): string;
                }
                class C {
                  x = 1;
                  m() {
                    return "yes" + this.x;
                  }
                }
                function f() {
                  let c = new C();
                  let a: A = c;
                  let b = a as B;
                  a.x = 5;
                  return b.m() + (b === (a as any)) + (a === (c as any));
                }""")).isEqualTo("yes5truetrue");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x: number;
                }
                class C {
                  x = 1;
                  y = "s";
                }
                function f() {
                  let a: A = new C();
                  let c = a as C;
                  c.x = 7;
                  return c.y + a.x;
                }""")).isEqualTo("s7");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCheckedWritablePropertyBridges(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface I {
                  x: double;
                }
                class A implements I {
                  x: int = 1;
                }
                function f() {
                  const b: I = new A();
                  b.x = 1.5;
                  return b.x;
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("without losing precision");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface Box<T> {
                  x: T;
                }
                class A implements Box<double> {
                  x: int = 1;
                }
                function f() {
                  const b: Box<double> = new A();
                  b.x = 1.5;
                  return b.x;
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("without losing precision");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                type Double = number;
                type P = { x: Double };
                class A implements P {
                  x = 1;
                }
                function f() {
                  const x: P = new A();
                  x.x = 1.5;
                  return x.x;
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("without losing precision");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: number;
                }
                class A implements I {
                  x: int = 1;
                }
                function f() {
                  const a: I = new A();
                  a.x = 2.0;
                  return a.x;
                }""")).isEqualTo(2.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testClassesForPropertiesOfObjectLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number
                }
                class A {
                  x: number = 1
                }
                export function f(): number {
                  const m: Record<string, P> = {
                    a: new A()
                  };
                  return m.a.x
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number
                }
                class A {
                  x: number = 1
                }
                type Q = {p: P};
                export function f(): number {
                  const q: Q = {p: new A()};
                  return q.p.x
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  p: {
                    x: number
                  }
                }
                interface B {
                  p: C
                }
                class C {
                  x: number = 4
                }
                export function f(): Object {
                  const b: B = {p: new C()};
                  const a: A = b;
                  return a.p.x/8
                }""")).isEqualTo(0.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComputedInterfaceInitializers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface State {
                  count: number;
                  name: string;
                }
                function update(s: State, key: string, value: any): State {
                  return { ...s, [key]: value };
                }
                function f() {
                  return update({ count: 1, name: "x" }, "count", 5).count / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface State {
                  count: number;
                  name: string;
                }
                const KEY = "name";
                function f() {
                  const s: State = { count: 1, name: "x" };
                  const t: State = { ...s, [KEY]: "zz" };
                  return t.name;
                }""")).isEqualTo("zz");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComputedMemberAccess(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  width: number;
                  height: number;
                }
                function set<K extends keyof Settings>(s: Settings, k: K, v: Settings[K]) {
                  s[k] = v;
                }
                function f() {
                  const s: Settings = { width: 5, height: 7 };
                  set(s, "width", 9);
                  return s.width / 2;
                }""")).isEqualTo(4.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Point {
                  x = 1.5;
                  y = 2.5;
                }
                function f() {
                  const p = new Point();
                  const r: Array<any> = [];
                  for (const k in p) r.push(k, p[k as keyof Point]);
                  return r;
                }""")).hasToString("[x, 1.5, y, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  width: number;
                }
                function f() {
                  const s: Settings = { width: 5 };
                  const key = "width";
                  const { [key]: w } = s;
                  return w / 2;
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantMemberNames(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Kind {
                  A = "a",
                  B = "b",
                }
                type Values = { [Kind.A]: number; [Kind.B]: string };
                function f() {
                  const v: Values = { [Kind.A]: 5, [Kind.B]: "q" };
                  return [v[Kind.A] / 2, v[Kind.B].length];
                }""")).hasToString("[2.5, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Kind {
                  A = "a",
                }
                interface Values {
                  [Kind.A]: number;
                }
                function f() {
                  const v: Values = { [Kind.A]: 7 };
                  return v.a / 2;
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                const NAME = "title";
                class Page {
                  [NAME] = "z";
                }
                function f() {
                  return new Page().title;
                }""")).isEqualTo("z");
        Assertions.assertThat(run(jdkVersion, "$", """
                const KEY = "value";
                interface Row { [KEY]: number; }
                type Data = { [KEY]: number };
                class Calc { [KEY](x: number) { return x / 2; } }
                function f() {
                  const x: Row = { [KEY]: 5 };
                  const y: Data = { [KEY]: 7 };
                  return [x.value / 2, y.value / 2, new Calc().value(9)];
                }""")).hasToString("[2.5, 3.5, 4.5]");
    }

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
    public void testDefaultOverloadsWithDifferentResults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const out: Array<string> = [];
                interface Logger {
                  log(m: string, level?: any): void;
                }
                class Console implements Logger {
                  log(m: string, level: any = "info") {
                    return out.push(level + ": " + m);
                  }
                }
                function f() {
                  const l: Logger = new Console();
                  l.log("a");
                  l.log("b", "warn");
                  return out;
                }""")).hasToString("[info: a, warn: b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  g(a?: string | null): any;
                }
                class C implements I {
                  g(a: string | null = "d") {
                    return a + "!";
                  }
                }
                function f() {
                  const i: I = new C();
                  return [i.g(), i.g(null)];
                }""")).hasToString("[d!, null!]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultValuesOfOptionalParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  add(x: number, y?: number): number
                }
                class A {
                  add(x: number, y: number = 2): number {
                    return x+y
                  }
                }
                export function f(): number {
                  const p: P = new A();
                  return p.add(1)
                }""")).isEqualTo(3.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultValuesThroughInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(x?: number, s?: string): string
                }
                class C implements I {
                  m(x: number = 3, s: string = "d"): string {
                    return x+s
                  }
                }
                export function f(): Object {
                  const i: I = new C();
                  return i.m()
                }""")).isEqualTo("3d");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(x?: number, s?: string): string
                }
                class C implements I {
                  m(x: number = 3, s: string = "d"): string {
                    return x+s
                  }
                }
                export function f(): Object {
                  const i: I = new C();
                  const o: {n?: number} = {};
                  return i.m(o.n)
                }""")).isEqualTo("3d");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(x?: string, s?: string): string
                }
                class C implements I {
                  m(x: string = "x", s: string = "d"): string {
                    return x+s
                  }
                }
                export function f(): Object {
                  const i: I = new C();
                  const o: {n?: string} = {};
                  return i.m()+i.m(o.n)+i.m("1")+i.m(o.n, "q")+i.m("a", undefined)
                }""")).isEqualTo("xdxd1dxqad");
        Assertions.assertThat(run(jdkVersion, "$", """
                class B {
                  m(x?: number): number {
                    return x ?? 0
                  }
                }
                class C extends B {
                  m(x: number = 3): number {
                    return x
                  }
                }
                export function f(): Object {
                  const i: B = new C();
                  const o: {n?: number} = {};
                  return [i.m(), i.m(o.n), i.m(1)]
                }""")).hasToString("[3.0, 3.0, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(x?: number, s?: string): string
                }
                class C implements I {
                  m(x: number = 3, s: string = "d"): string {
                    return x+s
                  }
                }
                export function f(): Object {
                  const i: I = new C();
                  const o: {n?: number} = {};
                  return [i.m(), i.m(o.n), i.m(1), i.m(o.n, "q"), i.m(2, undefined)]
                }""")).hasToString("[3d, 3d, 1d, 3q, 2d]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(x?: number, s?: string): string
                }
                class C {
                  m(x: number = 3, s: string = "d"): string {
                    return x+s
                  }
                }
                export function f(): Object {
                  const i: I = new C();
                  const o: {n?: number} = {};
                  return [i.m(), i.m(o.n), i.m(1), i.m(o.n, "q"), i.m(2, undefined)]
                }""")).hasToString("[3d, 3d, 1d, 3q, 2d]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Handler {
                  (x: number): number
                }
                function twice(h: Handler): Handler {
                  return x => h(h(x))
                }
                export function f(): Object {
                  return [twice(x => x/2)(3), twice(twice(x => x+1.5))(0)]
                }""")).hasToString("[0.75, 6.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeletionOfNamedInterfaceProperties(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface Settings {
                  size: int;
                  depth?: int;
                }
                function f() {
                  const settings: Settings = { size: 1, depth: 2 };
                  delete settings.depth;
                  return ["depth" in settings, JSON.stringify(settings)];
                }""",
                "The members of settings cannot be deleted");
        assertNotCompilable(jdkVersion, """
                interface Settings {
                  size: int;
                  depth?: int;
                }
                function f() {
                  const settings: Settings & Record<string, int> = { size: 1, depth: 2 };
                  delete settings.depth;
                  return ["depth" in settings, JSON.stringify(settings)];
                }""",
                "Cannot delete interface property depth");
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
    public void testEnumMemberConversion(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "abc",
                  B = "",
                }
                function f() {
                  return E.A.toString();
                }""")).isEqualTo("abc");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 2,
                }
                function f() {
                  return E.A.toString();
                }""")).isEqualTo("1");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "abc",
                  B = "",
                }
                function f() {
                  let s = "";
                  for (let k in E.A) s += k;
                  return s;
                }""")).isEqualTo("012");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "length",
                }
                function f() {
                  let x: any = [1, 2];
                  let k: any = E.A;
                  return x[k];
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "length",
                }
                function f() {
                  let x: any = [1, 2];
                  x[E.A] = 1;
                  return JSON.stringify(x);
                }""")).isEqualTo("[1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "abc",
                }
                interface L {
                  length: int;
                }
                function f() {
                  let x: L = E.A;
                  return x.length;
                }""")).isEqualTo(3);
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
    public void testEnumMembersAsStrings(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "a",
                  B = "b"
                }
                function f() {
                  let a = E.A;
                  return a[0];
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "a",
                  B = "b"
                }
                function f() {
                  let a: any = E.A;
                  return a.length;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "a",
                  B = "b"
                }
                function f() {
                  let a = E.A;
                  return Array.from(a).join();
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "ab",
                  B = "b",
                }
                function f() {
                  let e = E.A;
                  let r = "";
                  for (const c of E.A) r += c.toUpperCase() + ".";
                  return [...E.A].join("-") + [...e, ...E.B, "x"].length + r;
                }""")).isEqualTo("a-b4A.B.");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "ab",
                  B = "b",
                }
                function f() {
                  let e: E = E.A;
                  let [x, y] = e;
                  const [z, ...w] = E.A;
                  return x + y + z + w.length + y.toUpperCase();
                }""")).isEqualTo("aba1B");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "ab",
                  B = "b",
                }
                function g(...a: string[]) {
                  return a.length;
                }
                function f() {
                  return Array.from(E.A).join("-") + Array.of(E.A).length + g(E.A, E.B);
                }""")).isEqualTo("a-b12");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "ab",
                  B = "b",
                }
                function f() {
                  let s: Array<string> = ["q"];
                  s.push(E.B);
                  let t: Array<string> = [...E.A, E.B];
                  return s.join() + t.join() + t[0].toUpperCase();
                }""")).isEqualTo("q,ba,b,bA");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "a",
                  B = "b",
                }
                function g(x: any) {
                  return [typeof x, x.length, x[0], x < "b", x + 1, x === "a", x == E.A].join();
                }
                function f() {
                  return g(E.A) + g(E.B) + [...E.A] + E.B.charCodeAt(0);
                }""")).isEqualTo("string,1,a,true,a1,true,truestring,1,b,false,b1,false,falsea98");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "ab",
                  B = "b",
                }
                function f() {
                  let e: E | null = E.B;
                  let r = "";
                  for (const c of e!) r += c;
                  for (const [i, c] of [...E.A].entries()) r += i + c;
                  return r;
                }""")).isEqualTo("b0a1b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMembersAsTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Kind {
                  Circle, Square
                }
                interface Circle {
                  kind: Kind.Circle;
                  r: number
                }
                interface Square {
                  kind: Kind.Square;
                  s: number
                }
                function area(x: Circle|Square): number {
                  return x.kind === Kind.Circle?x.r*2: x.s*x.s
                }
                export function f(): Object {
                  return [area({kind: Kind.Circle, r: 3}), area({kind: Kind.Square, s: 3})]
                }""")).hasToString("[6.0, 9.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1, B = 2
                }
                type OnlyA = E.A;
                function g(x: OnlyA): int {
                  return x+0
                }
                export function f(): int {
                  return g(E.A)
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum L {
                  Low = "low", High = "high"
                }
                type M = {l: L.Low, v: number}| {
                  l: L.High, v: string
                };
                function g(m: M): string {
                  return m.l === L.Low?""+m.v/2: m.v.toUpperCase()
                }
                export function f(): Object {
                  return g({l: L.Low, v: 1})+g({l: L.High, v: "x"})+L.Low.toUpperCase()+L.High.length
                }""")).isEqualTo("0.5XLOW4");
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
    public void testEnumMembersInConditions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 0,
                  B = 1
                }
                function f() {
                  return E.A ? "yes" : "no";
                }""")).isEqualTo("no");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "",
                  B = "b"
                }
                function f() {
                  return E.A ? "yes" : "no";
                }""")).isEqualTo("no");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 0,
                  B = 1
                }
                type T = { k: E.A; a: number } | { k: E.B; b: string };
                function g(x: T) {
                  if (x.k) return x.b.toUpperCase();
                  return x.a / 2;
                }
                function f() {
                  return g({ k: E.A, a: 5 });
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 0,
                  B = 1,
                }
                function f() {
                  let e = E.A;
                  let l = [E.A, E.B];
                  let o = { k: E.A };
                  return [
                    e ? 1 : 2,
                    !e,
                    e || "or",
                    e && "and",
                    e ?? "nn",
                    l.filter((x) => x).length,
                    o.k ? 1 : 0,
                    !!E.B,
                  ].join();
                }""")).isEqualTo("2,true,or,0,0,1,0,true");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMembersInOperators(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "a",
                  B = "b"
                }
                function f() {
                  let a = E.A;
                  return a < E.B;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 2
                }
                function f() {
                  let a: any = E.A;
                  return a < E.B;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 2
                }
                function f() {
                  let a: any = E.A;
                  return a * 2;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 2
                }
                function f() {
                  let a: any = E.A;
                  return ++a;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 2,
                }
                function f() {
                  let a: any = E.A;
                  let b: any = E.B;
                  let r = [a < b, a + b, a * b, -a, ~a, a << b, b ** 2, a == 1, a === 1, typeof a];
                  a++;
                  b -= 1;
                  return r.join() + a + b;
                }""")).isEqualTo("true,3,2,-1,-2,4,4,true,true,number21");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMembersWithSameValue(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 1
                }
                function f() {
                  return E.A === E.B;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 1
                }
                function f() {
                  return [E.A].includes(E.B);
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 1
                }
                function g(x: E) {
                  switch (x) {
                    case E.A:
                      return 1;
                    default:
                      return 2;
                  }
                }
                function f() {
                  return g(E.B);
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 1,
                  C = 2,
                }
                enum S {
                  X = "x",
                  Y = "x",
                  Z = "z",
                }
                function g(e: E, s: S) {
                  let r = "";
                  switch (e) {
                    case E.B:
                      r += "b";
                      break;
                    case E.C:
                      r += "c";
                  }
                  switch (s) {
                    case S.Y:
                      r += "y";
                      break;
                    default:
                      r += "d";
                  }
                  return r;
                }
                function f() {
                  return g(E.A, S.X) + g(E.C, S.Z) + (E.A === E.B) + [E.A].indexOf(E.B);
                }""")).isEqualTo("bycdtrue0");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEqualityThroughStructuralViews(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Equatable {
                  equals(other: any): boolean;
                }
                class Money {
                  constructor(readonly cents: int) {}
                  equals(other: any): boolean {
                    return other instanceof Money && other.cents === this.cents;
                  }
                }
                function same(a: Equatable, b: Equatable): boolean {
                  return a.equals(b);
                }
                function f() {
                  return [same(new Money(1), new Money(1)), same(new Money(1), new Money(2))];
                }""")).isEqualTo(List.of(true, false));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Equatable<T> {
                  equals(other: T): boolean;
                }
                class Version {
                  constructor(readonly major: int) {}
                  equals(other: Version): boolean {
                    return other.major === this.major;
                  }
                }
                function has<T extends Equatable<T>>(list: Array<T>, item: T): boolean {
                  return list.some((entry) => entry.equals(item));
                }
                function f() {
                  return [
                    has([new Version(1), new Version(2)], new Version(2)),
                    has([new Version(1)], new Version(3)),
                  ];
                }""")).isEqualTo(List.of(true, false));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEscapedMethodsOnSeparateInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  notify(): int;
                }
                interface Q {
                  notify$(): int;
                }
                class C implements P, Q {
                  notify() {
                    return 1;
                  }
                  notify$() {
                    return 2;
                  }
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  let q: Q = c;
                  return p.notify() * 10 + q.notify$();
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  notify(): int;
                }
                class C implements P {
                  notify() {
                    return 1;
                  }
                }
                class D extends C {
                  notify$() {
                    return 2;
                  }
                }
                function f() {
                  let c = new D();
                  let p: P = c;
                  return p.notify() * 10 + c.notify$();
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  toString(x?: string): string;
                }
                function f() {
                  let a: A = {
                    toString(x: string = "y") {
                      return x;
                    },
                  };
                  return a.toString();
                }""")).isEqualTo("y");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  hashCode(x?: int): int;
                }
                function f() {
                  let a: A = {
                    hashCode(x: int = 5) {
                      return x;
                    },
                  };
                  return a.hashCode();
                }""")).isEqualTo(5);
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
    public void testFunctionsAsMembers(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface I {
                  m(): int;
                }
                class C {
                  m = 7;
                }
                function f() {
                  let p: I = new C();
                  return p.m();
                }""", "Type C cannot be converted to I, because it has no public member m that fits");
        assertNotCompilable(jdkVersion, """
                interface I {
                  m(): int;
                }
                function f() {
                  let a = { m: 7 };
                  let p: I = a;
                  return p.m();
                }""", "The object cannot be converted to I, because the type Number of its member m does not fit");
        assertNotCompilable(jdkVersion, """
                interface I {
                  n: number;
                }
                function f() {
                  let a = { n: "no" };
                  let p: I = a;
                  return p.n;
                }""", "The object cannot be converted to I, because the type String of its member n does not fit");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericFunctionsWithInterfaceBounds(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: string
                }
                function nameOf<T extends Named>(x: T): string {
                  return x.name
                }
                export function f(): string {
                  return nameOf({name: "Ada", age: 36})
                }""")).isEqualTo("Ada");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: string
                }
                function find<T extends Named>(l: Array<T>, n: string): T|undefined {
                  return l.find(x => x.name === n)
                }
                class User {
                  constructor(public name: string, public n: number) {}
                }
                export function f(): number {
                  return find([new User("a", 1), new User("b", 2)], "b")!.n
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: number
                }
                function index<T extends HasId>(l: Array<T>): Record<number, T> {
                  const r: Record<number, T> = {};
                  for (const x of l)r[x.id] = x;
                  return r
                }
                export function f(): string {
                  return index([{id: 1, n: "a"}, {id: 2, n: "b"}])[2].n
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: string
                }
                class Box<T extends Named> {
                  constructor(public v: T) {}
                  name(): string {
                    return this.v.name
                  }
                }
                class User {
                  constructor(public name: string) {}
                }
                export function f(): string {
                  return new Box(new User("a")).name()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: string
                }
                class Dog {
                  name: string = "rex";
                  bark(): string {
                    return "wuf"
                  }
                }
                function all<T extends Named>(l: Array<T>): Array<T> {
                  return l.filter(x => x.name.length>0)
                }
                export function f(): Object {
                  const r = all([new Dog()]);
                  return r[0].bark()+r.length
                }""")).isEqualTo("wuf1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: string
                }
                class Repo<T extends Named> {
                  private items: Array<T> = [];
                  add(x: T): this {
                    this.items.push(x);
                    return this
                  }
                  find(n: string): T|undefined {
                    return this.items.find(i => i.name === n)
                  }
                  names(): string {
                    return this.items.map(i => i.name).join()
                  }
                }
                class U {
                  constructor(public name: string, public age: number) {}
                }
                export function f(): Object {
                  const r = new Repo<U>().add(new U("a", 3)).add(new U("b", 5));
                  return r.find("b")!.age/2+r.names()+(r.find("z") === undefined)
                }""")).isEqualTo("2.5a,btrue");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Eq<T> {
                  equals(o: T): boolean
                }
                class Pt implements Eq<Pt> {
                  constructor(public x: number) {}
                  equals(o: Pt): boolean {
                    return this.x === o.x
                  }
                }
                function idx<T extends Eq<T>>(l: Array<T>, x: T): number {
                  for (let i = 0;i<l.length;i++)if (l[i].equals(x))return i;
                  return -1
                }
                export function f(): Object {
                  return [idx([new Pt(1), new Pt(2)], new Pt(2)), idx([new Pt(1)], new Pt(3))]
                }""")).hasToString("[1.0, -1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  id: string
                }
                const reg: Record<string, X> = {};
                class R<T extends X> {
                  private m: Record<string, T> = {};
                  put(x: T): T {
                    this.m[x.id] = x;
                    reg[x.id] = x;
                    return x
                  }
                  get(i: string): T {
                    return this.m[i]
                  }
                }
                export function f(): Object {
                  const r = new R< {
                    id: string, n: number
                  }
                  >();
                  r.put({id: "a", n: 3});
                  const u = r.put({id: "b", n: 1});
                  return [r.get("a").n/2, u.n/2, reg["a"].id.toUpperCase()]
                }""")).hasToString("[1.5, 0.5, A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  id: number
                }
                function mx<T extends X>(l: Array<T>, g: (x: T) => number): T {
                  let m = l[0];
                  for (const x of l)if (g(x)>g(m))m = x;
                  return m
                }
                class U implements X {
                  constructor(public id: number, public w: number) {}
                }
                export function f(): Object {
                  const u = mx([new U(1, 5), new U(2, 3)], x => x.w);
                  const o = mx([{id: 1, q: "a"}, {id: 9, q: "b"}], x => x.id);
                  return [u.id, u.w/2, o.q.toUpperCase()]
                }""")).hasToString("[1.0, 2.5, B]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGettersForProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Sized {
                  size: number
                }
                class Bag implements Sized {
                  get size(): number {
                    return 3
                  }
                }
                export function f(): number {
                  const s: Sized = new Bag();
                  return s.size
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Sized {
                  size: number
                }
                function size(s: Sized): number {
                  return s.size
                }
                export function f(): number {
                  return size({get size() {
                    return 3
                  }})
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Sized {
                  abstract size: number;
                  twice(): number {
                    return this.size*2
                  }
                }
                class Bag extends Sized {
                  get size(): number {
                    return 3
                  }
                }
                export function f(): number {
                  return new Bag().twice()
                }""")).isEqualTo(6.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Sized {
                  size: number
                }
                class Bag {
                  private l: Array<string> = ["a"];
                  get size(): number {
                    return this.l.length
                  }
                  add(s: string): void {
                    this.l.push(s)
                  }
                }
                function twice(s: Sized): number {
                  return s.size*2
                }
                export function f(): Object {
                  const b = new Bag();
                  b.add("q");
                  return twice(b)+twice({size: 4})
                }""")).isEqualTo(12.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Bag {
                  get size(): number {
                    return 3
                  }
                }
                interface Sized {
                  size: number
                }
                export function f(): Object {
                  const s: Sized = new Bag();
                  try {
                    s.size = 5;
                    return "no"
                  } catch (e) {
                    return e instanceof TypeError
                  }
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGettersOfSpreadObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: number;
                  b: number;
                }
                function f() {
                  let n = 0;
                  let a: P = {
                    get b() {
                      return ++n;
                    },
                    get a() {
                      return ++n;
                    }
                  };
                  let p: P = { ...a };
                  return p.a * 10 + p.b;
                }""")).isEqualTo(21.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                interface Q {
                  x: number;
                }
                function f() {
                  let n = 0;
                  let a: P = {
                    get x() {
                      return ++n;
                    }
                  };
                  let p: P & Q = { ...a };
                  return n;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class C {
                  z = 1;
                  x = 4;
                }
                let n = 0;
                function s() {
                  n++;
                  return new C();
                }
                function f() {
                  let p: P = { ...s(), ...s(), x: 2 };
                  let q: P = { x: 1, ...s() };
                  return n + ":" + q.x + JSON.stringify(q);
                }""")).isEqualTo("3:4{\"x\":4,\"z\":1}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIncompatibleDefaultParameterImplementations(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface Store {
                  put(key: String): String;
                }
                class Memory implements Store {
                  put(slot: int = 0): String {
                    return `slot ${slot}`;
                  }
                }
                function f() {
                  const s: Store = new Memory();
                  return s.put("a");
                }""",
                "Class Memory is not abstract and does not implement put(String): String of Store");
        assertNotCompilable(jdkVersion, """
                abstract class Task {
                  abstract run(name: String): String;
                }
                class Copy extends Task {
                  run(count: int = 1): String {
                    return `copy ${count}`;
                  }
                }
                function f() {
                  const t: Task = new Copy();
                  return t.run("a");
                }""",
                "Class Copy is not abstract and does not implement run(String): String of Task");
        assertNotCompilable(jdkVersion, """
                interface Store {
                  put(key: String): String;
                }
                class Memory {
                  put(slot: int = 0): String {
                    return `slot ${slot}`;
                  }
                }
                function f() {
                  const s: Store = new Memory();
                  return s.put("a");
                }""",
                "Type Memory cannot be converted to Store");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIndexedInterfaceDeletion(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                interface P {
                  a: int;
                  [k: string]: any;
                }
                function f() {
                  let p: P = { a: 1 };
                  delete p.a;
                  return "a" in p;
                }""");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: any;
                }
                function f() {
                  let p: P = { a: 1 };
                  let x: any = p;
                  delete x.a;
                  return p.a;
                }""")).isInstanceOf(JsTypeError.class);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: any;
                }
                function f() {
                  let p: P = { a: 1 };
                  let k = "a";
                  delete p[k];
                  return "a" in p;
                }""")).isInstanceOf(JsTypeError.class);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIndexedInterfaceMembers(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                interface P {
                  a: int;
                  [k: string]: any;
                }
                function f() {
                  let p: P = {};
                  return p.a;
                }""");
        assertNotCompilable(jdkVersion, """
                interface P {
                  a: int;
                  [k: string]: any;
                  m(): int;
                }
                function f() {
                  let p: P = { a: 1 };
                  return p.m();
                }""");
        assertNotCompilable(jdkVersion, """
                interface P {
                  a: int;
                  [k: string]: number;
                }
                function f() {
                  let p: P = { a: 1, b: "bad" };
                  return p.b / 2;
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: number;
                }
                function f() {
                  let p: P = { a: 1, b: 5 };
                  let v: any = p;
                  return v.b / 2;
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                interface P {
                  a: int;
                  [k: string]: any;
                }
                function f() {
                  let p = { b: 2 } satisfies P;
                  return JSON.stringify(p);
                }""");
        assertNotCompilable(jdkVersion, """
                interface P {
                  [k: string]: number;
                }
                function f() {
                  let p = { b: "bad" } satisfies P;
                  return p.b;
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: number;
                }
                function f() {
                  let p = { a: 1, b: 5 } satisfies P;
                  return p.b / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P<T> {
                  a: int;
                  [k: string]: T;
                }
                function f() {
                  let k = "b";
                  let rest = { c: 5 };
                  let p: P<number> = { a: 1, [k]: 5, ...rest };
                  let v: any = p;
                  let sum = v.b / 2 + v.c / 2;
                  delete p.b;
                  return ("b" in p) ? 0 : sum;
                }""")).isEqualTo(5.0D);
        assertNotCompilable(jdkVersion, """
                interface P {
                  a: int;
                  [k: string]: number;
                }
                function f() {
                  let extra = { b: "bad" };
                  let p = { a: 1, ...extra } satisfies P;
                  return p.a;
                }""", "does not satisfy");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIndexedInterfaceMethodsAndAccessors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: any;
                  m(): int;
                }
                function f() {
                  let p: P = {
                    a: 1,
                    m() {
                      return this.a;
                    },
                  };
                  return p.m();
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: any;
                  m(): int;
                }
                function f() {
                  let p: P = {
                    a: 1,
                    m() {
                      return this.a;
                    },
                  };
                  let q: P = { ...p, a: 2 };
                  return q.m();
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: any;
                }
                function f() {
                  let p: P = {
                    get a() {
                      return 5;
                    },
                  };
                  return p.a;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  [k: string]: number;
                }
                function f() {
                  let p: P = {
                    a: 1,
                    get b() {
                      return this.a;
                    },
                  };
                  return p.b;
                }""")).isEqualTo(1.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedFinalAccessors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Thread } from "java.lang";
                interface P {
                  name: string;
                }
                class C extends Thread implements P {
                  name: string = "X";
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  p.name = "Y";
                  return c.name + " " + p.name;
                }""")).isEqualTo("Y Y");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                import { Thread } from "java.lang";
                interface P {
                  name: string;
                }
                class C extends Thread implements P {
                  readonly name: string = "X";
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  p.name = "Y";
                  return c.name + " " + p.name;
                }""")).isInstanceOf(JsTypeError.class);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedObjectMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Printable {
                  id: int;
                  toString(): String;
                }
                class Item implements Printable {
                  id: int = 1;
                }
                function f() {
                  const item: Printable = new Item();
                  return item.id;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Printable {
                  id: int;
                  toString(): String;
                }
                function show(item: Printable): String {
                  return item.toString();
                }
                function f() {
                  return show({ id: 1 });
                }""")).isEqualTo("[object Object]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Printable {
                  id: int;
                  toString?(): String;
                }
                function f() {
                  const item: Printable = { id: 1 };
                  return "item " + item;
                }""")).isEqualTo("item [object Object]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedOptionalProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Box<T> { x?: T }
                interface TextBox extends Box<string> { x?: string }
                class Empty implements TextBox {}
                function f() {
                  const text: TextBox = new Empty();
                  const box: Box<string> = text;
                  const missing = box.x === undefined && !("x" in text);
                  box.x = "a";
                  const first = text.x;
                  const present = "x" in text;
                  text.x = "b";
                  return [missing, first, box.x, present];
                }""")).hasToString("[true, a, b, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Box<T> { x?: T }
                interface TextBox extends Box<string> { x?: string }
                class Empty implements Box<string>, TextBox {}
                function f() {
                  const text: TextBox = new Empty();
                  const box: Box<string> = text;
                  box.x = "ok";
                  return text.x;
                }""")).isEqualTo("ok");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Base { x?: any }
                interface Derived extends Base { x?: string }
                function f() {
                  const d: Derived = {};
                  const b: Base = d;
                  b.x = "ok";
                  return d.x;
                }""")).isEqualTo("ok");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Box<T> { x?: T }
                interface Task extends Box<int> { (): int; x?: int }
                function f() {
                  const task: Task = () => 1;
                  const box: Box<int> = task;
                  box.x = 2;
                  return task() + (task.x ?? 0);
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceBounds(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Ent {
                  id: number;
                }
                interface User extends Ent {
                  name: string;
                }
                function same<T extends Ent>(x: T): T {
                  return x;
                }
                function f() {
                  const u: User = { id: 1, name: "a" };
                  return same(u).name;
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Ent {
                  id: number;
                }
                interface User extends Ent {
                  name: string;
                }
                class Repo<T extends Ent> {
                  rows: Array<T> = [];
                  find(id: number): T | undefined {
                    return this.rows.find((r) => r.id === id);
                  }
                }
                function f() {
                  const r = new Repo<User>();
                  r.rows.push({ id: 1, name: "a" });
                  return r.find(1)?.name;
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Ent {
                  id: number;
                }
                interface User extends Ent {
                  name: string;
                }
                function isUser(e: Ent): e is User {
                  return "name" in e;
                }
                function f() {
                  const xs: Array<Ent> = [{ id: 1, name: "a" } as User, { id: 2 }];
                  return xs.map((x) => isUser(x) ? x.name : "#" + x.id);
                }""")).hasToString("[a, #2]");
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
    public void testInterfacesWithLength(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasLength {
                  length: int
                }
                function n(x: HasLength): int {
                  return x.length
                }
                export function f(): int {
                  return n("abc")+n([1, 2])
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasLength {
                  length: number
                }
                function longest<T extends HasLength>(x: T, y: T): T {
                  return x.length >= y.length?x: y
                }
                export function f(): string {
                  return longest("abc", "de")
                }""")).isEqualTo("abc");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasLen {
                  length: number
                }
                function total(...xs: Array<HasLen>): number {
                  let s = 0;
                  for (const x of xs)s += x.length;
                  return s
                }
                export function f(): Object {
                  return total("abc", [1, 2], {length: 10})
                }""")).isEqualTo(15.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasLen {
                  length: number
                }
                function longest<T extends HasLen>(a: T, b: T): T {
                  return a.length >= b.length?a: b
                }
                export function f(): Object {
                  return [longest("abc", "de").toUpperCase(), longest([1, 2], [3])[0], longest({length: 5, k: "q"}, {length: 3, k: "z"}).k]
                }""")).hasToString("[ABC, 1, q]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLiteralOverloadsOfInterfaceMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Row {
                  get(key: "id"): int;
                  get(key: "name"): String;
                }
                class Data implements Row {
                  get(key: "id"): int;
                  get(key: "name"): String;
                  get(key: String): any {
                    return key === "id" ? 1 : "n";
                  }
                }
                function f() {
                  const data = new Data();
                  const row: Row = data;
                  return [data.get("name").toUpperCase(), row.get("id") + 1, row.get("name").toUpperCase()];
                }""")).isEqualTo(List.of("N", 2, "N"));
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
    public void testMethodsAsPropertiesOfInterfaces(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                interface C {
                  n: number;
                  inc(): void
                }
                function make(): C {
                  return {n() {}, inc() {}
                  }
                }
                export function f(): Object {
                  return make().n
                }""", "Type function cannot be converted to double");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  f: () => number
                }
                class B {
                  v: number = 2;
                  f(): number {
                    return this.v
                  }
                }
                export function f(): Object {
                  const a: A = new B();
                  return a.f()/4
                }""")).isEqualTo(0.5D);
        assertNotCompilable(jdkVersion, """
                interface Cmp {
                  compare(a: number, b: number): number
                }
                export function f(): Object {
                  const c: Cmp = {compare: (a, b) => b-a};
                  return [3, 1, 2].sort((x, y) => c.compare(x, y)).join()+[1, 2].sort(c.compare).join()
                }""", "Cannot resolve the member expression: c.compare");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMethodsOfCopiedObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  m(): number;
                }
                function f() {
                  let a: P = {
                    x: 1,
                    m() {
                      return this.x;
                    }
                  };
                  let p: P = { ...a, x: 2 };
                  return p.m();
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: number;
                  b: number;
                  m(): number;
                }
                function f() {
                  let a: P = {
                    a: 1,
                    b: 2,
                    m() {
                      return this.a * 10 + this.b;
                    },
                  };
                  let p: P = { ...a, b: 7 };
                  let q: P = { ...p, a: 5 };
                  p.a = 3;
                  return [a.m(), p.m(), q.m()].join();
                }""")).isEqualTo("12,37,57");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  n: number;
                  inc(): P;
                }
                function f() {
                  let a: P = {
                    n: 1,
                    inc() {
                      this.n++;
                      return this;
                    },
                  };
                  let b: P = { ...a };
                  b.inc().inc();
                  return [a.n, b.n, b.inc() === b].join();
                }""")).isEqualTo("1,3,true");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  g(): number;
                }
                function f() {
                  let k = 5;
                  let a: P = { x: 1, g: () => k };
                  let b: P = { ...a, x: 2 };
                  k = 6;
                  return a.g() + b.g() + b.x;
                }""")).isEqualTo(14.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  m(): number;
                }
                interface Q {
                  x: number;
                  m(): number;
                  z: string;
                }
                function f() {
                  let a: P = {
                    x: 1,
                    m() {
                      return this.x * 2;
                    },
                  };
                  let q: Q = { ...a, x: 4, z: "z" };
                  return q.m() + a.m() + q.z;
                }""")).isEqualTo("10z");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMethodsWithOwnClassAsResult(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number
                }
                interface Q {
                  p: P
                }
                class A {
                  x: number = 3
                }
                class B {
                  p: A = new A()
                }
                export function f(): number {
                  const q: Q = new B();
                  return q.p.x
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Chain {
                  add(x: number): Chain
                }
                class Sum {
                  n: number = 0;
                  add(x: number): Sum {
                    this.n += x;
                    return this
                  }
                }
                export function f(): number {
                  const s = new Sum();
                  const c: Chain = s;
                  c.add(1).add(2);
                  return s.n
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Chain {
                  add(n: number): Chain;
                  done(): number
                }
                class Impl {
                  private t: number = 0;
                  add(n: number): Impl {
                    this.t += n;
                    return this
                  }
                  done(): number {
                    return this.t
                  }
                }
                function go(c: Chain): number {
                  return c.add(1).add(2.5).done()
                }
                export function f(): Object {
                  return go(new Impl())
                }""")).isEqualTo(3.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMethodsWithResultOfAnyType(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Store<T> {
                  get(): T
                }
                export function f(): Object {
                  const s: Store<number> = {
                    get: () => 5
                  };
                  return s.get()
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Store<T> {
                  get(): T;
                  set(v: T): void
                }
                function create<T>(v: T): Store<T> {
                  let s = v;
                  return {get: () => s, set: x => {
                    s = x
                  }
                  }
                }
                export function f(): Object {
                  const s = create<number>(1);
                  s.set(1.5);
                  return s.get()
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Factory {
                  make(): any
                }
                export function f(): Object {
                  const m: Factory = {make() {
                    return "a"
                  }
                  };
                  return m.make()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Store<T> {
                  get(): T
                }
                class S implements Store<string> {
                  get = (): string => "a"
                }
                export function f(): Object {
                  const s: Store<string> = new S();
                  return s.get()
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMissingOptionalMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Plugin {
                  size?(): number
                }
                export function f(): Object {
                  const p: Plugin = {};
                  return p.size?.() ?? "none"
                }""")).isEqualTo("none");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Plugin {
                  ready?(): boolean
                }
                export function f(): Object {
                  const p: Plugin = {};
                  return p.ready?.()
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Plugin {
                  size?(): int
                }
                function g(p: Plugin): int {
                  if (p.size)return p.size();
                  return -1
                }
                export function f(): int {
                  return g({})
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Plugin {
                  size?(): int
                }
                class P implements Plugin {}
                export function f(): boolean {
                  const p: Plugin = new P();
                  return p.size === undefined
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Plugin {
                  name: string;
                  start?(): void;
                  stop?(code: number): string
                }
                class Log implements Plugin {
                  name: string = "log";
                  n: number = 0;
                  start(): void {
                    this.n++
                  }
                }
                export function f(): Object {
                  const l = new Log();
                  const ps: Array<Plugin> = [l, {name: "x", stop: c => "s"+c}, {name: "y"}];
                  const r: Array<string> = [];
                  for (const p of ps) {
                    p.start?.();
                    r.push(p.stop?.(2) ?? "-");
                    if (p.stop)r.push(p.stop(3))
                  }
                  return r.join()+l.n
                }""")).isEqualTo("-,s2,s3,-1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Visitor {
                  enter?(n: string): number;
                  leave?: (n: string) => number
                }
                function run(v: Visitor): number {
                  let s = 0;
                  if (v.enter)s += v.enter("ab");
                  if (v.leave)s += v.leave("abc");
                  return s
                }
                export function f(): Object {
                  return [run({}), run({enter: n => n.length}), run({enter(n) {
                    return n.length*10
                  }, leave: n => n.length})]
                }""")).hasToString("[0.0, 2.0, 23.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMissingOptionalOverloads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(x?: int): int;
                }
                function f() {
                  let p: P = {};
                  return p.m?.();
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(x?: int): int;
                }
                class C implements P {}
                function f() {
                  let p: P = new C();
                  return p.m?.(4);
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(x?: int): int;
                }
                function f() {
                  let p: P = {};
                  return "m" in p;
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  a: int;
                  toJSON?(k?: string): string;
                }
                function f() {
                  let a: A = { a: 1 };
                  return JSON.stringify(a);
                }""")).isEqualTo("{\"a\":1}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNarrowingInInterfaceAdapters(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                interface Sensor {
                  show(value: double): String;
                }
                class Meter {
                  show(value: int): String {
                    return "value " + value;
                  }
                }
                function f() {
                  const sensor: Sensor = new Meter();
                  return sensor.show(2.5);
                }""",
                "Type Meter cannot be converted to Sensor");
        assertNotCompilable(jdkVersion, """
                interface Store {
                  find(id: long): String;
                }
                class Cache {
                  find(id: int): String {
                    return "id " + id;
                  }
                }
                function load(store: Store): String {
                  return store.find(3000000000);
                }
                function f() {
                  return load(new Cache());
                }""",
                "Method not found: load with argument types [Cache]");
        assertNotCompilable(jdkVersion, """
                interface Scale {
                  apply(value: double): double;
                }
                class Fixed {
                  apply = (value: int): double => value;
                }
                function f() {
                  const scale: Scale = new Fixed();
                  return scale.apply(2.5);
                }""",
                "Type Fixed cannot be converted to Scale");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface Size {
                  width: double;
                }
                class Box {
                  width: int = 1;
                }
                function f() {
                  const size: Size = new Box();
                  size.width = 2.5;
                  return size.width;
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("without losing precision");
        assertNotCompilable(jdkVersion, """
                interface Series { first(xs: Array<double>): double; }
                class IntSeries { first(xs: Array<int>): int { return xs[0]; } }
                function f() {
                  const series: Series = new IntSeries();
                  return series.first([2.5]);
                }""", "Type IntSeries cannot be converted to Series");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Size { width: double; }
                class Box { width: int = 1; }
                function f() {
                  const size: Size = new Box();
                  size.width = 5;
                  return size.width;
                }""")).isEqualTo(5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNullableArgumentsThroughAdapters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: string | null): string;
                }
                function f() {
                  let p: P = {
                    m(x: string | null = "a"): string {
                      return x === null ? "N" : x;
                    },
                  };
                  return p.m() + p.m(null);
                }""")).isEqualTo("aN");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: string | null): string;
                }
                class C {
                  m(x: string | null = "d") {
                    return x ?? "n";
                  }
                }
                class D {
                  m(x: P) {
                    return x.m(null);
                  }
                }
                interface Q {
                  m(x: C): string;
                }
                function f() {
                  let a: Q = new D();
                  return a.m(new C());
                }""")).isEqualTo("n");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface L {
                  length: int;
                }
                interface P {
                  l: L;
                }
                class C {
                  l = [1, 2];
                }
                class D {
                  m(x: P) {
                    return x.l.length;
                  }
                }
                interface Q {
                  m(x: C): int;
                }
                function f() {
                  let a: Q = new D();
                  return a.m(new C());
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface L {
                  length: int;
                }
                interface P {
                  l: L;
                }
                class C {
                  l = "ab";
                }
                class D {
                  m(x: P) {
                    return x.l.length;
                  }
                }
                interface Q {
                  m(x: C): int;
                }
                function f() {
                  let a: Q = new D();
                  return a.m(new C());
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericParametersOfStructuralMethods(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                interface Meter {
                  measure(options: { width: double }): double;
                }
                class IntMeter {
                  measure(options: { width: int }): double {
                    return options.width / 2.0;
                  }
                }
                function f() {
                  const meter: Meter = new IntMeter();
                  return meter.measure({ width: 2.5 });
                }""",
                "Type IntMeter cannot be converted to Meter");
        assertNotCompilable(jdkVersion, """
                interface Meter {
                  measure(sizes: Record<String, double>): double;
                }
                function f() {
                  const meter: Meter = { measure: (sizes: Record<String, int>) => sizes["a"] / 2.0 };
                  return meter.measure({ a: 2.5 });
                }""",
                "The callback parameter narrows a numeric type inside LinkedHashMap");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface Precise {
                  half(value: double): double;
                }
                interface Rough {
                  half(value: int): double;
                }
                class Calculator implements Rough {
                  half(value: int): double {
                    return value / 2.0;
                  }
                }
                function f() {
                  const rough: Rough = new Calculator();
                  const precise: Precise = rough;
                  return precise.half(2.5);
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("without losing precision");
        assertNotCompilable(jdkVersion, """
                type Precise = { half(value: double): double };
                class Calculator {
                  half(value: int): double {
                    return value / 2.0;
                  }
                }
                function f() {
                  const precise: Precise = new Calculator();
                  return precise.half(2.5);
                }""",
                "The members of Calculator do not fit the required object type");
        assertNotCompilable(jdkVersion, """
                interface Precise {
                  half?(value: double): double;
                }
                class Calculator {
                  half(value: int): double {
                    return value / 2.0;
                  }
                }
                function f() {
                  const precise: Precise = new Calculator();
                  return precise.half!(2.5);
                }""",
                "Type Calculator cannot be converted to Precise");
        assertNotCompilable(jdkVersion, """
                interface Meter { read(x: { n: double }): double; }
                class IntMeter implements Meter {
                  read(x: { n: int }): double {
                    return x.n / 2.0;
                  }
                }
                function f() {
                  const meter: Meter = new IntMeter();
                  return meter.read({ n: 2.5 });
                }""", "its parameters narrow a numeric argument");
        assertNotCompilable(jdkVersion, """
                interface Meter { read?(n: double): double; }
                class IntMeter implements Meter {
                  read(n: int): double {
                    return n / 2.0;
                  }
                }
                function f() {
                  const meter: Meter = new IntMeter();
                  return meter.read!(2.5);
                }""", "The implementation of read narrows a numeric argument");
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
    public void testObjectTextAndStructuralMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Point = { x: int; toString(): String };
                function f() {
                  const point: Point = { x: 1, toString: () => "P1" };
                  return [point.toString(), `${point}`, "" + point];
                }""")).hasToString("[P1, P1, P1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const NOTHING = { size: 0, toString: () => "nothing" };
                function f() {
                  return NOTHING.toString() + NOTHING.size;
                }""")).isEqualTo("nothing0");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Printable {
                  id: int;
                  toString(): String;
                }
                class Item {
                  id: int = 1;
                }
                function f() {
                  const item: Printable = new Item();
                  return item.id;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Printable {
                  id: int;
                  toString?(): String;
                }
                class Item {
                  id: int = 1;
                }
                function f() {
                  const item: Printable = new Item();
                  return item.toString!().length > 0;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Printable {
                  x: int;
                  toString(): String;
                }
                function show(value: Printable): String {
                  return value.toString();
                }
                function f() {
                  const point = { x: 1 };
                  return show(point);
                }""")).isEqualTo("[object Object]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOmittedRestParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: int[]): number;
                }
                class C {
                  m(x?: int[]): number {
                    return x == null ? 9 : x.length;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m();
                }""")).isEqualTo(9.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: int[]): number;
                }
                class C {
                  m(x: int[] = [7]): number {
                    return x.length;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m();
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: int[]): number;
                }
                class C {
                  m(x: int[] = [7, 8]): number {
                    return x.length;
                  }
                }
                function f() {
                  let p: P = new C();
                  let c = new C();
                  return p.m() + "" + p.m([1]) + c.m();
                }""")).isEqualTo("212");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(a: string, ...r: number[]): string;
                }
                class C {
                  m(a: string, ...r: number[]) {
                    return a + r.length;
                  }
                }
                function f() {
                  let p: P = new C();
                  let q: P = {
                    m(a, ...r) {
                      return a + r.join("-");
                    },
                  };
                  return p.m("x") + p.m("y", 1, 2) + q.m("z") + q.m("w", 3, 4);
                }""")).isEqualTo("x0y2zw3-4");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalFieldsAndAccessorNames(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x?: string;
                }
                class B implements A {
                  getX(): string {
                    return "hello";
                  }
                }
                function f() {
                  const b = new B();
                  const a: A = b;
                  a.x = "b";
                  return [a.x, b.getX(), JSON.stringify(a)];
                }""")).hasToString("[b, hello, {\"x\":\"b\"}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x?: string;
                }
                class B implements A {
                  setX(s: string): void {}
                }
                function f() {
                  const a: A = new B();
                  a.x = "b";
                  return [a.x, JSON.stringify(a)];
                }""")).hasToString("[b, {\"x\":\"b\"}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalMemberCreationOrder(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  b?: int | null;
                  c?: int;
                }
                function f() {
                  let p: P = { a: 1 };
                  p.c = 3;
                  p.b = 2;
                  return JSON.stringify(p);
                }""")).isEqualTo("{\"a\":1,\"c\":3,\"b\":2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  b?: int | null;
                  c?: int;
                }
                function f() {
                  let p: P = { a: 1 };
                  p.c = 3;
                  p.b = 2;
                  let s = "";
                  for (let k in p) s += k;
                  return s;
                }""")).isEqualTo("acb");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  b?: int | null;
                  c?: int;
                }
                function f() {
                  let p: P = { a: 1 };
                  p.b = null;
                  return "b" in p;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: int;
                  b?: int | null;
                  c?: int;
                }
                function f() {
                  let p: P = { a: 1 };
                  p.b = null;
                  return JSON.stringify(p);
                }""")).isEqualTo("{\"a\":1,\"b\":null}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalMethodOverloadSelection(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(x: int): int;
                  m?(x: double): double;
                }
                function f() {
                  const a: A = { m: (x: any): any => x };
                  const d: double = 3.5;
                  return a.m?.(d);
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(x: int): int;
                  m?(x: double): double;
                }
                function f() {
                  const a: A = { m: (x: any): any => x };
                  const d: double = 3.5;
                  return a["m"]?.(d);
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(x: int): int;
                  m?(x: double): double;
                }
                function f() {
                  const a: A = {};
                  const d: double = 3.5;
                  return a.m?.(d);
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(x: int): int;
                  m?(x: string): string;
                }
                function f() {
                  const a: A = {};
                  return a.m?.("b") ?? "fallback";
                }""")).isEqualTo("fallback");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(x: int): int;
                  m?(x: string): string;
                }
                function f() {
                  const a: A = { m: (x: any): any => x };
                  return a.m?.("b");
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(x: int): int;
                  m?(x: int, y: int): string;
                }
                function f() {
                  const a: A = { m: (x: any, y: any = null): any => y === null ? x : "" + x + y };
                  return a.m?.(1, 2);
                }""")).isEqualTo("12");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(x: int): int;
                  m?(x: string): string;
                }
                function f() {
                  let i = 0;
                  const a: A = {};
                  a.m?.(++i);
                  return i;
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                let hits = 0;
                interface I {
                  m?(x: int): int;
                }
                class A {
                  get m(): (x: int) => int {
                    hits++;
                    return (x: int) => x;
                  }
                }
                function f() {
                  const a: I = new A();
                  return [a.m?.(4), hits];
                }""")).isEqualTo(List.of(4, 1));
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
    public void testOptionalPropertiesWithLaterValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options {
                  retries?: number
                }
                export function f(): Object {
                  const o: Options = {};
                  o.retries = 5;
                  return o.retries
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Node {
                  v: number;
                  l?: Node;
                  r?: Node
                }
                function add(n: Node|undefined, v: number): Node {
                  if (!n)return {v};
                  if (v<n.v)n.l = add(n.l, v);
                  else n.r = add(n.r, v);
                  return n
                }
                function list(n: Node|undefined): Array<number> {
                  return n?[...list(n.l), n.v, ...list(n.r)]: []
                }
                export function f(): string {
                  let t: Node|undefined;
                  for (const v of [3, 1, 2])t = add(t, v);
                  return list(t).join()
                }""")).isEqualTo("1,2,3");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  next?: P
                }
                export function f(): Object {
                  const a: P = {x: 1};
                  a.next = {x: 2};
                  return a.next?.x
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Bag {
                  items?: Array<string>
                }
                export function f(): int {
                  const b: Bag = {};
                  b.items ??= [];
                  b.items.push("a");
                  return b.items.length
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options {
                  retries?: number
                }
                class C implements Options {}
                export function f(): Object {
                  const o: Options = new C();
                  o.retries = 5;
                  return o.retries
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface State {
                  n: number;
                  err?: string
                }
                export function f(): Object {
                  const s: State = {n: 1};
                  s.err = "bad";
                  return s.err
                }""")).isEqualTo("bad");
        assertNotCompilable(jdkVersion, """
                interface Opt {
                  a?: number;
                  b?: number
                }
                export function f(): Object {
                  const o: Opt = {a: 1};
                  o.b = 2;
                  const k: Array<string> = [];
                  for (const x in o)k.push(x);
                  delete o.a;
                  return [k.join(), "a" in o, "b" in o, JSON.stringify(o)]
                }""", "The members of o cannot be deleted");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Node {
                  value: number;
                  next?: Node
                }
                function push(head: Node|undefined, v: number): Node {
                  const n: Node = {value: v};
                  n.next = head;
                  return n
                }
                function sum(n: Node|undefined): number {
                  let s = 0;
                  while (n) {
                    s += n.value;
                    n = n.next
                  }
                  return s
                }
                export function f(): Object {
                  let h: Node|undefined;
                  for (const v of [1, 2, 3.5])h = push(h, v);
                  return [sum(h), JSON.stringify(h)]
                }""")).hasToString("[6.5, {\"value\":3.5,\"next\":{\"value\":2,\"next\":{\"value\":1}}}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Cfg {
                  host: string;
                  port?: number;
                  opts?: {
                    debug?: boolean;
                    level: number
                  }
                }
                export function f(): Object {
                  const c: Cfg = {host: "h"};
                  c.opts = {level: 2};
                  c.opts.debug = true;
                  c.port ??= 80;
                  return JSON.stringify(c)+c.port/3
                }""")).isEqualTo("{\"host\":\"h\",\"opts\":{\"level\":2,\"debug\":true},\"port\":80}26.666666666666668");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface V {
                  n: number
                }
                interface W {
                  v?: V;
                  l?: Array<V>
                }
                export function f(): Object {
                  const w: W = {};
                  w.v = {n: 1};
                  (w.l ??= []).push({n: 3});
                  return [w.v.n/2, w.l[0].n/2, w.l.length]
                }""")).hasToString("[0.5, 1.5, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  isOn: boolean;
                  on?: boolean;
                  canGo?: boolean
                }
                export function f(): Object {
                  const i: I = {isOn: true};
                  const a = i.on === undefined;
                  i.on = true;
                  i.canGo = false;
                  return [a, i.on, i.isOn, i.canGo, JSON.stringify(i)]
                }""")).hasToString("[true, true, true, false, {\"isOn\":true,\"on\":true,\"canGo\":false}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverlappingPropertiesInIntersections(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Input {
                  value: String | int;
                }
                interface Checked {
                  value: int;
                }
                function next(input: Input & Checked): int {
                  return input.value + 1;
                }
                function f() {
                  return next({ value: 1 });
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Input {
                  id: String | int;
                  name: String;
                }
                interface Known {
                  id: int;
                }
                function f() {
                  const list: Array<Input & Known> = [{ id: 4, name: "a" }];
                  return list.map((item) => item.id + item.name.length).join();
                }""")).isEqualTo("5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadedMethodSpreads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int): int;
                  m(x: string): string;
                }
                function f() {
                  const src: P = { m: (x: any): any => x };
                  const a: P = { m: (x: any): any => typeof x === "string" ? "old" : 3, ...src };
                  return a.m(7);
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m(x: int): int;
                  m(x: string): string;
                }
                function f() {
                  const a: A = { m: (x: any): any => x };
                  const b: A = { ...a };
                  return b.m("b");
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m(x: int): int;
                  m(x: string): string;
                }
                function f() {
                  const src = { m: (x: any): any => x };
                  const a: A = { ...src };
                  return a.m("b");
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int): int;
                  m(x: string): string;
                }
                function f() {
                  const src: P = { m: (x: any): any => x };
                  const a: P = { m: (x: any): any => typeof x === "string" ? "old" : 3, ...src };
                  return a.m("yes");
                }""")).isEqualTo("yes");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadedObjectMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Parser {
                  parse(value: int): int;
                  parse(value: String): String;
                }
                function f() {
                  const parser: Parser = { parse: (value: any): any => value };
                  return [parser.parse(1) + 1, parser.parse("a").toUpperCase()];
                }""")).hasToString("[2, A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Adder {
                  add(a: int): int;
                  add(a: int, b: int): int;
                }
                function f() {
                  const adder: Adder = {
                    add(a: int, b: int = 10) {
                      return a + b;
                    },
                  };
                  return [adder.add(1), adder.add(1, 2)];
                }""")).hasToString("[11, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Parser = { parse(value: int): int; parse(value: String): String };
                class Echo {
                  parse(value: int): int;
                  parse(value: String): String;
                  parse(value: any): any {
                    return value;
                  }
                }
                function f() {
                  const parser: Parser = new Echo();
                  return [parser.parse(1) + 1, parser.parse("a").toUpperCase()];
                }""")).hasToString("[2, A]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOwnToStringInSpreads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  a: int;
                  toString(): string;
                }
                function f() {
                  const a: A = {
                    a: 1,
                    toString() {
                      return "P" + this.a;
                    },
                  };
                  const b: A = { ...a, a: 2 };
                  return [b.toString(), "" + b];
                }""")).hasToString("[P2, P2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  a: int;
                  toString(): string;
                }
                function f() {
                  const a = { a: 1, toString: () => "custom" };
                  const b: A = { ...a };
                  return [b.toString(), "" + b];
                }""")).hasToString("[custom, custom]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  a: int;
                  toString(): string;
                }
                function f() {
                  const a: A = {
                    a: 1,
                    toString() {
                      return "P" + this.a;
                    },
                  };
                  const b: A = { ...a };
                  return ["toString" in b, b.toString()];
                }""")).hasToString("[true, P1]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testParentAliasesInClassExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = ({ x: int });
                class C implements P {
                  x = 2;
                }
                function f() {
                  const c: P = new C();
                  return c.x;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = { x: int };
                type Q = P & ({ y: int });
                class C implements Q {
                  x = 2;
                  y = 3;
                }
                function f() {
                  const c: Q = new C();
                  return c.x + c.y;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = { x: int };
                function f() {
                  const a: P = new (class implements P {
                    x = 2;
                  })();
                  return a.x;
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testQuotedAndNestedOverloadedMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = { "parse"(v: int): int; "parse"(v: string): string };
                function f() {
                  const p: P = { parse: (v: any): any => v };
                  return [p.parse(1) + 1, p.parse("a").toUpperCase()];
                }""")).hasToString("[2, A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = { parse(v: int): int; parse(v: string): string } & { x: int };
                function f() {
                  const p: P = { x: 1, parse: (v: any): any => v };
                  return [p.parse(1) + 1, p.parse("a").toUpperCase()];
                }""")).hasToString("[2, A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = ({ parse(v: int): int; parse(v: string): string });
                function f() {
                  const p: P = { parse: (v: any): any => v };
                  return [p.parse(1) + 1, p.parse("a").toUpperCase()];
                }""")).hasToString("[2, A]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReadonlyFieldsForProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class C implements P {
                  readonly x: number = 1;
                }
                function f() {
                  let p: P = new C();
                  p.x = 2;
                  return p.x;
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("Cannot assign to read only property x of C");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class A {
                  readonly x: number = 1;
                }
                class B extends A implements P {}
                function f() {
                  let p: P = new B();
                  p.x = 2;
                  return p.x;
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("Cannot assign to read only property x of B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRecursiveNumericOverrides(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Link<T> = { v: T; next?: Link<Array<T>> };
                type Chain<T> = { v: T; next?: Chain<Array<T>> };
                interface I {
                  read(x: Link<string>): string;
                }
                class A implements I {
                  read(x: Chain<string>): string {
                    return x.v;
                  }
                }
                function f() {
                  const a: I = new A();
                  return a.read({ v: "v" });
                }""")).isEqualTo("v");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Link<T> = { v: T; next?: Link<Array<T>> };
                type Chain<T> = { v: T; next?: Chain<Array<T>> };
                interface I {
                  read(x: Link<string>): string;
                }
                class A {
                  read(x: Chain<string>): string {
                    return x.v;
                  }
                }
                function f() {
                  const a: I = new A();
                  return a.read({ v: "v" });
                }""")).isEqualTo("v");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReflectedFloatingPointWrites(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Position {
                  x: double;
                }
                class Sprite {
                  x: float = 0 as float;
                }
                function move(position: Position, x: double): boolean {
                  position.x = x;
                  return position.x > 0.09;
                }
                function f() {
                  return move(new Sprite(), 0.1);
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Sprite {
                  x: float = 0 as float;
                  y: double = 0;
                }
                function f() {
                  const sprite: any = new Sprite();
                  sprite.x = 0.7;
                  sprite.y = 0.7;
                  return sprite.y;
                }""")).isEqualTo(0.7D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Total {
                  value: double = 0;
                }
                function f() {
                  const total: any = new Total();
                  const large: long = 9007199254740993;
                  total.value = large;
                  return total.value > 1;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Sprite {
                  x: float = 0 as float;
                }
                function set(target: any, name: String, value: double): void {
                  target[name] = value;
                }
                function f() {
                  const sprite = new Sprite();
                  set(sprite, "x", 1 / 3.0);
                  return sprite.x > 0.3;
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReplacedMembersOfSpreadObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let o = { ...{ a: "x", b: [1] }, b: 1.5 };
                  return JSON.stringify(o);
                }""")).isEqualTo("{\"a\":\"x\",\"b\":1.5}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let o = { ...{ a: "x", b: [1] }, ...{ b: 1.5 } };
                  return JSON.stringify(o);
                }""")).isEqualTo("{\"a\":\"x\",\"b\":1.5}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let o: { a: string; b: number } = { ...{ a: "x", b: [1] }, b: 1.5 };
                  return JSON.stringify(o) + o.b / 2;
                }""")).isEqualTo("{\"a\":\"x\",\"b\":1.5}0.75");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let c = 1;
                  let r: any = c > 2 ? { ...{ a: 1 }, b: "q" } : { ...{ a: "x", b: [1] }, b: 1.5 };
                  return JSON.stringify(r);
                }""")).isEqualTo("{\"a\":\"x\",\"b\":1.5}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a: string;
                  b: number;
                }
                function f() {
                  let p: P = { ...{ a: "x", b: [1] }, b: 1.5 };
                  let n = { b: 2, ...{ b: [1], c: 1 }, b2: 1, ...{ b: 7 } };
                  return JSON.stringify([p, n]) + p.b / 4;
                }""")).isEqualTo("[{\"a\":\"x\",\"b\":1.5},{\"b\":7,\"c\":1,\"b2\":1}]0.375");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  b: string;
                  a: number;
                }
                interface Q {
                  b: number;
                }
                function f() {
                  let p: P = { b: "x", a: 1 };
                  let q: Q = { b: 7 };
                  let r: { a: number; b: number } = { ...p, ...q };
                  let s: Q = { ...p, b: 3 };
                  return JSON.stringify([r, s]) + r.b / 2;
                }""")).isEqualTo("[{\"b\":7,\"a\":1},{\"b\":3,\"a\":1}]3.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let p = { b: "x", a: 1 };
                  let q = { b: 7 };
                  let r: { a: number; b: number } = { ...p, ...q };
                  let s: Record<string, number> = { ...p, b: 3 };
                  return JSON.stringify([r, s]) + r.b / 2 + s.b / 2;
                }""")).isEqualTo("[{\"b\":7,\"a\":1},{\"b\":3,\"a\":1}]3.51.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Q {
                  b: number;
                  get(): number;
                  c?: string;
                }
                function f() {
                  let q: Q = {
                    ...{ b: "s", c: 4 },
                    get() {
                      return this.b / 2;
                    },
                    ...{ c: "k" },
                    b: 3,
                  };
                  let r: Q = { ...q, ...{ b: 5 } };
                  return q.get() + JSON.stringify([q.c, r.b / 2, r.get()]);
                }""")).isEqualTo("1.5[\"k\",2.5,2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  b: string;
                  a: number;
                }
                class C {
                  b = 4;
                  z = "z";
                }
                function g(o: P | { b: number }, q: { b?: number }) {
                  let r: any = { ...o, ...q };
                  return JSON.stringify(r);
                }
                function f() {
                  let c = new C();
                  let p: P = { b: "x", a: 1 };
                  let r: { a: number; b: number } = { ...p, b: c.b, ...{ a: 5 } };
                  return JSON.stringify(r) + g(p, {}) + g({ b: 2 }, { b: 3 });
                }""")).isEqualTo("{\"b\":4,\"a\":5}{\"b\":\"x\",\"a\":1}{\"b\":3}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRequiredAndOptionalParents(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface Opt {
                  m?(): string;
                }
                interface Req {
                  m(): string;
                }
                class A implements Opt, Req {}
                function f() {
                  const a: Req = new A();
                  return a.m();
                }""",
                "Class A is not abstract and does not implement m(): String of Req");
        assertNotCompilable(jdkVersion, """
                interface Opt {
                  x?: string;
                }
                interface Req {
                  x: string;
                }
                class A implements Opt, Req {}
                function f() {
                  const a: Req = new A();
                  return a.x.toUpperCase();
                }""",
                "Class A is not abstract and does not implement getX(): String of Req");
        assertNotCompilable(jdkVersion, """
                interface Opt {
                  m?(): string;
                }
                interface Req {
                  m(): string;
                }
                interface Both extends Opt, Req {}
                class A implements Both {}
                function f() {
                  const a: Req = new A();
                  return a.m();
                }""",
                "Class A is not abstract and does not implement m(): String of Req");
        assertNotCompilable(jdkVersion, """
                interface Opt {
                  m?(): string;
                }
                class A implements Opt {}
                interface Req {
                  m(): string;
                }
                class B extends A implements Req {}
                function f() {
                  const a: Req = new B();
                  return a.m();
                }""",
                "Class B is not abstract and does not implement m(): String of Req");
        assertNotCompilable(jdkVersion, """
                interface Req {
                  x: string;
                }
                interface Opt extends Req {
                  x?: string;
                }
                class A implements Opt {}
                function f() {
                  const a: Req = new A();
                  return a.x.toUpperCase();
                }""",
                "Class A is not abstract and does not implement getX(): String of Req");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRequiredOverridesInSpreads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x?: string;
                }
                interface B extends A {
                  x: string;
                }
                function f() {
                  const a: B = { x: "a" };
                  const b: B = { ...a };
                  return b.x;
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m?(): string;
                }
                interface B extends A {
                  m(): string;
                }
                function f() {
                  const a: B = { m: () => "a" };
                  const b: B = { ...a };
                  return b.m();
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x?: string;
                }
                interface B extends A {
                  x: string;
                }
                interface C {
                  x: string;
                }
                function f() {
                  const a: B = { x: "ok" };
                  const b: C = { ...a };
                  return b.x;
                }""")).isEqualTo("ok");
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
    public void testSpecializedCollectionOverrides(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface Take<T> {
                  take(x: Array<T>): double;
                }
                class A implements Take<double> {
                  take(x: Array<int>): double {
                    return x[0];
                  }
                }
                function f() {
                  const a: Take<double> = new A();
                  return a.take([2.5]);
                }""",
                "The method take of A cannot override the method of Take");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpecializedJavaInterfaceResults(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                import { Supplier } from "java.util.function";
                interface P extends Supplier<string> {}
                class C implements P {
                  get(): int {
                    return 2;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.get().length;
                }""");
        assertNotCompilable(jdkVersion, """
                import { Supplier } from "java.util.function";
                interface P extends Supplier<string> {}
                class C {
                  get(): int {
                    return 2;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.get().length;
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Supplier } from "java.util.function";
                interface P extends Supplier<string> {}
                class C implements P {
                  get(): string { return "hi"; }
                }
                function f() {
                  let p: P = new C();
                  return p.get().length;
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpecializedPropertyImplementations(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface Box<T> {
                  x: T;
                }
                class A implements Box<string> {
                  x: int = 1;
                }
                function f() {
                  const b: Box<string> = new A();
                  return b.x.toUpperCase();
                }""",
                "Field x does not match the property of Box");
        assertNotCompilable(jdkVersion, """
                type P<T> = { x: T };
                class C implements P<string> {
                  x = 2;
                }
                function f() {
                  const c: P<string> = new C();
                  return c.x.toUpperCase();
                }""",
                "Field x does not match the property of P");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpreadObjectsWithAdditionalMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                function f() {
                  let a = { x: 1, y: 2 };
                  let p: P = { ...a };
                  return JSON.stringify(p);
                }""")).isEqualTo("{\"x\":1,\"y\":2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class C {
                  x = 1;
                  y = 2;
                }
                function f() {
                  let a = new C();
                  let p: P = { ...a };
                  return JSON.stringify(p);
                }""")).isEqualTo("{\"x\":1,\"y\":2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  y?: string;
                }
                function f() {
                  let a = { x: 1, y: "k", z: [1, 2] };
                  let p: P = { ...a, x: 2 };
                  let q = { ...p };
                  let r: P = { ...p, y: "n" };
                  return JSON.stringify([p, q, r]);
                }"""))
                .isEqualTo("[{\"x\":2,\"y\":\"k\",\"z\":[1,2]},{\"x\":2,\"y\":\"k\",\"z\":[1,2]},{\"x\":2,\"y\":\"n\",\"z"
                        + "\":[1,2]}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                function f() {
                  let a = { z: 1, y: 2, x: 3 };
                  let p: P = { ...a };
                  let s = "";
                  for (let k in p) s += k;
                  return s + JSON.stringify(p) + ("z" in p) + (p as any).z;
                }""")).isEqualTo("zyx{\"z\":1,\"y\":2,\"x\":3}true1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpreadObjectsWithMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface U {
                  name: string;
                  f(): number
                }
                export function f(): string {
                  const u: U = {name: "n", f: () => 3};
                  const v: U = {...u, name: "m"};
                  return v.name+v.f()
                }""")).isEqualTo("m3");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface U {
                  name: string;
                  f(): int
                }
                class A implements U {
                  name: string = "n";
                  f(): int {
                    return 3
                  }
                }
                export function f(): int {
                  const v: U = {...new A(), f: () => 3};
                  const w: U = {...v};
                  return w.f()
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpreadObjectsWithOptionalProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options {
                  retries?: number;
                  name?: string
                }
                const defaults: Options = {retries: 1, name: "x"};
                function show(o: Options): string {
                  const c: Options = {...defaults, ...o};
                  return c.retries+"/"+c.name
                }
                export function f(): string {
                  return show({name: "y"})
                }""")).isEqualTo("1/y");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Request {
                  method?: string;
                  body?: string
                }
                function send(r: Request): Object {
                  const c: Request = {method: "GET", ...r};
                  return c.method
                }
                export function f(): Object {
                  return send({body: "b"})
                }""")).isEqualTo("GET");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options {
                  retries?: number
                }
                export function f(): boolean {
                  const o: Options = {};
                  return "retries" in o
                }""")).isEqualTo(false);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Opt {
                  retries?: number;
                  name?: string;
                  tags?: Array<string>
                }
                function merge(a: Opt, b: Opt): Opt {
                  return {...a, ...b}
                }
                export function f(): Object {
                  const d: Opt = {retries: 3, name: "d"};
                  const r = merge(d, {name: "x"});
                  const e = merge(d, {});
                  return [r.retries, r.name, r.tags === undefined, e.name, JSON.stringify(r), JSON.stringify(e)]
                }""")).hasToString("[3.0, x, true, d, {\"retries\":3,\"name\":\"x\"}, {\"retries\":3,\"name\":\"d\"}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface D {
                  a?: number;
                  b?: {
                    c?: string
                  }
                }
                function m(x: D, y: D): D {
                  return {...x, ...y, b: {...x.b, ...y.b}}
                }
                export function f(): Object {
                  return [JSON.stringify(m({a: 1, b: {c: "x"}}, {})), JSON.stringify(m({}, {a: 2, b: {c: "z"}})), JSON.stringify(m({}, {}))]
                }""")).hasToString("[{\"a\":1,\"b\":{\"c\":\"x\"}}, {\"a\":2,\"b\":{\"c\":\"z\"}}, {\"b\":{}}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface D {
                  a: number;
                  b?: number
                }
                export function f(): Object {
                  const x: D = {a: 1, b: 2};
                  const y: D = {...x, b: undefined};
                  const z: D = {...x};
                  z.b = 5;
                  return [y.b === undefined, x.b, z.b, z.a/2]
                }""")).hasToString("[true, 2.0, 5.0, 0.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface D {
                  a: number;
                  b?: number
                }
                function up(d: D, p: {a?: number, b?: number}): D {
                  return {...d, ...p}
                }
                export function f(): Object {
                  const d: D = {a: 1};
                  return [up(d, {b: 3}).b, up(d, {a: 7}).a, up(d, {}).b === undefined, JSON.stringify(up(d, {}))]
                }""")).hasToString("[3.0, 7.0, true, {\"a\":1}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Cfg {
                  host: string;
                  port?: number;
                  tags?: Array<string>
                }
                const D: Cfg = {host: "h", port: 80};
                function mk(c: Partial2): Cfg {
                  return {...D, ...c}
                }
                type Partial2 = {host?: string, port?: number, tags?: Array<string>};
                export function f(): Object {
                  const a = mk({port: 81});
                  const b = mk({tags: ["x"]});
                  const c = mk({});
                  return JSON.stringify([a, b, c])
                }""")).isEqualTo("[{\"host\":\"h\",\"port\":81},{\"host\":\"h\",\"port\":80,\"tags\":[\"x\"]},{\"host\":\"h\",\"port\":80}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpreadObjectsWithRequiredProperties(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface P {
                  x: number;
                }
                class C {
                  get x() {
                    return 5;
                  }
                }
                function f() {
                  let p: P = { ...new C() };
                  return p.x;
                }""", "The property x of the interface P is missing");
        assertNotCompilable(jdkVersion, """
                interface P {
                  x: number;
                }
                interface Q {
                  x?: number;
                }
                function f() {
                  let a: Q = {};
                  let p: P = { ...a };
                  return JSON.stringify(p);
                }""", "The property x of the interface P can be missing, because it is optional in the spread object");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpreadObjectsWithSideEffects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class C {
                  z = 1;
                }
                let n = 0;
                function side() {
                  n++;
                  return new C();
                }
                function f() {
                  let p: P = { ...side(), x: 2 };
                  return n;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                let n = 0;
                function side() {
                  n++;
                  return { z: 1 };
                }
                function f() {
                  let p: P = { ...side(), x: 2 };
                  return n;
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStaticAndOptionalFields(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x?: string;
                }
                class B implements A {
                  static x = "a";
                }
                function f() {
                  const a: A = new B();
                  a.x = "b";
                  return [B.x, a.x];
                }""")).hasToString("[a, b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x?: string;
                }
                class A implements I {
                  static x: string = "inside";
                }
                function f() {
                  const a: I = new A();
                  a.x = "x";
                  return a.x;
                }""")).isEqualTo("x");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStringMethodsOfEnumMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up = "up"
                }
                export function f(): string {
                  return D.Up.toUpperCase()
                }""")).isEqualTo("UP");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up = "up"
                }
                function g(d: D): int {
                  return d.length
                }
                export function f(): int {
                  return g(D.Up)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up = "up", Down = "down"
                }
                export function f(): int {
                  const r: Record<D, int> = {
                    [D.Up]: 1, [D.Down]: 2
                  };
                  return r["down" as D]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum L {
                  Info = "info", Err = "error"
                }
                function lg(l: L, m: string): string {
                  return "["+l.toUpperCase()+"] "+m+l.length+l.includes("r")
                }
                export function f(): Object {
                  return lg(L.Info, "a")+lg("error" as L, "b")
                }""")).isEqualTo("[INFO] a4false[ERROR] b5true");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Color {
                  Red = "red", Green = "green"
                }
                const hex: Record<Color, string> = {
                  [Color.Red]: "#f00", [Color.Green]: "#0f0"
                };
                function g(c: Color): string {
                  return hex[c]+c.length+c.toUpperCase()
                }
                export function f(): Object {
                  return [g(Color.Red), g(Color.Green), `${Color.Red}!`, Color.Green === "green" as Color]
                }""")).hasToString("[#f003RED, #0f05GREEN, red!, true]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralCastsByMemberName(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): int;
                }
                interface Q {
                  n(): int;
                }
                class C implements P {
                  m() {
                    return 1;
                  }
                  n() {
                    return 2;
                  }
                  x = 4;
                }
                function f() {
                  let a: P = new C();
                  let q = a as Q;
                  return q.n();
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): int;
                }
                interface Q {
                  n(): int;
                }
                class C implements P {
                  m() {
                    return 1;
                  }
                  n() {
                    return 2;
                  }
                  x = 4;
                }
                function f() {
                  let a: P = new C();
                  let q = a as Q;
                  return q === a;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): int;
                }
                interface Q {
                  n(): int;
                }
                class C implements P {
                  m() {
                    return 1;
                  }
                  n() {
                    return 2;
                  }
                  x = 4;
                }
                function f() {
                  let a: P = new C();
                  let q = a as Q;
                  return JSON.stringify(q);
                }""")).isEqualTo("{\"x\":4}");
        assertNotCompilable(jdkVersion, """
                interface A {
                  readonly x: int;
                }
                class C implements A {
                  x = 2;
                }
                function f() {
                  let a: A = new C();
                  return a();
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  readonly x: int;
                }
                interface B {
                  readonly y: int;
                }
                class C implements A {
                  x = 2;
                  y = 3;
                }
                function f() {
                  let a: A = new C();
                  let b = a as B;
                  return b.y;
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  x: int;
                }
                interface B {
                  y: int;
                }
                class C implements A {
                  x = 2;
                }
                function f() {
                  let a: A = new C();
                  try {
                    let b = a as B;
                    return true;
                  } catch (e) {
                    return false;
                  }
                }""")).isEqualTo(false);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  x: int;
                }
                interface Q {
                  y: int;
                }
                class C implements P {
                  x = 1;
                }
                function f() {
                  let a: any = new C();
                  let q = a as Q;
                  return q.y;
                }""")).isInstanceOf(JsTypeError.class);
        assertNotCompilable(jdkVersion, """
                interface A { readonly x: int; }
                interface B extends A {}
                class C implements B { x = 4; }
                function f() {
                  let b: B = new C();
                  return b();
                }""", "can only be called after a cast");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface B { y: int; }
                class C { x = 2; }
                function f() {
                  let a: any = new C();
                  let b = a as B;
                  return true;
                }""")).isInstanceOf(JsTypeError.class).hasMessageContaining("required member y");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralOverloadSelection(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int | undefined, y: any): int;
                }
                class C {
                  m(x: int = 2, y: int): int {
                    return 24;
                  }
                  m(x: int = 7, y: string): int {
                    return 71;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m(undefined, 3) + p.m(undefined, "a");
                }""")).isEqualTo(95);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: int, y?: int): int;
                }
                interface Q {
                  m(x?: int, y?: string): int;
                }
                class C {
                  m(x: int = 2, y: int): int {
                    return 24;
                  }
                  m(x: int = 7, y: string): int {
                    return 71;
                  }
                }
                function f() {
                  let p: P = new C();
                  let q: Q = new C();
                  return p.m(undefined, 3) + q.m(undefined, "a");
                }""")).isEqualTo(95);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: int, ...y: int[]): int;
                }
                class C {
                  m(x: int = 2, ...y: int[]): int {
                    return x * 10 + y.length;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m(undefined, 3);
                }""")).isEqualTo(21);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int): int;
                }
                class C {
                  m(x: Integer): int {
                    return 1;
                  }
                  m(x: int): int {
                    return 2;
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m(42);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int): string;
                }
                class C {
                  m(x: long): string {
                    return "long";
                  }
                  m(x: any): string {
                    return "O";
                  }
                }
                function f() {
                  let p: P = new C();
                  return p.m(42);
                }""")).isEqualTo("long");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralOverrideContracts(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface Take {
                  take(x: { a: string }): string;
                }
                class A implements Take {
                  take(x: { b: string }): string {
                    return x.b.toUpperCase();
                  }
                }
                function f() {
                  const a: Take = new A();
                  return a.take({ a: "a" });
                }""",
                "The method take of A cannot override the method of Take");
        assertNotCompilable(jdkVersion, """
                interface Take {
                  take(x: { a: string }): string;
                }
                class A {
                  take(x: { b: string }): string {
                    return x.b.toUpperCase();
                  }
                }
                function f() {
                  const a: Take = new A();
                  return a.take({ a: "a" });
                }""",
                "Type A cannot be converted to Take");
        assertNotCompilable(jdkVersion, """
                interface Take {
                  take(x: Array<string>): string;
                }
                class A implements Take {
                  take(x: Array<int>): string {
                    return "" + (x[0] + 1);
                  }
                }
                function f() {
                  const a: Take = new A();
                  return a.take(["a"]);
                }""",
                "The method take of A cannot override the method of Take");
        assertNotCompilable(jdkVersion, """
                interface Get {
                  get(): Array<string>;
                }
                class A implements Get {
                  get(): Array<int> {
                    return [1];
                  }
                }
                function f() {
                  const a: Get = new A();
                  return a.get()[0].toUpperCase();
                }""",
                "The method get of A cannot override the method of Get");
        assertNotCompilable(jdkVersion, """
                interface Get {
                  get(): { x: string };
                }
                class A implements Get {
                  get(): { y: int } {
                    return { y: 1 };
                  }
                }
                function f() {
                  const a: Get = new A();
                  return a.get().x.toUpperCase();
                }""",
                "The method get of A cannot override the method of Get");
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
    public void testTextConversionThroughStructuralViews(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Text = { toString(): String };
                function show(value: Text | null): String {
                  return value?.toString() ?? "none";
                }
                function f() {
                  const list = [1, 2];
                  const box = { size: 1 };
                  return [show(null), show(list), show(box)];
                }""")).isEqualTo(List.of("none", "1,2", "[object Object]"));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Text {
                  toString(): String;
                }
                function show(value: Text): String {
                  return value.toString();
                }
                function f() {
                  return [show(5), show("a")];
                }""")).isEqualTo(List.of("5", "a"));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeAliasParents(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Shape = { name: String; area(): int };
                class Square implements Shape {
                  name = "square";
                  constructor(private side: int) {}
                  area() {
                    return this.side * this.side;
                  }
                }
                function f() {
                  const square = new Square(3);
                  return square.name + square.area();
                }""")).isEqualTo("square9");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { width: int };
                interface BoxOptions extends Options {
                  height: int;
                }
                function area(options: BoxOptions): int {
                  return options.width * options.height;
                }
                function f() {
                  return area({ width: 2, height: 3 });
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                type Entity = HasId & Named;
                interface Admin extends Entity {
                  level: int;
                }
                function show(admin: Admin): String {
                  return admin.id + admin.name + admin.level;
                }
                function f() {
                  return show({ id: 1, name: "a", level: 2 });
                }""")).isEqualTo("1a2");
        assertNotCompilable(jdkVersion, """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                type Entity = HasId & Named;
                class User implements Entity {
                  id = 1;
                }
                function f() {
                  return new User().id;
                }""",
                "Class User is not abstract and does not implement getName(): String of Named");
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace Models {
                  export type HasId<T> = { id: T };
                  export namespace Public {
                    export class Item implements HasId<String> {
                      id = "book";
                    }
                  }
                }
                function f() {
                  return new Models.Public.Item().id;
                }""")).isEqualTo("book");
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
    public void testTypeofWithEnumMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "a",
                  B = "b"
                }
                function g(x: E | number) {
                  if (typeof x === "string") return x.toUpperCase();
                  return x / 2;
                }
                function f() {
                  return g(E.A);
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 2
                }
                function g(x: E | string) {
                  if (typeof x === "number") return x * 2;
                  return x.toUpperCase();
                }
                function f() {
                  return g("ab");
                }""")).isEqualTo("AB");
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
