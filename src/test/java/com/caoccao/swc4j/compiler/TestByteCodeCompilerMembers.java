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
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: int = 0;
                  notify(): void {
                    this.n++
                  }
                }
                export function f(): int {
                  const a = new A();
                  a.notify();
                  return a.n
                }""")).isEqualTo(1);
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
    public void testAccessorsAndFieldsOfSuperclasses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Sh {
                  abstract name: string;
                  abstract area(): number;
                  d(): string {
                    return this.name+":"+this.area()
                  }
                }
                class Ci extends Sh {
                  name = "circle";
                  constructor(private r: number) {
                    super()
                  }
                  area(): number {
                    return this.r*this.r*3
                  }
                }
                class Sq extends Sh {
                  name = "square";
                  constructor(private w: number) {
                    super()
                  }
                  area(): number {
                    return this.w**2
                  }
                }
                export function f(): Object {
                  const l: Array<Sh> = [new Ci(1), new Sq(2)];
                  return l.map(s => s.d())
                }""")).hasToString("[circle:3, square:4]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAccessorsAsBackingMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  a?: string;
                }
                class C implements P {
                  get a(): string {
                    return "s";
                  }
                }
                function f() {
                  let p: P = new C();
                  p.a = "t";
                  return p.a;
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("Cannot set property a of C which has only a getter");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  a?: string;
                }
                class C implements P {
                  get a(): string {
                    return "s";
                  }
                }
                function f() {
                  let p: P = new C();
                  return "a" in p;
                }""")).isEqualTo(true);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                interface P {
                  x?: int;
                }
                class C implements P {
                  x = 2;
                }
                function f() {
                  let p: P = new C();
                  p.x = undefined;
                  return p.x;
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("Cannot assign undefined to the property x of C, because its type is int");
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
    public void testCircularComputedName(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                const KEY: String = "id"[KEY];
                class Row {
                  [KEY]: int = 5;
                }
                function f() {
                  return new Row().id;
                }""",
                "Circular constant initializer");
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
    public void testClassExpressionsWithOuterVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const k: int = 3;
                  const c = new (class {
                    g(): int {
                      return k
                    }
                  })();
                  return c.g()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const c = new (class {
                    v: int = 3;
                    g = () => this.v
                  })();
                  return c.g()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const c = new (class {
                    private n = 0;
                    inc(): this {
                      this.n++;
                      return this
                    }
                    get v(): number {
                      return this.n
                    }
                  })();
                  return c.inc().inc().v
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let k = 1;
                  const g = (d: number) => new (class {
                    add(x: number): number {
                      k += d;
                      return k+x
                    }
                  })();
                  const a = g(10);
                  const b = g(100);
                  return [a.add(1), b.add(1), k]
                }""")).hasToString("[12.0, 112.0, 111.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const p = "x";
                  class0(p);
                  return new (class {
                    constructor(public q: string) {}
                    t(): string {
                      return p+this.q
                    }
                  })("y").t()
                }
                function class0(s: string): void {}""")).isEqualTo("xy");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComputedNumericMemberName(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const BIG = 1e21;
                class Item {
                  [BIG]: int = 5;
                }
                function f() {
                  return JSON.stringify(new Item());
                }""")).isEqualTo("{\"1e+21\":5}");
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
    public void testDeleteOfDeclaredFields(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                class A {
                  a: string = "abc";
                }
                function f() {
                  let p = new A();
                  let a: any = p;
                  delete a.a;
                  return ("a" in p) + ":" + p.a;
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("Cannot delete the member a of A, because its class declares it");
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
    public void testFunctionPropertiesNamedLikeMapMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const store = {
                  get: (key: String) => "value of " + key,
                  remove: (key: String) => "removed " + key,
                };
                function f() {
                  return [store.get("a"), store.remove("a"), store.get("b")];
                }""")).isEqualTo(java.util.List.of("value of a", "removed a", "value of b"));
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const items = ["a", "b"];
                  const cart = { size: () => items.length, isEmpty: () => items.length === 0, total: 5 };
                  items.pop();
                  items.pop();
                  return [cart.size(), cart.isEmpty(), cart.total];
                }""")).isEqualTo(java.util.List.of(0, true, 5));
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let cleared = 0;
                  const cache = {
                    clear: () => {
                      cleared++;
                    },
                    name: "c",
                  };
                  cache.clear();
                  return [cleared, cache.name];
                }""")).isEqualTo(java.util.List.of(1, "c"));
        Assertions.assertThat(run(jdkVersion, "$", """
                const actions: Record<string, (id: int) => String> = {
                  remove: (id) => "remove " + id,
                  put: (id) => "put " + id,
                };
                function f() {
                  return [actions["put"](1), actions["remove"](2)];
                }""")).isEqualTo(java.util.List.of("put 1", "remove 2"));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionPropertiesNamedLikeObjectMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Entity = { id: int; hashCode: () => int; equals: (other: int) => boolean };
                function f() {
                  const entity: Entity = { id: 4, hashCode: () => 40, equals: (other) => other === 4 };
                  return [entity.hashCode() === 40, entity.equals(4), entity.equals(5)];
                }""")).isEqualTo(java.util.List.of(true, true, false));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Monitor {
                  wait: (time: int) => int;
                  notify: () => String;
                }
                function f() {
                  const monitor: Monitor = { wait: (time) => time + 1, notify: () => "done" };
                  return [monitor.wait(1), monitor.notify()];
                }""")).isEqualTo(java.util.List.of(2, "done"));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Compare {
                  equals?: (value: int) => String;
                }
                function test(compare: Compare) {
                  return compare.equals?.(1);
                }
                function f() {
                  return [test({}), test({ equals: (value) => "equals " + value })];
                }""")).isEqualTo(java.util.Arrays.asList(null, "equals 1"));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Queue {
                  wait?: (time: int) => int;
                }
                function pause(queue: Queue): int {
                  return queue.wait?.(1) ?? 0;
                }
                function f() {
                  return [pause({}), pause({ wait: (time) => time + 1 })];
                }""")).isEqualTo(java.util.List.of(0, 2));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  toString: () => String;
                }
                function f() {
                  const named: Named = { toString: () => "name" };
                  return [named.toString() === "name", `${named}` === "name"];
                }""")).isEqualTo(java.util.List.of(true, true));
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
    public void testIncompatibleOverrides(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class A {
                  g(): int {
                    return 1
                  }
                }
                class B extends A {
                  private g(): int {
                    return 2
                  }
                }
                export function f(): int {
                  const a: A = new B();
                  return a.g()
                }""", "The method g of B cannot override the method of A, because its access is weaker");
        assertNotCompilable(jdkVersion, """
                class A {
                  g(): int {
                    return 1
                  }
                }
                class B extends A {
                  static g(): int {
                    return 2
                  }
                }
                export function f(): int {
                  const a: A = new B();
                  return a.g()
                }""", "The method g of B cannot override the method of A, because it is static");
        assertNotCompilable(jdkVersion, """
                class A {
                  g(): int {
                    return 1
                  }
                }
                class B extends A {
                  protected g(): int {
                    return 2
                  }
                }
                export function f(): int {
                  const a: A = new B();
                  return a.g()
                }""", "The method g of B cannot override the method of A, because its access is weaker");
        assertNotCompilable(jdkVersion, """
                class A {
                  g(): int {
                    return 1
                  }
                }
                class B extends A {
                  g(): string {
                    return "a"
                  }
                }
                export function f(): int {
                  const a: A = new B();
                  return a.g()
                }""", "The method g of B cannot override the method of A, because its result String does not fit int");
        assertNotCompilable(jdkVersion, """
                class A {
                  static g(): int {
                    return 1
                  }
                }
                class B extends A {
                  g(): int {
                    return 2
                  }
                }
                export function f(): int {
                  return new B().g()+A.g()
                }""", "The method g of B cannot override the method of A, because the other one is static");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIndexSignaturesOfClasses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Bag {
                  [k: string]: any;
                  a: int = 1
                }
                export function f(): int {
                  const b = new Bag();
                  b.b = 2;
                  return b.a+(b.b as int)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Bag {
                  [k: string]: int
                }
                export function f(): int {
                  const b = new Bag();
                  b["b"] = 2;
                  return b["b"]
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Bag {
                  [k: string]: number|string;
                  n: number = 1
                }
                export function f(): Object {
                  const b = new Bag();
                  b["x"] = 2.5;
                  b.y = "q";
                  const k: Array<string> = [];
                  for (const i in b)k.push(i);
                  return k.join()+JSON.stringify(b)+((b.x as number)*2)
                }""")).isEqualTo("n,x,y{\"n\":1,\"x\":2.5,\"y\":\"q\"}5");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Bag {
                  [k: string]: any;
                  a: int = 1
                }
                export function f(): Object {
                  const b = new Bag();
                  b.b = 2;
                  b["c"] = "x";
                  const r: Array<string> = [];
                  for (const k in b)r.push(k);
                  return r.join()+JSON.stringify(b)+("b" in b)+("z" in b)+b["a"]
                }""")).isEqualTo("a,b,c{\"a\":1,\"b\":2,\"c\":\"x\"}truefalse1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  [k: string]: int
                }
                class Bag implements I {
                  [k: string]: int
                }
                export function f(): int {
                  const b: I = new Bag();
                  b.q = 4;
                  return b["q"]+b.q
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  [k: string]: int
                }
                class Bag {
                  [k: string]: int
                }
                export function f(): int {
                  const b: I = new Bag();
                  b.q = 4;
                  return b["q"]+b.q
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Bag {
                  [k: string]: any;
                  n: int = 0;
                  add(k: string, v: int): this {
                    this[k] = v;
                    this.n++;
                    return this
                  }
                }
                export function f(): Object {
                  const b = new Bag().add("p", 3).add("q", 4);
                  delete b.p;
                  return [b.n, b.p, b.q, b.p === undefined]
                }""")).hasToString("[2, null, 4, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  [k: string]: any
                }
                class B extends A {
                  z: int = 5
                }
                export function f(): Object {
                  const b = new B();
                  b.w = 1;
                  const o = {...b};
                  return JSON.stringify(o)
                }""")).isEqualTo("{\"z\":5,\"w\":1}");
        assertNotCompilable(jdkVersion, """
                class Bag {
                  static [k: string]: any
                }
                export function f(): int {
                  return 1
                }""", "Static index signatures are not supported");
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
    public void testMembersOfUnknownTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 1
                }
                export function f(): int {
                  const l = [new A(), new A()];
                  let s: int = 0;
                  for (const a of l) {
                    s += a.v
                  }
                  return s
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 1
                }
                function g(o: any): Object {
                  return o.v
                }
                export function f(): Object {
                  return g(new A())
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 1
                }
                export function f(): Object {
                  const o: any = new A();
                  o.v = 2;
                  return o.v
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  get v(): int {
                    return 1
                  }
                }
                export function f(): Object {
                  const o: any = new A();
                  return o.v
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 1
                }
                export function f(): Object {
                  const m = {a: new A()};
                  return m.a.v
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: int
                }
                export function f(): Object {
                  const p: P = {x: 1};
                  const o: any = p;
                  return o.x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  code: int = 5
                }
                export function f(): int {
                  try {
                    throw new E1("x")
                  } catch (e: any) {
                    return e.code
                  }
                }""")).isEqualTo(5);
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
    public void testMissingMembersOfInstances(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 1
                }
                export function f(): boolean {
                  const a: any = new A();
                  return a.w === undefined
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number
                }
                export function f(): Object {
                  const p: P = {x: 1};
                  return (p as any).y ?? "none"
                }""")).isEqualTo("none");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface O {
                  a: number
                }
                export function f(): Object {
                  const o: O = {a: 1};
                  const p: any = o;
                  return [p.a, p.zz === undefined, p.zz?.y === undefined, typeof p.zz]
                }""")).hasToString("[1.0, true, true, object]");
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
    public void testNamesOfDynamicMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class C {
                  x = 1;
                  getX(): number {
                    return 7;
                  }
                }
                function f() {
                  let c = new C();
                  let p: P = c;
                  return c.x + ":" + p.x + ":" + JSON.stringify(c);
                }""")).isEqualTo("1:1:{\"x\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  x = 1;
                  setX(v: int): void {
                    this.x = v + 10;
                  }
                }
                function f() {
                  let p = new P();
                  let q: any = p;
                  q.x = 3;
                  return p.x;
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  "get foo": string;
                }
                function f() {
                  let p: X = { "get foo": "yes" };
                  return JSON.stringify(p);
                }""")).isEqualTo("{\"get foo\":\"yes\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  "get foo": string;
                  "set foo": number;
                  foo: string;
                }
                function f() {
                  let p: P = {
                    "get foo": "yes",
                    "set foo": 4,
                    get foo() {
                      return "real";
                    },
                  };
                  let s = "";
                  for (let k in p) s += k + ";";
                  return s + JSON.stringify(p) + JSON.stringify({ ...p });
                }"""))
                .isEqualTo("get foo;set foo;foo;{\"get foo\":\"yes\",\"set foo\":4,\"foo\":\"real\"}{\"get foo\":\"yes\","
                        + "\"set foo\":4,\"foo\":\"real\"}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x = 1;
                  y?: number;
                  getY() {
                    return 9;
                  }
                  setX(v: int) {
                    this.x = -v;
                  }
                }
                function f() {
                  let c = new C();
                  let q: any = c;
                  q.x = 3;
                  q.y = 4;
                  return [c.x, c.y, q.x, q.y, JSON.stringify(c), "getY" in q, "Y" in q].join();
                }""")).isEqualTo("3,4,3,4,{\"x\":3,\"y\":4},true,false");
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
    public void testPrivateNamesOfOtherClasses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                }
                class C {
                  x = 1;
                  #id = 2;
                  static is(o: any) {
                    return #id in o;
                  }
                }
                function f() {
                  let p: P = new C();
                  return C.is(p) + ":" + (p instanceof C);
                }""")).isEqualTo("true:true");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  static #id = 2;
                  static is(o: any) {
                    return #id in o;
                  }
                }
                function f() {
                  return C.is(new C());
                }""")).isEqualTo(false);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                class C {
                  #id = 2;
                  static is(o: any) {
                    return #id in o;
                  }
                }
                function f() {
                  return C.is(null);
                }"""))
                .isInstanceOf(JsTypeError.class).hasMessage("Cannot use 'in' to search for a private member in null");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  #id = 2;
                  static #s = 1;
                  static is(o: any) {
                    return #id in o;
                  }
                  static st(o: any) {
                    return #s in o;
                  }
                  #m() {}
                  hm(o: any) {
                    return #m in o;
                  }
                  get #g() {
                    return 1;
                  }
                  hg(o: any) {
                    return #g in o;
                  }
                }
                class D extends C {}
                function f() {
                  let r = "";
                  try {
                    C.is(5);
                  } catch (e) {
                    r = "te";
                  }
                  return [C.is(new D()), C.is({}), C.st(new C()), new C().hm(new D()), new C().hg({}), r].join();
                }""")).isEqualTo("true,false,false,true,false,te");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPrivateSetters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  get x(): int {
                    return 1
                  }
                  private set x(v: int) {}
                }
                export function f(): int {
                  return new A().x
                }""")).isEqualTo(1);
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
    public void testRedeclaredFields(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: string = "A";
                  hi(): string {
                    return this.n
                  }
                }
                class B extends A {
                  n: string = "B"
                }
                export function f(): string {
                  return new B().hi()
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: string = "A"
                }
                class B extends A {
                  n: string = "B"
                }
                export function f(): string {
                  const a: A = new B();
                  return a.n
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class A {
                  abstract n: string;
                  hi(): string {
                    return this.n
                  }
                }
                class B extends A {
                  n: string = "B"
                }
                export function f(): string {
                  return new B().hi()
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class A {
                  abstract x: int;
                  d(): int {
                    return this.x+1
                  }
                }
                class B extends A {
                  x: int = 6
                }
                export function f(): int {
                  return new B().d()
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  constructor(public n: string) {}
                  hi(): string {
                    return this.n
                  }
                }
                class B extends A {
                  constructor(public n: string) {
                    super("A")
                  }
                }
                export function f(): string {
                  return new B("B").hi()
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  n: string = "A"
                }
                class B extends A {
                  n: string = "B"
                }
                function g(a: A): void {
                  a.n = "c"
                }
                export function f(): string {
                  const b = new B();
                  g(b);
                  return b.n
                }""")).isEqualTo("c");
        assertNotCompilable(jdkVersion, """
                class A {
                  n: string = "A";
                  hi(): string {
                    return this.n
                  }
                }
                class B extends A {
                  get n(): string {
                    return "B"
                  }
                }
                export function f(): string {
                  return new B().hi()
                }""", "The field n of A cannot be overridden by a method or an accessor in B, because every instance has the field");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  x: int = 1
                }
                class B extends A {
                  x: int;
                }
                export function f(): Object {
                  const b = new B();
                  b.x = 3;
                  return (b as A).x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Animal {
                  name: string = "x";
                  speak(): string {
                    return "..."
                  }
                }
                class Dog extends Animal {
                  name: string = "Rex";
                  speak(): string {
                    return this.name+" barks"
                  }
                }
                export function f(): Object {
                  const a: Array<Animal> = [new Animal(), new Dog()];
                  return a.map(x => x.name+":"+x.speak()).join()
                }""")).isEqualTo("x:...,Rex:Rex barks");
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
    public void testSettersWithoutParameter(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class A {
                  set x() {}
                }
                export function f(): int {
                  new A().x = 1;
                  return 1
                }""", "The setter x needs exactly one parameter");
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

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSuperCallsWithParentheses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(x: int = 1): int {
                    return x
                  }
                }
                class B extends A {
                  m(x: int = 1): int {
                    return 5+super.m!(x)
                  }
                }
                export function f(): Object {
                  return new B().m(2)
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(x: int = 1): int {
                    return x
                  }
                }
                class B extends A {
                  m(x: int = 1): int {
                    return 5+(super.m)(x)
                  }
                }
                export function f(): Object {
                  return new B().m(2)
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static s(x: int): int {
                    return x
                  }
                  get g(): int {
                    return 7
                  }
                  m(): string {
                    return "A"
                  }
                }
                class B extends A {
                  static s(x: int): int {
                    return 1+(super.s)!(x)
                  }
                  get g(): int {
                    return 1+super.g!
                  }
                  m(): string {
                    const h = () => (super.m!)()+super.m!();
                    return h()
                  }
                }
                export function f(): Object {
                  const b = new B();
                  return [B.s(2), b.g, b.m()]
                }""")).hasToString("[3, 8, AA]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypedConstantMemberNames(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const KEY: String = "id";
                interface Row {
                  [KEY]: int;
                }
                function f() {
                  const r: Row = { [KEY]: 5 };
                  return r.id;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                const KEY: String = "id";
                class Row {
                  [KEY]: int = 5;
                }
                function f() {
                  return new Row().id;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace Fields {
                  export const KEY: String = "value";
                  export interface Row { [KEY]: int; }
                }
                function f() {
                  const row: Fields.Row = { value: 3 };
                  return row.value;
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUnknownMembersOfInstances(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  v: int = 1
                }
                export function f(): Object {
                  const a: any = new A();
                  return [a.v, a.w, a["x"]]
                }""")).hasToString("[1, null, null]");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                class A {
                  v: int = 1
                }
                export function f(): Object {
                  const a: any = new A();
                  a.w = 4;
                  return a.w
                }""")).hasMessage("Cannot set member w, because A has no such member that can be assigned");
    }
}
