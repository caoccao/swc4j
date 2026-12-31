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

import com.caoccao.swc4j.exceptions.JsRangeError;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.Timeout;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import java.util.List;

/**
 * Tests for declared, inferred and narrowed types in compiled programs.
 */
public class TestByteCodeCompilerTypes extends BaseTestCompilePrograms {

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAddedMembersOfInferredObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = { x: int };
                function use(a: T) {
                  return a.x;
                }
                function f() {
                  const a = {};
                  a.x = 1;
                  return use(a);
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                type T = { x: int };
                function use(a: T) {
                  return a.x;
                }
                function f() {
                  const a = {};
                  a.x = 2;
                  delete a.x;
                  return use(a);
                }""", "do not fit the required object type");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAliasedConditions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number) {
                  const a = typeof x === "string";
                  const b = a;
                  return b ? x.toUpperCase() : x / 2;
                }
                function f() {
                  return g("yes");
                }""")).isEqualTo("YES");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number) {
                  const a = typeof x === "string";
                  if (a) return x.toUpperCase();
                  x = 1;
                  return "no";
                }
                function f() {
                  return g("yes");
                }""")).isEqualTo("YES");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number | boolean) {
                  const a = typeof x === "string";
                  const b = a;
                  const c = !b;
                  if (c) return "no" + (typeof x === "number" ? x / 2 : x);
                  return x.toUpperCase();
                }
                function f() {
                  return [g("a"), g(5), g(true)].join();
                }""")).isEqualTo("A,no2.5,notrue");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number) {
                  const a = typeof x === "string";
                  for (let i = 0; i < 2; i++) if (a) { if (i === 1) return "L" + x; }
                  return x + "";
                }
                function f() {
                  return g("a") + g(2);
                }""")).isEqualTo("La2");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAnnotatedPatterns(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const {size}: {size: Array<number>} = {size: [1]};
                  return size[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const {p}: {p: {x: number}} = {p: {x: 1}};
                  return p.x/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number
                }
                export function f(): number {
                  const {p}: {p: P} = {p: {x: 1}};
                  return p.x
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  size(): number
                }
                export function f(): number {
                  const {p}: {p: P} = {p: {size: () => 1}};
                  return p.size()
                }""")).isEqualTo(1.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const {a, b}: {a: number, b: Array<string>} = {a: 1, b: ["x"]};
                  const [p, q]: [number, string] = [1, "z"];
                  return a/2+b.join()+p/2+q.toUpperCase()
                }""")).isEqualTo("0.5x0.5Z");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAnyAndUnknownAsLists(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: unknown): string {
                  if (Array.isArray(x))return x.map(y => y+"!").join();
                  return ""
                }
                export function f(): string {
                  return g([1, 2])
                }""")).isEqualTo("1!,2!");
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(x: any): int {
                  if (Array.isArray(x)) {
                    x.push(1);
                    return x.length
                  }
                  return 0
                }
                export function f(): int {
                  return add([1, 2])
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function len(x: string|string[]): number {
                  if (Array.isArray(x)) {
                    let n = 0;
                    for (const s of x)n += s.length;
                    return n
                  }
                  return x.length
                }
                export function f(): Object {
                  return [len("abc"), len(["ab", "c", "d"])]
                }""")).hasToString("[3.0, 4.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function deep(x: unknown): number {
                  if (Array.isArray(x)) {
                    let d = 0;
                    for (const y of x) {
                      const n = deep(y);
                      if (n>d)d = n
                    }
                    return d+1
                  }
                  return 0
                }
                export function f(): Object {
                  return [deep([1, [2, [3]]]), deep("a"), deep([])]
                }""")).hasToString("[3.0, 0.0, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function kind(x: unknown): string {
                  if (x === null)return "null";
                  if (Array.isArray(x))return "arr"+x.length;
                  switch (typeof x) {
                    case "string": return "s"+x.length;
                    case "number": return "n"+(x+1);
                    case "boolean": return "b";
                    default: return "o"
                  }
                }
                export function f(): Object {
                  return [null, [1, 2], "ab", 4, true, {a: 1}].map(x => kind(x)).join()
                }""")).isEqualTo("null,arr2,s2,n5,b,o");
        Assertions.assertThat(run(jdkVersion, "$", """
                function deep(x: any): number {
                  if (Array.isArray(x)) {
                    let m = 0;
                    for (const y of x)m = max(m, deep(y));
                    return m+1
                  }
                  return 0
                }
                function max(a: number, b: number): number {
                  return a>b?a: b
                }
                export function f(): Object {
                  return [deep([1, [2, [3]], []]), deep(5)]
                }""")).hasToString("[3.0, 0.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function flat(x: any): Array<number> {
                  return Array.isArray(x)?x.reduce((a: Array<number>, y: any) => a.concat(flat(y)), [] as Array<number>): [x]
                }
                export function f(): Object {
                  return flat([1, [2, [3.5]], []]).join()
                }""")).isEqualTo("1,2,3.5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testArgumentInferenceFromFunctionAndObjectMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function collect<T>(length: (item: T) => int): Array<T> {
                  return [];
                }
                function f() {
                  const list = collect(function (text: String) {
                    return text.length;
                  });
                  list.push("a");
                  return list[0].toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Source<T> = { next(): T };
                class Words {
                  next() {
                    return "a";
                  }
                }
                function take<T>(source: Source<T>): T {
                  return source.next();
                }
                function f() {
                  return take(new Words()).toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testArgumentsOfUnionCalls(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: { v: int }, b: int) {
                    return a.v * 10 + b;
                  }
                }
                class B {
                  m(a: { v: int }, b: int) {
                    return a.v * 10 + b;
                  }
                }
                function g(x: A | B) {
                  let n = 0;
                  return x.m({ v: ++n }, ++n);
                }
                function f() {
                  return g(new A());
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: Array<int>, b: int) {
                    return a[0] * 10 + b;
                  }
                }
                class B {
                  m(a: Array<int>, b: int) {
                    return a[0] * 10 + b;
                  }
                }
                function g(x: A | B) {
                  let n = 0;
                  return x.m([++n], ++n);
                }
                function f() {
                  return g(new A());
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: int, b: int) {
                    return a * 10 + b;
                  }
                }
                class B {
                  m(a: int, b: int) {
                    return a * 10 + b;
                  }
                }
                function g(x: A | B) {
                  let n = 0;
                  let $argument4 = 8;
                  return x.m(++n, $argument4);
                }
                function f() {
                  return g(new A());
                }""")).isEqualTo(18);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: { v: int }, b: int[], c: int) {
                    return "A" + a.v + b[0] + c;
                  }
                }
                class B {
                  m(a: { v: int }, b: int[], c: int) {
                    return "B" + a.v + b[0] + c;
                  }
                }
                function g(x: A | B) {
                  let n = 0;
                  return x.m({ v: ++n }, [++n], ++n) + x.m({ v: n++ }, [n], n);
                }
                function f() {
                  return g(new A()) + g(new B());
                }""")).isEqualTo("A123A344B123B344");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: () => number, b: int) {
                    return a() + b;
                  }
                }
                class B {
                  m(a: () => number, b: int) {
                    return a() * b;
                  }
                }
                function g(x: A | B) {
                  let n = 1;
                  return x.m(() => n * 10, ++n);
                }
                function f() {
                  return g(new A()) + ":" + g(new B());
                }""")).isEqualTo("22:40");
    }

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
    public void testCallbackResultsBeyondInterfaceBounds(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Row {
                  id: int;
                }
                function rows<T extends Row>(count: int, create: (index: int) => T): Array<T> {
                  const list: Array<T> = [];
                  for (let i = 0; i < count; i++) list.push(create(i));
                  return list;
                }
                function f() {
                  return rows(2, (index) => ({ id: index, tag: "t" + index })).map((row) => row.tag + row.id)
                    .join();
                }""")).isEqualTo("t00,t11");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options {
                  ratio: double;
                }
                function create<T extends Options>(factory: () => T): T {
                  return factory();
                }
                function f() {
                  return create(() => ({ ratio: 2.5 })).ratio;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options {
                  ratio: double;
                }
                class Lazy<T extends Options> {
                  constructor(private readonly create: () => T) {}
                  get(): T {
                    return this.create();
                  }
                }
                function f() {
                  return new Lazy(() => ({ ratio: 2.5, name: "a" })).get().name;
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCircularTypeDependencies(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface TreeNode<C = TreeNode> {
                  id: int;
                  child?: C;
                }
                function f() {
                  const node: TreeNode = { id: 5 };
                  return node.id;
                }""",
                "The default type of C refers to itself");
        assertNotCompilable(jdkVersion, """
                function pick<T extends U, U extends T>(first: T, second: U): T {
                  return first;
                }
                function f() {
                  return pick(1, 2);
                }""",
                "Circular constraint on type parameter T");
        assertNotCompilable(jdkVersion, """
                type Row = { value: Row["value"] };
                function f() {
                  const row: Row = { value: 5 };
                  return row.value;
                }""",
                "Circular indexed access type");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testClassAndRecordIntersections(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: String;
                }
                class Shape {
                  readonly sides: int = 4;
                }
                class Square extends Shape {
                  readonly name: String = "a";
                }
                function show(shape: Shape & Named): String {
                  return shape.name + shape.sides;
                }
                function f() {
                  return show(new Square());
                }""")).isEqualTo("a4");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Point {
                  a: int;
                }
                function f() {
                  const point: Point & Record<String, int> = { a: 1, z: 5 };
                  return point.a + point["z"];
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Runnable } from "java.lang";
                interface Counter {
                  count: int;
                }
                function f() {
                  let total = 0;
                  const task: Counter & Runnable = {
                    count: 2,
                    run() {
                      total += this.count;
                    },
                  };
                  task.run();
                  return total;
                }""")).isEqualTo(2);
        assertNotCompilable(jdkVersion, """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                class Item implements HasId {
                  id = 1;
                }
                function show(entity: HasId & Named): String {
                  return entity.name;
                }
                function f() {
                  return show(new Item());
                }""",
                "Type Item cannot be converted to Named");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named { label(): String; }
                class Shape { sides = 4; }
                class Square extends Shape {
                  label() { return "square"; }
                }
                function show(value: Shape & Named) {
                  return value.label().toUpperCase();
                }
                function f() {
                  return show(new Square());
                }""")).isEqualTo("SQUARE");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testClosedKeyConstraints(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function get<T, K extends keyof T>(x: T, k: K): T[K] {
                  return x[k];
                }
                function f() {
                  return get({ a: "s" }, "b");
                }""",
                "Invalid literal argument for K");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCommonMembersAfterPredicates(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Ident = { id: int };
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                type A = { name: string; id: int };
                type B = { name: string; other: int };
                function read(x: A | B) {
                  if (has(x)) return x.name.toUpperCase();
                  return "";
                }
                function f() {
                  return read({ name: "a", id: 2 });
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Ident = { id: int };
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                type A = { name: string; id: int };
                type B = { name: string; other: int };
                function read(x: Array<A | B>) {
                  return x.filter(has).map((a) => a.name.toUpperCase());
                }
                function f() {
                  return read([{ name: "a", id: 2 }, { name: "b", other: 1 }]);
                }""")).hasToString("[A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Ident = { id: int };
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                class User {
                  id = 2;
                  name = "a";
                }
                class Other {
                  name = "b";
                }
                function read(x: User | Other) {
                  return has(x) ? x.name.toUpperCase() : "";
                }
                function f() {
                  return read(new User());
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Ident = { id: int };
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                type A = { name: string; id: int };
                type B = { name: string; id: int; other: int };
                function read(x: A | B) {
                  if (has(x)) return x.name.toUpperCase();
                  return "";
                }
                function f() {
                  return read({ name: "a", id: 2 });
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCommonMembersOfInferredUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Dog {
                  name = "rex";
                  speak(): String {
                    return "woof";
                  }
                }
                class Cat {
                  name = "tom";
                  speak(): String {
                    return "meow";
                  }
                }
                function choose(dog: boolean) {
                  return dog ? new Dog() : new Cat();
                }
                function f() {
                  return choose(true).speak() + choose(false).name.toUpperCase();
                }""")).isEqualTo("woofTOM");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Dog {
                  name = "rex";
                }
                class Cat {
                  name = "tom";
                }
                function f() {
                  return [new Dog(), new Cat()].map((pet) => pet.name.toUpperCase()).join();
                }""")).isEqualTo("REX,TOM");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                  id: int;
                }
                type Guest = { name: String };
                function f() {
                  const user: User = { name: "a", id: 1 };
                  const guest: Guest = { name: "b" };
                  const known: boolean = 1 < 2;
                  const person = known ? user : guest;
                  return person.name.toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCompatibleRecursiveArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Tree<T> = { value: T; children: Array<Tree<T>> };
                type Named = { name: String };
                type File = { name: String; size: int };
                function names(tree: Tree<Named>): String {
                  return tree.value.name + tree.children.map(names).join("");
                }
                function f() {
                  const root: Tree<File> = {
                    value: { name: "a", size: 1 },
                    children: [{ value: { name: "b", size: 2 }, children: [] }],
                  };
                  return names(root);
                }""")).isEqualTo("ab");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Tree<T> = { value: T; children: Array<Tree<T>> };
                function count(tree: Tree<any>): int {
                  return 1 + tree.children.reduce((sum, child) => sum + count(child), 0);
                }
                function f() {
                  const root: Tree<String> = { value: "a", children: [{ value: "b", children: [] }] };
                  return count(root);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Chain<T> = { head: T; tail: Chain<T> | null };
                function sum(chain: Chain<double> | null): double {
                  return chain === null ? 0 : chain.head / 2 + sum(chain.tail);
                }
                function f() {
                  const chain: Chain<int> = { head: 1, tail: { head: 2, tail: null } };
                  return sum(chain);
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Chain<T> = { head: T; tail: Chain<T> | null };
                type Words = { head: String; tail: Words | null };
                function join(words: Words | null): String {
                  return words === null ? "" : words.head + join(words.tail);
                }
                function f() {
                  const chain: Chain<String> = { head: "a", tail: { head: "b", tail: null } };
                  return join(chain);
                }""")).isEqualTo("ab");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComputedAccessWithInferredKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Node1 {
                  left: Node1 | null = null;
                  right: Node1 | null = null;
                  depth(): int {
                    return 1;
                  }
                  child(isLeft: boolean): int {
                    const side = isLeft ? "left" : "right";
                    const c = this[side];
                    return c ? c.depth() : 0;
                  }
                }
                function f() {
                  const n = new Node1();
                  n.left = new Node1();
                  return [n.child(true), n.child(false)];
                }""")).hasToString("[1, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const moves = { up: (n: int) => n + 1, down: (n: int) => n - 1 };
                function move(isUp: boolean): int {
                  const name = isUp ? "up" : "down";
                  return moves[name](5);
                }
                function f() {
                  return [move(true), move(false)];
                }""")).hasToString("[6, 4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Side = "left" | "right";
                const flip = (s: Side) => s === "left" ? "right" : "left";
                const TEXT = { left: "l", right: "r" };
                function f() {
                  return TEXT[flip("left")].toUpperCase();
                }""")).isEqualTo("R");
        Assertions.assertThat(run(jdkVersion, "$", """
                const TEXT = { left: "l", right: "r" };
                function f() {
                  return (["left", "right"] as const).map((s) => TEXT[s].toUpperCase());
                }""")).hasToString("[L, R]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComputedPropertiesAfterSpreads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type State = { count: int; name: String };
                function update(state: State, key: String, value: any): State {
                  const next = { ...state, [key]: value };
                  return next;
                }
                function f() {
                  const state = update({ count: 1, name: "x" }, "count", 5);
                  return [state.count, state.name];
                }""")).isEqualTo(List.of(5, "x"));
        Assertions.assertThat(run(jdkVersion, "$", """
                type State = { count: int; name: String };
                class Store {
                  constructor(private state: State) {}
                  private with(key: String, value: any) {
                    return { ...this.state, [key]: value };
                  }
                  set(key: String, value: any): int {
                    this.state = this.with(key, value);
                    return this.state.count;
                  }
                }
                function f() {
                  return new Store({ count: 1, name: "x" }).set("count", 7);
                }""")).isEqualTo(7);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConditionsInConstants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  run(): string {
                    return "A"
                  }
                }
                class B {}
                function g(x: A|B): string {
                  const isA = x instanceof A;
                  if (isA)return x.run();
                  return ""
                }
                export function f(): string {
                  return g(new A())
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  static v: string|number = "a"
                }
                export function f(): string {
                  return typeof C.v === "string"?C.v.toUpperCase(): ""
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace N {
                  export let v: string|number = "a"
                }
                export function f(): string {
                  return typeof N.v === "string"?N.v.toUpperCase(): ""
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number|null): string {
                  const isS = typeof x === "string";
                  const isN = typeof x === "number";
                  if (isS)return x.toUpperCase();
                  if (isN)return ""+x/2;
                  return "-"
                }
                export function f(): Object {
                  return g("a")+g(1)+g(null)
                }""")).isEqualTo("A0.5-");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Cache {
                  static v: string|number|null = null;
                  static get(): string {
                    if (typeof Cache.v === "string")return Cache.v.toUpperCase();
                    if (typeof Cache.v === "number")return ""+Cache.v/2;
                    return "none"
                  }
                }
                export function f(): Object {
                  const r = [Cache.get()];
                  Cache.v = "q";
                  r.push(Cache.get());
                  Cache.v = 1;
                  r.push(Cache.get());
                  return r.join()
                }""")).isEqualTo("none,Q,0.5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConditionsInConstantsWithClosures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Array<number> = [];
                  for (const o of [1, 2, 3]) {
                    const v: boolean = [2, 3].includes(o);
                    const g = (): string => v?"y": "n";
                    r.push(g() === "y"?o: 0)
                  }
                  return r
                }""")).hasToString("[0.0, 2.0, 3.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x: string|number = ("ab" as string|number);
                  const s = typeof x === "string";
                  const g = () => s?1: 2;
                  return g()
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x: string|number = ("ab" as string|number);
                  const s = typeof x === "string";
                  const g = () => s?x.length: 0;
                  return g()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x: string|number = ("ab" as string|number);
                  const k = 3;
                  const s = typeof x === "string" && k>2;
                  const g = () => {
                    if (s)return 1;
                    return 0
                  };
                  return [g(), (() => (() => s?"a": "b")())()]
                }""")).hasToString("[1, a]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function h(o: {a?: number}): Object {
                  const has = o.a !== undefined;
                  const l = [1, 2].map(i => has?i: -i);
                  const m = [1].filter(() => !has);
                  return [l, m.length]
                }
                export function f(): Object {
                  return [h({a: 1}), h({})]
                }""")).hasToString("[[[1, 2], 0], [[-1, -2], 1]]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  constructor(private v: number|null) {}
                  g(): string {
                    const n = this.v === null;
                    const t = () => n?"null": "v";
                    while (!n && this.v !== 5)this.v = 5;
                    return t()+this.v
                  }
                }
                export function f(): Object {
                  return [new A(1).g(), new A(null).g()]
                }""")).hasToString("[v5, nullnull]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type R = {ok: true, v: number}| {
                  ok: false, e: string
                };
                function h(r: R): string {
                  const ok = r.ok;
                  const g = () => ok?"+": "-";
                  if (ok)return g()+r.v/2;
                  return g()+r.e.toUpperCase()
                }
                export function f(): Object {
                  return [h({ok: true, v: 1}), h({ok: false, e: "x"})]
                }""")).hasToString("[+0.5, -X]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const n = 5;
                  const big = n>3;
                  const d = big?"b": "s";
                  switch (d) {
                    case "b": {
                      const q = () => big && d;
                      return q()
                    }
                    default: return 0
                  }
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConflictingAncestorArguments(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                interface P<T> {
                  x: T;
                }
                interface Q extends P<string> {}
                interface R extends P<number> {}
                interface B extends Q, R {}
                function f() {
                  let b: B = { x: "abc" };
                  let q: R = b;
                  return q.x / 2;
                }""");
        assertNotCompilable(jdkVersion, """
                interface P<T> {
                  x: T;
                }
                interface Q extends P<string> {}
                interface R extends P<number> {}
                class B implements Q, R {
                  x = "abc";
                }
                function f() {
                  let b: B = new B();
                  let q: R = b;
                  return q.x / 2;
                }""");
        assertNotCompilable(jdkVersion, """
                import { Comparable } from "java.lang";
                interface P extends Comparable<string> {}
                interface Q extends Comparable<int> {}
                interface B extends P, Q {}
                function f() {
                  return 1;
                }""");
        assertNotCompilable(jdkVersion, """
                interface A<T> {
                  x: T;
                }
                function f() {
                  let p: A<number, string> = { x: 5 };
                  return p.x / 2;
                }""");
        assertNotCompilable(jdkVersion, """
                class P<T> {}
                function f() {
                  let b = new P<string, int>();
                  return 1;
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstTupleElementsAndSpreads(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [{ a: 1 }] as const;
                  x[0].a = 3;
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [[1]] as const;
                  x[0].push(2);
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let a = [1, 2] as const;
                  let x = [...a] satisfies [int];
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [5] satisfies [];
                  return JSON.stringify(x);
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantAssertions(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = { x: 5 } as const;
                  x.x = 3;
                  return x.x;
                }""", "Cannot change x.x, because its object is read-only");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [1, 2] as const;
                  x[0] = 4;
                  return x[0];
                }""", "Cannot change x[0], because its object is read-only");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [1, 2] as const;
                  x.push(3);
                  return x.length;
                }""", "push() cannot change x, because it is read-only");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const o = { a: 1, b: { c: [1, 2] } } as const;
                  const t = [1, "a", true] as const;
                  const [x, y] = t;
                  return [o.a, o.b.c[1], t[1], t.length, x, y, t.map((v) => v + "").join("-"), [...o.b.c, 3].length]
                    .join();
                }""")).isEqualTo("1,2,a,3,1,a,1-a-true,3");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConsumerTypeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Named = { name: String };
                type User = { id: int; name: String };
                interface Order<T> {
                  compare(a: T, b: T): int;
                }
                const byName: Order<Named> = { compare: (a, b) => a.name < b.name ? -1 : 1 };
                function sort(users: Array<User>, order: Order<User>): String {
                  return users.sort((a, b) => order.compare(a, b)).map((user) => user.id).join();
                }
                function f() {
                  return sort([{ id: 1, name: "b" }, { id: 2, name: "a" }], byName);
                }""")).isEqualTo("2,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Sink<T> {
                  constructor(private readonly output: (value: T) => void) {}
                  write(value: T): void {
                    this.output(value);
                  }
                }
                function f() {
                  let text = "";
                  const all: Sink<String | int> = new Sink<String | int>((value) => {
                    text += value;
                  });
                  const words: Sink<String> = all;
                  words.write("a");
                  return text;
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Event = { time: int };
                type Click = { time: int; x: int };
                interface Listener<T> {
                  handle(event: T): int;
                }
                class Clock implements Listener<Event> {
                  handle(event: Event): int {
                    return event.time;
                  }
                }
                function fire(listener: Listener<Click>): int {
                  return listener.handle({ time: 5, x: 1 });
                }
                function f() {
                  const clock: Listener<Event> = new Clock();
                  return fire(clock);
                }""")).isEqualTo(5);
        assertNotCompilable(jdkVersion, """
                interface Channel<T> { get(): T; put(value: T): void; }
                type Named = { name: String };
                type User = { name: String; id: int };
                function read(channel: Channel<Named>) {
                  const users: Channel<User> = channel;
                  return users.get().id;
                }""",
                "The type arguments do not fit");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testContextualCallbacksAssignedToOptionalProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { format?: (text: String) => String };
                function f() {
                  const options: Options = {};
                  options.format = (text) => text.toUpperCase();
                  return options.format("a");
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = { name: String };
                type Hooks = { onItem?: (item: Item, index: int) => String };
                function f() {
                  const hooks: Hooks = {};
                  hooks.onItem = (item, index) => item.name.toUpperCase() + index;
                  return hooks.onItem({ name: "a" }, 2);
                }""")).isEqualTo("A2");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testContextualLiteralBranches(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = (true ? [5] : [1]) satisfies [number];
                  return x[0] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = (true ? { a: 5 } : { a: 1 }) satisfies { a: number };
                  return x.a / 2;
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = (true ? [1, 2] : [1]) satisfies [int];
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = (true ? { a: 1 } : { b: 2 }) satisfies { a: int };
                  return JSON.stringify(x);
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testContextualNumbersInConstrainedLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { ratio: double };
                function normalize<T extends Options>(options: T): T {
                  return options;
                }
                function f() {
                  return normalize({ ratio: 5, name: "a" }).ratio / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Shape {
                  side: double;
                }
                class Holder<T extends Shape> {
                  constructor(readonly shape: T) {}
                }
                function f() {
                  return new Holder({ side: 5 }).shape.side / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { ratio: double };
                function first<T extends Options>(list: Array<T>): T {
                  return list[0];
                }
                function f() {
                  return first([{ ratio: 5 }]).ratio / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T extends { ratio: double }>(xs: Array<T>): T { return xs[0]; }
                function f() { return first([{ ratio: 5 }, { ratio: 7 }]).ratio / 2; }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeclaredPatternDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface X {
                  n: number;
                }
                interface Y {
                  m: number;
                }
                function mean({ p = { n: 5, m: 7 } }: { p?: X & Y }) {
                  return p.n / 2 + p.m / 2;
                }
                function f() {
                  return mean({});
                }""")).isEqualTo(6.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T> {
                  constructor(public v: T) {}
                  get(): T {
                    return this.v;
                  }
                }
                function f() {
                  const o: { p?: Box<(k: number) => { r: number }> } = {};
                  const { p = new Box<(k: number) => { r: number }>((k) => ({ r: k })) } = o;
                  return p.get()(5).r / 2;
                }""")).isEqualTo(2.5D);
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
    public void testDefaultedTypeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A<T, U = number> {
                  v: U;
                }
                interface B extends A<string> {}
                function f() {
                  let b: B = { v: 5 };
                  return b.v / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P<T, U = T> {
                  x: U;
                }
                function f() {
                  let b: P<number> = { x: 5 };
                  return b.x / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A<T, U = T> {
                  v: U;
                  constructor(v: U) {
                    this.v = v;
                  }
                }
                function f() {
                  let a = new A<number>(5);
                  return a.v / 2;
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                interface A<T, U = number> {
                  v: U;
                }
                interface B extends A<string> {}
                function f() {
                  let b: B = { v: "abc" };
                  return b.v;
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A<T, U = number> {
                  v: U;
                }
                interface B extends A<string>, A<string, number> {}
                function f() {
                  let b: B = { v: 5 };
                  return b.v / 2;
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultsAfterTypeArgumentInference(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Store<T = double> {
                  value: T | null = null;
                  set(value: T): this {
                    this.value = value;
                    return this;
                  }
                }
                function f() {
                  const store = new Store();
                  return store.set(5).value! / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Queue<T = String> {
                  items: Array<T> = [];
                  add(item: T): this {
                    this.items.push(item);
                    return this;
                  }
                }
                function f() {
                  return new Queue().add("a").items[0].toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Table<K = String, V = double> {
                  readonly rows: Record<String, V> = {};
                  put(key: String, value: V): this {
                    this.rows[key] = value;
                    return this;
                  }
                }
                class Report {
                  table = new Table();
                  half(): double {
                    return this.table.put("a", 5).rows["a"] / 2;
                  }
                }
                function f() {
                  return new Report().half();
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function create<T = String>(...items: T[]): Array<T> {
                  return [...items];
                }
                function f() {
                  const names = create();
                  names.push("a");
                  return names[0].toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDependentAliasDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Page<T, U = Array<T>> = { first: T; rest: U };
                function f() {
                  const p: Page<number> = { first: 5, rest: [7] };
                  return [p.first / 2, p.rest[0] / 2];
                }""")).hasToString("[2.5, 3.5]");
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
    public void testElementsWithObjectTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string;n: number};
                export function f(): Object {
                  const a: Array<Item> = [{title: "a", n: 1}];
                  const b = [...a, {title: "b", n: 3}];
                  return b.map(t => t.n/2)
                }""")).hasToString("[0.5, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string};
                export function f(): string {
                  const a: Array<Item> = [{title: "a"}];
                  const b = [...a, {title: "b"}];
                  return b.map(t => t.title.toUpperCase()).join()
                }""")).isEqualTo("A,B");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string};
                export function f(): string {
                  const a: Array<Item> = [{title: "a"}];
                  const b = [...a];
                  return b[0].title.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string;n: number};
                export function f(): Object {
                  const a: Array<Item> = [{title: "a", n: 1}];
                  return a.concat([{title: "b", n: 3}]).map(t => t.n/2)
                }""")).hasToString("[0.5, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string};
                function last<X>(l: Array<X>): X {
                  return l[l.length-1]
                }
                export function f(): string {
                  const a: Array<Item> = [{title: "a"}];
                  return last(a).title.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string};
                export function f(): string {
                  const item: Item = {title: "a"};
                  const o = {item, n: 1};
                  return o.item.title.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string};
                export function f(): string {
                  const a: Array<Item> = [{title: "a"}];
                  return a.map(t => ({t, n: 1}))[0].t.title.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = {title: string};
                export function f(): string {
                  const a: Array<Item> = [{title: "a"}];
                  return Array.from(a)[0].title.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type I = {t: string, n: number};
                export function f(): Object {
                  const a: Array<I> = [{t: "a", n: 1}];
                  const b = [...a, {t: "b", n: 3}];
                  const c = a.concat({t: "c", n: 5});
                  const d = [{t: "z", n: 7}, ...b];
                  return [b.map(x => x.n/2).join(), c[1].t.toUpperCase(), d.map(x => x.t.toUpperCase()).join(""), d[0].n/2]
                }""")).hasToString("[0.5,1.5, C, ZAB, 3.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const l = [{n: "b", a: 2}, {n: "a", a: 2}, {n: "c", a: 1}];
                  l.sort((x, y) => x.a-y.a || (x.n<y.n?-1: 1));
                  return l.map(({n, a}) => n+a).join()
                }""")).isEqualTo("c1,a2,b2");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEmptySourcesForOptionalObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = { x?: int };
                function use(a: T) {
                  return a.x ?? 42;
                }
                function f() {
                  const a = {};
                  return use(a);
                }""")).isEqualTo(42);
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = { x?: int };
                function use(a: T) {
                  return a.x ?? 42;
                }
                class A {}
                function f() {
                  return use(new A());
                }""")).isEqualTo(42);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testErasedUnionNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(x: unknown) {
                  return typeof x === "number" ? x / 2 : 0;
                }
                function f() {
                  const l: Array<string | number> = [5, "a"];
                  return half(l[0]);
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const x: string | number = 5;
                  const y: any = x;
                  return y / 2;
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    @Timeout(10)
    public void testExpandingRecursiveInterfaceArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Page<T> {
                  value: T;
                  next?: Page<Array<T>>;
                }
                type View<T> = { value: T; next?: View<Array<T>> };
                function show(view: View<String>): String {
                  return view.value;
                }
                function f() {
                  const page: Page<String> = { value: "a" };
                  return show(page);
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Page<T> {
                  value: T;
                  next?: Page<Array<T>>;
                }
                interface View<T> {
                  value: T;
                  next?: View<Array<T>>;
                }
                function read<T>(view: View<T>): T {
                  return view.value;
                }
                function f() {
                  const page: Page<String> = { value: "a" };
                  return read(page).toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Level<T> {
                  inner: Level<[T]> | null = null;
                  constructor(readonly value: T) {}
                }
                type Shape<T> = { value: T; inner: Shape<[T]> | null };
                function read<T extends Shape<String>>(level: T): String {
                  return level.value;
                }
                function f() {
                  return read(new Level<String>("a"));
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Page<T> {
                  value: T;
                  next: Page<{ item: T }> | null;
                }
                type View<T> = { value: T; next: View<{ item: T }> | null };
                function read<T>(view: View<T>): T {
                  return view.value;
                }
                function f() {
                  const page: Page<String> = { value: "a", next: null };
                  return read(page).toUpperCase();
                }""")).isEqualTo("A");
        assertNotCompilable(jdkVersion, """
                interface Link<T> { value: T; next?: Link<Array<T>>; }
                type View<T> = { value: T; next?: View<Array<T>> };
                function read(page: Link<String>) {
                  const view: View<int> = page;
                  return view.value;
                }""",
                "do not fit the required object type");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Box<T> = { value: T };
                function read<T>(box: Box<Box<Box<Box<Box<T>>>>>): T { return box.value.value.value.value.value; }
                function f() {
                  const box: Box<Box<Box<Box<Box<String>>>>> = { value: { value: { value: { value: { value: "ok" } } } } };
                  return read(box).toUpperCase();
                }""")).isEqualTo("OK");
        assertNotCompilable(jdkVersion, """
                interface Box<T> { value: T; }
                function read(box: Box<Box<Box<Box<Box<String>>>>>) {
                  const numbers: Box<Box<Box<Box<Box<int>>>>> = box;
                  return numbers.value.value.value.value.value;
                }""",
                "The type arguments do not fit");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testExpandingRecursiveObjectComparisons(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Link<T> = { v: T; next?: Link<Array<T>> };
                type Chain<T> = { v: T; next?: Chain<Array<T>> };
                function same(a: Link<string>) {
                  const b: Chain<string> = a;
                  return b.v;
                }
                function f() {
                  return same({ v: "v" });
                }""")).isEqualTo("v");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Link<T> = { v: T; next?: Link<Array<T>> };
                type Chain<T> = { v: T; next?: Chain<Array<T>> };
                function read(x: Link<string>) {
                  return x.v;
                }
                function wrap(a: Chain<string>) {
                  return read(a);
                }
                function f() {
                  return wrap({ v: "v" });
                }""")).isEqualTo("v");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Link<T> = { v: T; next?: Link<Array<T>> };
                type Chain<T> = { v: T; next?: Chain<Array<T>> };
                function read(a: Link<string>): string;
                function read(a: any): any {
                  return a.v;
                }
                function wrap(a: Chain<string>) {
                  return read(a);
                }
                function f() {
                  return wrap({ v: "v" });
                }""")).isEqualTo("v");
        assertNotCompilable(jdkVersion, """
                type L<T> = { next?: L<Array<T>>; v: T };
                type R<T> = { next?: R<Array<T>>; v: T };
                function same(a: L<int>) {
                  const b: R<string> = a;
                  return b.v;
                }
                function f() {
                  return same({ v: 2 });
                }""", "do not fit the required object type");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFilteredClassMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Ident {
                  id: int;
                }
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                class User implements Ident {
                  id = 2;
                  name = "a";
                }
                function f() {
                  return [new User()].filter(has)[0].name.toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Ident {
                  id: int;
                }
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                class User {
                  id = 2;
                  name = "a";
                }
                function f() {
                  return [new User()].filter(has).map((x) => x.name.toUpperCase());
                }""")).hasToString("[A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Ident {
                  id: int;
                }
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                class User {
                  id = 2;
                  name = "a";
                }
                function f() {
                  const x = new User();
                  return has(x) ? x.name.toUpperCase() : "";
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testForwardGenericCallback(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function run<T>(g: () => T) {
                  return g();
                }
                function price() {
                  return run(() => load());
                }
                function load() {
                  return 2.5;
                }
                function f() {
                  return price() / 2;
                }""")).isEqualTo(1.25D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testForwardNullableResult(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Service {
                  get(id: number) {
                    return id > 0 ? this.load(id) : null;
                  }
                  load(id: number) {
                    return new User(id);
                  }
                }
                class User {
                  constructor(public id: number) {}
                  hi() {
                    return "hi" + this.id;
                  }
                }
                function f() {
                  return new Service().get(5)?.hi();
                }""")).isEqualTo("hi5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testForwardReferencesInLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function first() {
                  const l = [load()];
                  return l[0];
                }
                function load() {
                  return 2.5;
                }
                function f() {
                  return first() / 2;
                }""")).isEqualTo(1.25D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function session() {
                  return { user: load() };
                }
                function load() {
                  return "ab";
                }
                function f() {
                  return session().user.toUpperCase();
                }""")).isEqualTo("AB");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testForwardStaticGetter(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function total() {
                  return Rates.tax;
                }
                class Rates {
                  static get tax() {
                    return 2.5;
                  }
                }
                function f() {
                  return total() / 2;
                }""")).isEqualTo(1.25D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class App {
                  static get tags() {
                    return ["ab"];
                  }
                }
                class Page {
                  tags = App.tags;
                  first() {
                    return this.tags[0].toUpperCase();
                  }
                }
                function f() {
                  return new Page().first();
                }""")).isEqualTo("AB");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFractionalTargetsOfPatterns(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let v = 5.5;
                  [v] = [9];
                  return v / 2;
                }""")).isEqualTo(4.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Range {
                  low = 0.5;
                  reset() {
                    [this.low] = [3];
                    return this.low / 2;
                  }
                }
                function f() {
                  return new Range().reset();
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let v = 5.5;
                  const row: any = [9];
                  v = row[0];
                  return v / 2;
                }""")).isEqualTo(4.5D);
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
    public void testFunctionsInObjectTypesAndRecords(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Handler = {on: (e: {name: string}) => string};
                export function f(): string {
                  const h: Handler = {on: e => e.name.toUpperCase()};
                  return h.on({name: "a"})
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Handler = {on: (p: string) => string};
                function run(h: Handler): string {
                  return h.on("a")
                }
                export function f(): string {
                  return run({on: p => p.toUpperCase()})
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Handler = {on(p: Array<string>): string};
                export function f(): string {
                  const h: Handler = {on(p) {
                    return p.join("-")
                  }
                  };
                  return h.on(["a", "b"])
                }""")).isEqualTo("a-b");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Handler = {on?: (e: {name: string}) => string};
                export function f(): string {
                  const h: Handler = {on: e => e.name.toUpperCase()};
                  return h.on!({name: "a"})
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const h: Record<string, (p: string) => string> = {
                    up: p => p.toUpperCase()
                  };
                  return h.up("a")
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type H = {on: (e: {n: string}) => string, off?: () => number};
                export function f(): Object {
                  const h: H = {on: e => e.n.toUpperCase()};
                  const m: Record<string, (x: number) => number> = {
                    half: x => x/2, dbl: x => x*2
                  };
                  return h.on({n: "a"})+(h.off?.() ?? "-")+m["half"](1)+m.dbl(2)
                }""")).isEqualTo("A-0.54");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const add = (a: number) => (b: number) => a+b;
                  const pipe = (...g: Array<(x: number) => number>) => (x: number) => g.reduce((v, h) => h(v), x);
                  return pipe(add(1), x => x*2, add(0.5))(3)
                }""")).isEqualTo(8.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function curry(g: (a: number, b: number, c: number) => number): (a: number) => (b: number) => (c: number) => number {
                  return a => b => c => g(a, b, c)
                }
                export function f(): Object {
                  return curry((a, b, c) => a*b+c)(2)(3.5)(1)
                }""")).isEqualTo(8.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionsThatNeverReturn(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  run(): string {
                    return "A"
                  }
                }
                class B {}
                function fail(m: string): never {
                  throw new Error(m)
                }
                function g(x: A|B): string {
                  if (!(x instanceof A))fail("no A");
                  return x.run()
                }
                export function f(): string {
                  return g(new A())
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  run(): string {
                    return "A"
                  }
                }
                class B {}
                function fail(m: string): never {
                  throw new Error(m)
                }
                function g(x: A|B): string {
                  if (!(x instanceof A)) {
                    fail("no A")
                  }
                  return x.run()
                }
                export function f(): string {
                  return g(new A())
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function fail(m: string): never {
                  throw new Error(m)
                }
                function must(x: string|null): string {
                  if (x === null)fail("null!");
                  return x.toUpperCase()
                }
                export function f(): Object {
                  let r = must("a");
                  try {
                    must(null)
                  } catch (e) {
                    r += (e as Error).message
                  }
                  return r
                }""")).isEqualTo("Anull!");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Err {
                  static unreachable(x: never): never {
                    throw new Error("u"+x)
                  }
                }
                type K = "a"|"b";
                function g(k: K): number {
                  switch (k) {
                    case "a": return 1;
                    case "b": return 2;
                    default: return Err.unreachable(k)
                  }
                }
                export function f(): Object {
                  return g("a")+g("b")
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function fail(m: string): never {
                  throw new Error(m)
                }
                function pos(x: number|undefined): number {
                  if (x === undefined)fail("none");
                  return x+1
                }
                export function f(): Object {
                  let r = "";
                  try {
                    pos(undefined)
                  } catch (e) {
                    r = (e as Error).message
                  }
                  return [pos(1.5), r]
                }""")).hasToString("[2.5, none]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericArrowFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const h = <T>(x: T, g: (x: T) => number) => g(x);
                export function f(): Object {
                  return h<number>(1, x => x/2)
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type I = {t: string};
                const first = <T>(l: Array<T>): T => l[0];
                export function f(): Object {
                  const a: Array<I> = [{t: "a"}];
                  return first(a).t.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                const id = <T>(x: T) => x;
                export function f(): Object {
                  return id("a").toUpperCase()+id(1.5)/2
                }""")).isEqualTo("A0.75");
        Assertions.assertThat(run(jdkVersion, "$", """
                const pick = <T, K extends keyof T>(o: T, k: K) => o[k];
                class P {
                  n: number = 3;
                  s = "q"
                }
                export function f(): Object {
                  return pick(new P(), "s").toUpperCase()+pick(new P(), "n")/2
                }""")).isEqualTo("Q1.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface N {
                  name: string
                }
                const nm = <T extends N>(x: T): T => x;
                export function f(): Object {
                  return nm({name: "a", k: 3}).k
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const swap = <A, B>(p: [A, B]): [B, A] => [p[1], p[0]];
                  const [a, b] = swap(["x", 2.5]);
                  return a/2+b.toUpperCase()
                }""")).isEqualTo("1.25X");
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T> {
                  constructor(private v: T) {}
                  map = <U>(g: (x: T) => U): B<U> => new B(g(this.v));
                  get() {
                    return this.v
                  }
                }
                export function f(): Object {
                  return new B("ab").map(x => x.length+0.5).get()/2
                }""")).isEqualTo(1.25D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericAssignmentArguments(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class Box<T> {
                  constructor(public x: T) {}
                }
                function f() {
                  const b: Box<string> = new Box<int>(1);
                  return b.x.toUpperCase();
                }""",
                "The type arguments do not fit the required type Box");
        assertNotCompilable(jdkVersion, """
                class Box<T> {
                  constructor(public x: T) {}
                }
                function get(b: Box<string>): string {
                  return b.x.toUpperCase();
                }
                function f() {
                  return get(new Box<int>(1));
                }""",
                "The type arguments do not fit the required type Box");
        assertNotCompilable(jdkVersion, """
                interface I<T> {
                  v: T;
                }
                class A<T> implements I<T> {
                  constructor(public v: T) {}
                }
                function f() {
                  const a: I<string> = new A<int>(1);
                  return a.v.toUpperCase();
                }""",
                "The type arguments do not fit the required type I");
        assertNotCompilable(jdkVersion, """
                function f() {
                  const a = [1, 2];
                  const b: Array<string> = a;
                  return b[0].toUpperCase();
                }""",
                "The type arguments do not fit the required type List");
        assertNotCompilable(jdkVersion, """
                function get(x: Array<string>): string {
                  return x[0].toUpperCase();
                }
                function f() {
                  const a = [1, 2];
                  return get(a);
                }""",
                "The type arguments do not fit the required type List");
        assertNotCompilable(jdkVersion, """
                function f() {
                  const a: Record<string, int> = { x: 1 };
                  const b: Record<string, string> = a;
                  return b.x.toUpperCase();
                }""",
                "The type arguments do not fit the required type LinkedHashMap");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericIntegerWidening(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T = string>(a: T, b: T): T {
                  return a;
                }
                function f() {
                  const x: long = 4294967297;
                  return first(x, 2);
                }""")).isEqualTo(4294967297L);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T = string>(a: T, b: T): T {
                  return a;
                }
                function f() {
                  const x: byte = 1;
                  const a: int = 999;
                  return first(a, x);
                }""")).isEqualTo(999);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T = string>(a: T, b: T): T {
                  return a;
                }
                function f() {
                  return first(4294967297, 2);
                }""")).isEqualTo(4294967297L);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T = int>(a: T, b: T): T {
                  return a;
                }
                function f() {
                  const x: long = 4294967297;
                  const y: int = 2;
                  return first(x, y);
                }""")).isEqualTo(4294967297L);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericObjectSpreads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function merge<A, B>(a: A, b: B) {
                  return { ...a, ...b };
                }
                function f() {
                  return merge({ x: 1 }, { name: "a" }).name.toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function withId<T>(item: T) {
                  return { ...item, id: 7 };
                }
                function f() {
                  const user = withId({ name: "a" });
                  return user.name.toUpperCase() + user.id;
                }""")).isEqualTo("A7");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Record1<T> {
                  constructor(private readonly item: T) {}
                  copy() {
                    return { ...this.item, version: 2 };
                  }
                }
                function f() {
                  return new Record1({ name: "a" }).copy().name.toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericStructures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Tree<T> {
                  value: T;
                  left?: Tree<T>;
                  right?: Tree<T>
                }
                function map<T, U>(t: Tree<T>, g: (x: T) => U): Tree<U> {
                  const r: Tree<U> = {
                    value: g(t.value)
                  };
                  if (t.left)r.left = map(t.left, g);
                  if (t.right)r.right = map(t.right, g);
                  return r
                }
                export function f(): Object {
                  const t: Tree<number> = {
                    value: 1, left: {
                      value: 2.5
                    }
                  };
                  return JSON.stringify(map(t, x => "n"+x))+map(t, x => x*2).left!.value
                }""")).isEqualTo("{\"value\":\"n1\",\"left\":{\"value\":\"n2.5\"}}5");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Msg = {type: "add", item: string}| {
                  type: "del", index: number
                }
                | {
                  type: "clear"
                };
                class List2 {
                  items: Array<string> = [];
                  apply(m: Msg): this {
                    if (m.type === "add")this.items.push(m.item);
                    else if (m.type === "del")this.items.splice(m.index, 1);
                    else this.items = [];
                    return this
                  }
                }
                export function f(): Object {
                  const l = new List2().apply({type: "add", item: "a"}).apply({type: "add", item: "b"}).apply({type: "del", index: 0});
                  return l.items.join()+l.apply({type: "clear"}).items.length
                }""")).isEqualTo("b0");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Vis {
                  visit(n: N1): void
                }
                interface N1 {
                  accept(v: Vis): void;
                  name: string
                }
                class Leaf implements N1 {
                  constructor(public name: string) {}
                  accept(v: Vis): void {
                    v.visit(this)
                  }
                }
                class Grp implements N1 {
                  constructor(public name: string, private k: Array<N1>) {}
                  accept(v: Vis): void {
                    v.visit(this);
                    this.k.forEach(c => c.accept(v))
                  }
                }
                export function f(): Object {
                  const r: Array<string> = [];
                  new Grp("g", [new Leaf("a"), new Grp("h", [new Leaf("b")])]).accept({visit(n) {
                    r.push(n.name)
                  }});
                  return r.join()
                }""")).isEqualTo("g,a,h,b");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let out = "";
                  outer: for (let i = 0;i<4;i++) {
                    for (let j = 0;j<4;j++) {
                      if (j === 2)continue outer;
                      if (i === 3)break outer;
                      out += i*j
                    }
                  }
                  return out
                }""")).isEqualTo("000102");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGuardedListAndTupleElements(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const l: Array<string | number> = ["abc", 5];
                  if (typeof l[0] === "string") return l[0].toUpperCase();
                  return "no";
                }""")).isEqualTo("ABC");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const t: [string | number, number] = ["abc", 5];
                  return typeof t[0] === "string" ? t[0].toUpperCase() : "no";
                }""")).isEqualTo("ABC");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Tree {
                  kids: Array<Tree | string>;
                }
                function f() {
                  const t: Tree = { kids: ["x"] };
                  if (typeof t.kids[0] === "string") return t.kids[0].toUpperCase();
                  return "no";
                }""")).isEqualTo("X");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInWithUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  go(): string
                }
                interface B {
                  stop(): string
                }
                function run(x: A|B): string {
                  return "go" in x?x.go(): x.stop()
                }
                export function f(): string {
                  return run({go: () => "1"})+run({stop: () => "2"})
                }""")).isEqualTo("12");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  go(): string {
                    return "a"
                  }
                }
                class B {
                  b: int = 1
                }
                function run(x: A|B): string {
                  if ("go" in x)return x.go();
                  return "b"
                }
                export function f(): string {
                  return run(new A())
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Dog {
                  name = "d";
                  bark(): string {
                    return "wuf"
                  }
                }
                class Cat {
                  name = "c";
                  meow(): string {
                    return "mau"
                  }
                }
                function s(x: Dog|Cat): string {
                  if ("bark" in x)return x.bark();
                  return x.meow()
                }
                export function f(): Object {
                  return s(new Dog())+s(new Cat())+[new Dog(), new Cat()].map(a => a.name).join("")
                }""")).isEqualTo("wufmaudc");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Bird {
                  fly(): string;
                  legs: number
                }
                interface Fish {
                  swim(): string
                }
                function m(a: Bird|Fish): string {
                  return "fly" in a?a.fly()+a.legs: a.swim()
                }
                export function f(): Object {
                  return m({fly: () => "f", legs: 2})+m({swim: () => "s"})
                }""")).isEqualTo("f2s");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A1 {
                  a: string
                }
                interface B1 {
                  b: number
                }
                function d(x: A1|B1): string {
                  return "a" in x?x.a.toUpperCase(): "b"+(x.b+1)
                }
                export function f(): Object {
                  return [d({a: "q"}), d({b: 1.5})]
                }""")).hasToString("[Q, b2.5]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIndexedAccessTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function get<T, K extends keyof T>(o: T, k: K): T[K] {
                  return o[k]
                }
                class P {
                  name: string = "n"
                }
                export function f(): string {
                  return get(new P(), "name").toUpperCase()
                }""")).isEqualTo("N");
        Assertions.assertThat(run(jdkVersion, "$", """
                function get<T, K extends keyof T>(o: T, k: K): T[K] {
                  return o[k]
                }
                function pluck<T, K extends keyof T>(l: Array<T>, k: K): Array<T[K]> {
                  return l.map(x => x[k])
                }
                type P = {n: string, v: number};
                export function f(): Object {
                  const p: P = {n: "a", v: 1};
                  return get(p, "n").toUpperCase()+get(p, "v")/2+pluck([p, {n: "b", v: 3}], "v").map(x => x/2).join()+pluck([p], "n")[0].toUpperCase()
                }""")).isEqualTo("A0.50.5,1.5A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function set<T, K extends keyof T>(o: T, k: K, v: T[K]): T {
                  o[k] = v;
                  return o
                }
                type P = {n: string, v: number};
                export function f(): Object {
                  const p: P = {n: "a", v: 1};
                  set(p, "v", 3);
                  set(p, "n", "zz");
                  return p.v/2+p.n.toUpperCase()
                }""")).isEqualTo("1.5ZZ");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIndexedRecordViewsInContainers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  size: int;
                }
                function f() {
                  const settings: Settings & Record<string, int> = { size: 1, depth: 2 };
                  const list: Array<Record<string, int>> = [settings];
                  return list[0]["depth"];
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  size: int;
                }
                function f() {
                  const settings: Settings & Record<string, int> = { size: 1, depth: 2 };
                  const value: any = settings;
                  return (value as Record<string, int>)["depth"];
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  size: int;
                }
                function f() {
                  const settings: Settings & Record<string, int> = { size: 1, depth: 2 };
                  const holder: { values: Record<string, int> } = { values: settings };
                  return holder.values["size"];
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  size: int;
                }
                function f() {
                  const list: Array<Settings & Record<string, int>> = [{ size: 1, depth: 2 }];
                  return list.map((values: Record<string, int>) => values["depth"]).join();
                }""")).isEqualTo("2");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferenceAcrossDeclarationOrders(JdkVersion jdkVersion) throws Exception {
        String sources = """
                class Source {
                  get value() { return "a"; }
                  set value(v) {}
                  static get text() { return "b"; }
                }
                function load() { return "c"; }
                function apply<T>(fn: () => T) { return fn(); }
                """;
        String consumers = """
                function read(s: Source) { return s.value; }
                function text() { return Source.text; }
                function list() { return [{ name: load() }]; }
                function maybe(b: boolean) { return b ? load() : null; }
                function call() { return apply(() => load()); }
                """;
        String main = """
                function f() {
                  return read(new Source()).toUpperCase() + text().toUpperCase()
                    + list()[0].name.toUpperCase() + maybe(true)!.toUpperCase() + call().toUpperCase();
                }
                """;
        Assertions.assertThat(run(jdkVersion, "$", consumers + sources + main)).isEqualTo("ABCCC");
        Assertions.assertThat(run(jdkVersion, "$", sources + consumers + main)).isEqualTo("ABCCC");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferenceFromArgumentMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function mapAll<T, U>(o: Record<String, T>, h: (v: T) => U): Record<String, U> {
                  const r: Record<String, U> = {};
                  for (const k in o) r[k] = h(o[k]);
                  return r;
                }
                function f() {
                  return mapAll({ a: "x" }, (v) => v.toUpperCase()).a;
                }""")).isEqualTo("X");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options<T> {
                  init: T;
                  next: (v: T) => T;
                }
                function run<T>(o: Options<T>): T {
                  return o.next(o.init);
                }
                function f() {
                  return run({ init: "a", next: (v) => v.toUpperCase() });
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Source<T> {
                  next(): T;
                }
                class Words {
                  private n: int = 0;
                  next(): String {
                    return `w${++this.n}`;
                  }
                }
                function take<T>(s: Source<T>): T {
                  return s.next();
                }
                function f() {
                  return take(new Words()).toUpperCase();
                }""")).isEqualTo("W1");
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<A, B>(pair: [A, B]): A {
                  return pair[0];
                }
                function f() {
                  return first(["ab", 5]).toUpperCase();
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                function toRecord<T>(l: Array<[String, T]>): Record<String, T> {
                  const r: Record<String, T> = {};
                  for (const [k, v] of l) r[k] = v;
                  return r;
                }
                function f() {
                  return toRecord([["a", "x"], ["b", "y"]]).a.toUpperCase();
                }""")).isEqualTo("X");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredComputedMemberTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Rect {
                  width = 1.5;
                  height = 2.5;
                }
                function side(r: Rect, key: "width" | "height") {
                  return r[key];
                }
                function f() {
                  return side(new Rect(), "width") / 2;
                }""")).isEqualTo(0.75D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function text(p: Page, key: keyof Page) {
                  return p[key];
                }
                class Page {
                  title = "a";
                  footer = "b";
                }
                function f() {
                  return text(new Page(), "title").toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Rect {
                  get width() {
                    return 1.5;
                  }
                  get height() {
                    return 2.5;
                  }
                }
                function side(r: Rect, key: "width" | "height") {
                  return r[key];
                }
                function f() {
                  return side(new Rect(), "width") / 2;
                }""")).isEqualTo(0.75D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredConstantTypeQueries(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function base(): double {
                  return 2.5;
                }
                const LIMITS = { max: base() };
                interface Options {
                  max: (typeof LIMITS)["max"];
                }
                function f() {
                  const o: Options = { max: 5 };
                  return o.max / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Options {
                  max: (typeof LIMITS)["max"];
                }
                function base(): double {
                  return 2.5;
                }
                const LIMITS = { max: base() };
                function f() {
                  const o: Options = { max: 5 };
                  return o.max / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function load(): { host: String; port: int } {
                  return { host: "h", port: 80 };
                }
                const CONFIG = { ...load(), debug: true };
                interface Server {
                  config: typeof CONFIG;
                }
                function f() {
                  const s: Server = { config: CONFIG };
                  return s.config.host.toUpperCase() + s.config.port;
                }""")).isEqualTo("H80");
        Assertions.assertThat(run(jdkVersion, "$", """
                class User {
                  constructor(readonly name: String) {}
                  get label(): String {
                    return this.name + "!";
                  }
                }
                const ADMIN = new User("a");
                const LABEL = ADMIN.label;
                interface Page {
                  title: typeof LABEL;
                }
                function f() {
                  const p: Page = { title: "home" };
                  return p.title.toUpperCase();
                }""")).isEqualTo("HOME");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Defaults {
                  rate: double = 2.5;
                }
                const RATE = new Defaults().rate;
                class Account {
                  interest(): typeof RATE {
                    return 5;
                  }
                }
                function f() {
                  return new Account().interest() / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Clock {
                  static create(): Clock {
                    return new Clock();
                  }
                  hour: int = 1;
                }
                const CLOCK = Clock.create();
                interface Page {
                  clock: typeof CLOCK;
                }
                function f() {
                  const p: Page = { clock: new Clock() };
                  return p.clock.hour + 1;
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredGetterBeforeSetter(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function area(q: Square) {
                  return q.side * q.side;
                }
                class Square {
                  constructor(private s: number) {}
                  get side() {
                    return this.s;
                  }
                  set side(v) {
                    this.s = v;
                  }
                }
                function f() {
                  const q = new Square(1.5);
                  q.side = 2.5;
                  return area(q);
                }""")).isEqualTo(6.25D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class View {
                  items(b: Box) {
                    return b.items;
                  }
                }
                class Box {
                  private l = ["ab"];
                  get items() {
                    return this.l;
                  }
                  set items(v) {
                    this.l = v;
                  }
                }
                function f() {
                  return new View().items(new Box())[0].toUpperCase();
                }""")).isEqualTo("AB");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedConstructorArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Task {
                  n: number;
                  run(): number;
                }
                class Holder<T> {
                  constructor(public v: T) {}
                }
                class Tasks extends Holder<Task> {}
                function f() {
                  return new Tasks({
                    n: 5,
                    run() {
                      return this.n / 2;
                    },
                  }).v.run();
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Count = (...k: Array<number>) => number;
                class Holder<T> {
                  constructor(public v: T) {}
                }
                class Counter extends Holder<Count> {}
                function f() {
                  return new Counter((...k) => k.length).v(5, 6);
                }""")).isEqualTo(2.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedIndexKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Values {
                  size: int = 1;
                  [key: string]: int;
                }
                class Extended extends Values {}
                function read(key: keyof Extended): String {
                  return "key " + key;
                }
                function f() {
                  return read("other");
                }""")).isEqualTo("key other");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedKeysInMethodResults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Position {
                  x = 5.0;
                  y = 7.0;
                }
                class Point extends Position {}
                function get(point: Point, key: keyof Point) {
                  return point[key];
                }
                function f() {
                  return get(new Point(), "x");
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Position {
                  x: double = 5;
                  y: double = 7;
                }
                class Point extends Position {
                  get(key: keyof Point) {
                    return this[key];
                  }
                }
                function f() {
                  return new Point().get("x");
                }""")).isEqualTo(5.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedObjectTextMethod(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = { toString(): string };
                function use(a: T) {
                  return a.toString();
                }
                function f() {
                  const a = { x: 1 };
                  return use(a);
                }""")).isEqualTo("[object Object]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = { toString(): string };
                function use(a: T) {
                  return a.toString();
                }
                class A {
                  x = 1;
                }
                function f() {
                  return use(new A()).startsWith("A@");
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInstancesAsOpenRecords(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  id: int;
                  name: String;
                }
                function describe(data: Record<string, any>): String {
                  let text = "";
                  for (const key in data) text += key + "=" + data[key] + ";";
                  return text;
                }
                function f() {
                  const user: User = { id: 1, name: "a" };
                  return describe(user);
                }""")).isEqualTo("id=1;name=a;");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Point {
                  x = 1;
                  y = 2;
                }
                function sum(values: Record<string, any>): int {
                  let total = 0;
                  for (const key in values) total += values[key] as int;
                  return total;
                }
                function f() {
                  return sum(new Point());
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  id: int;
                }
                function same<T extends Record<string, any>>(value: T): T {
                  return value;
                }
                function f() {
                  const user: User = { id: 4 };
                  return same(user).id;
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  id: int;
                }
                type Message = { data: Record<string, any> };
                function f() {
                  const user: User = { id: 4 };
                  const message: Message = { data: user };
                  return message.data["id"];
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Item { id = 1; }
                function update<T extends Record<string, any>>(item: T): T {
                  item["id"] = 8;
                  return item;
                }
                function f() {
                  const item = new Item();
                  return [update(item) === item, item.id];
                }""")).isEqualTo(List.of(true, 8));
        assertNotCompilable(jdkVersion, """
                interface Row { id: int; }
                function read(values: Record<string, String>) { return values["id"]; }
                function f() {
                  const row: Row = { id: 1 };
                  return read(row);
                }""",
                "The type arguments do not fit");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIntegerArgumentsBeforeGenericDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T = String> {
                  constructor(readonly value: T) {}
                }
                function f() {
                  return [new Box("a").value.toUpperCase(), new Box(5).value + 1];
                }""")).hasToString("[A, 6]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function reduce<T, R = T>(list: Array<T>, step: (sum: R, item: T) => R, start: R): R {
                  let sum = start;
                  for (const item of list) sum = step(sum, item);
                  return sum;
                }
                function f() {
                  return reduce(["a", "bb"], (sum, item) => sum + item.length, 0) + 1;
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Node1<T = String> {
                  next: Node1<T> | null = null;
                  constructor(readonly value: T) {}
                  add(value: T): Node1<T> {
                    const node = new Node1(value);
                    this.next = node;
                    return node;
                  }
                }
                function f() {
                  const first = new Node1(1);
                  return first.add(5).value + first.next!.value;
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "$", """
                function orElse<T = String>(value: T | null, other: T): T {
                  return value ?? other;
                }
                function f() {
                  const count: int = 5;
                  return orElse(null, count) + 1;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function listOf<T = String>(value: T): Array<T> {
                  return [value];
                }
                function f() {
                  return [1, 2].map((value) => listOf(value))[1][0] + 1;
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T = String>(values: Array<T>): T {
                  return values[0];
                }
                function get<T = String>(value: { n: T }): T {
                  return value.n;
                }
                class Count { n = 2; }
                function f() {
                  const values = [2];
                  return [first(values) + 1, first([3]) + 1, get({ n: 4 }) + 1, get(new Count()) + 1];
                }""")).hasToString("[3, 4, 5, 3]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceAndUnionIntersections(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Base {
                  id: double;
                }
                type Event1 = Base & ({ kind: "a"; x: double } | { kind: "b"; y: String });
                function read(e: Event1): double {
                  return e.kind === "a" ? e.x + e.id : e.y.length;
                }
                function f() {
                  return [read({ id: 1, kind: "a", x: 5 }), read({ id: 1, kind: "b", y: "zz" })];
                }""")).hasToString("[6.0, 2.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Base {
                  id: double;
                }
                interface Click {
                  kind: "click";
                  x: double;
                }
                interface Key {
                  kind: "key";
                  code: String;
                }
                type Event1 = Base & (Click | Key);
                function f() {
                  const l: Array<Event1> = [{ id: 1, kind: "click", x: 5 }, { id: 3, kind: "key", code: "q" }];
                  return l.map((e) => e.id / 2);
                }""")).hasToString("[0.5, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Base {
                  id: double;
                }
                type Event1 = ({ kind: "a"; x: double } | { kind: "b"; y: String }) & Base;
                function f() {
                  const e: Event1 = { id: 1, kind: "b", y: "zz" };
                  return [e.id / 2, e.kind];
                }""")).hasToString("[0.5, b]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceArgumentsForOpenRecordBounds(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface AppEvents {
                  login: String;
                  logout: int;
                }
                class Emitter<Events extends Record<string, any>> {
                  private readonly handlers: Record<string, Array<(event: any) => void>> = {};
                  on<K extends keyof Events>(name: K, handler: (event: Events[K]) => void): void {
                    (this.handlers[name as string] ??= []).push(handler);
                  }
                  emit<K extends keyof Events>(name: K, event: Events[K]): void {
                    for (const handler of this.handlers[name as string] ?? []) handler(event);
                  }
                }
                function f() {
                  let text = "";
                  const emitter = new Emitter<AppEvents>();
                  emitter.on("login", (user) => {
                    text += user.toUpperCase();
                  });
                  emitter.emit("login", "ann");
                  return text;
                }""")).isEqualTo("ANN");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface State {
                  count: int;
                }
                class Store<S extends { [key: string]: any }> {
                  version: int = 1;
                }
                function create<S extends { [key: string]: any }>(): Store<S> {
                  return new Store<S>();
                }
                function f() {
                  return create<State>().version;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Row {
                  id: int;
                }
                class Base<R extends Record<string, any>> {
                  size: int = 0;
                }
                class Table extends Base<Row> {
                  add(row: Row): int {
                    this.size += row.id;
                    return this.size;
                  }
                }
                function f() {
                  return new Table().add({ id: 5 }) + new Base<Row>().size;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Row {
                  id: int;
                }
                class Table<R extends Record<string, any>> {
                  readonly rows: Array<R> = [];
                  add(row: R): this {
                    this.rows.push(row);
                    return this;
                  }
                }
                function f() {
                  return new Table<Row>().add({ id: 5 }).rows[0].id;
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceIntersectionMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                type Entity = HasId & Named;
                const show = ({ id, name }: Entity) => `${id}: ${name}`;
                function f() {
                  return show({ id: 1, name: "a" });
                }""")).isEqualTo("1: a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                type Entity = HasId & Named;
                class User implements HasId, Named {
                  constructor(public id: int, public name: String) {}
                }
                function f() {
                  const list: Array<Entity> = [new User(2, "b"), new User(1, "a")];
                  return list.sort((a, b) => a.id - b.id).map(({ name }) => name);
                }""")).hasToString("[a, b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                type Entity = HasId & Named;
                function get<K extends keyof Entity>(entity: Entity, key: K): Entity[K] {
                  return entity[key];
                }
                function f() {
                  return get({ id: 1, name: "a" }, "name").toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                type Entity = HasId & Named;
                function withId(entity: Entity, id: int): Entity {
                  return { ...entity, id };
                }
                function f() {
                  const e = withId({ id: 1, name: "a" }, 5);
                  return e.name + e.id;
                }""")).isEqualTo("a5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                interface Dated {
                  year: int;
                }
                type Entity = HasId & Named;
                type Audited = Entity & Dated;
                function f() {
                  const a: Audited = { id: 1, name: "a", year: 2026 };
                  return a.name + a.year;
                }""")).isEqualTo("a2026");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                interface Titled {
                  name: String;
                }
                function title(item: Titled): String {
                  return item.name.toUpperCase();
                }
                function f() {
                  const entity: HasId & Named = { id: 1, name: "a" };
                  return title(entity);
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                function isNamed(item: HasId): item is HasId & Named {
                  return "name" in item;
                }
                class User implements HasId, Named {
                  constructor(public id: int, public name: String) {}
                }
                function f() {
                  const list: Array<HasId> = [{ id: 1 }, new User(2, "b")];
                  let names = "";
                  for (const item of list) if (isNamed(item)) names += item.name;
                  return names;
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIntersectionCastsAndContextualArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Shape {
                  area: int;
                }
                interface Named {
                  name: String;
                }
                class Square implements Shape, Named {
                  area = 4;
                  name = "square";
                }
                function label(shape: Shape): String {
                  if ("name" in shape) return (shape as Shape & Named).name;
                  return "unknown";
                }
                function f() {
                  return [label(new Square()), label({ area: 1 })];
                }""")).isEqualTo(List.of("square", "unknown"));
        Assertions.assertThat(run(jdkVersion, "$", """
                class Entity {
                  id: int = 5;
                }
                interface Tagged {
                  tag: String;
                }
                class Page extends Entity implements Tagged {
                  tag: String = "";
                }
                function tag<T extends Entity>(entity: T, text: String): T & Tagged {
                  const tagged = entity as T & Tagged;
                  tagged.tag = text;
                  return tagged;
                }
                function f() {
                  const page = tag(new Page(), "q");
                  return page.tag + page.id;
                }""")).isEqualTo("q5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Readable {
                  text: String;
                }
                interface Sized {
                  size: int;
                }
                class Report {
                  text = "r";
                  size = 3;
                }
                function print(source: Readable & Sized): String {
                  return source.text + source.size;
                }
                function f() {
                  const ready: boolean = 1 < 2;
                  return print(ready ? new Report() : new Report());
                }""")).isEqualTo("r3");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Readable {
                  text: String;
                }
                interface Sized {
                  size: int;
                }
                function orNull<T>(value: T): T | null {
                  return value;
                }
                function print(source: Readable & Sized): String {
                  return source.text + source.size;
                }
                function f() {
                  return print(orNull({ text: "a", size: 2 })!);
                }""")).isEqualTo("a2");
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
    public void testKeyConstraintIntersections(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Emitter<E> {
                  private handlers: Record<String, Array<(p: any) => void>> = {};
                  on<K extends keyof E & string>(event: K, handler: (payload: E[K]) => void): void {
                    (this.handlers[event] ??= []).push(handler);
                  }
                  emit<K extends keyof E & string>(event: K, payload: E[K]): void {
                    this.handlers[event]?.forEach((h) => h(payload));
                  }
                }
                function f() {
                  const e = new Emitter<{ text: String; count: int }>();
                  let r = "";
                  e.on("text", (t) => {
                    r += t.toUpperCase();
                  });
                  e.emit("text", "a");
                  return r;
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function get<T, K extends string & keyof T>(o: T, key: K): T[K] {
                  return o[key];
                }
                function f() {
                  return get({ a: "x", b: 5 }, "a").toUpperCase();
                }""")).isEqualTo("X");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Page {
                  title: String;
                  footer: String;
                }
                function text(p: Page, key: keyof Page & string): String {
                  return p[key].toUpperCase();
                }
                function f() {
                  return text({ title: "a", footer: "b" }, "footer");
                }""")).isEqualTo("B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testKeysOfConstrainedParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface User {
                  id: int;
                  name: String;
                }
                function sortBy<T extends HasId>(list: Array<T>, key: keyof T): Array<T> {
                  return [...list].sort((a, b) => a[key] < b[key] ? -1 : 1);
                }
                function f() {
                  const users: Array<User> = [{ id: 1, name: "z" }, { id: 2, name: "a" }];
                  return sortBy(users, "name").map((u) => u.id);
                }""")).hasToString("[2, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type User = { id: int; name: String };
                class Table<T extends { id: int }> {
                  constructor(private rows: Array<T>) {}
                  column<K extends keyof T>(key: K): Array<T[K]> {
                    return this.rows.map((r) => r[key]);
                  }
                }
                function f() {
                  const u: User = { id: 1, name: "a" };
                  return new Table<User>([u]).column("name").map((s) => s.toUpperCase());
                }""")).hasToString("[A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Entity {
                  id: int = 1;
                }
                class User extends Entity {
                  name: String = "a";
                }
                function changed<T extends Entity>(o: T, ...keys: Array<keyof T>): int {
                  return keys.length;
                }
                function f() {
                  return changed(new User(), "id", "name");
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testKeysOfNamedTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Row {
                  id: int;
                  [column: string]: int;
                }
                function read(r: Row, key: keyof Row): int {
                  return r[key];
                }
                function f() {
                  const r: Row = { id: 1 };
                  r["age"] = 5;
                  return read(r, "age");
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Color {
                  Red = "r",
                  Blue = "b",
                }
                function check(name: keyof typeof Color): String {
                  return name;
                }
                function f() {
                  return check("Red");
                }""")).isEqualTo("Red");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Form {
                  title: String = "t";
                  save(): int {
                    return 1;
                  }
                }
                function action(name: keyof Form): String {
                  return name;
                }
                function f() {
                  return action("save");
                }""")).isEqualTo("save");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Codes = { 1: String; 2: String };
                function read(c: Codes, key: keyof Codes): String {
                  return c[key];
                }
                function f() {
                  return read({ 1: "a", 2: "b" }, 1);
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testListLiteralsForUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function count(x: string|number[]): int {
                  return typeof x === "string"?1: x.length
                }
                export function f(): int {
                  return count([1, 2])
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function join(x: string|string[]): string {
                  if (typeof x === "string")return x;
                  let r = "";
                  for (const s of x)r += s;
                  return r
                }
                export function f(): string {
                  return join(["a", "b"])
                }""")).isEqualTo("ab");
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
    public void testLiteralDomainWrites(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                function g(x: 1 | 2): int {
                  switch (x) {
                    case 1:
                      return 1;
                    case 2:
                      return 2;
                  }
                }
                function f() {
                  const c = 3;
                  return g(c);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: "a" | "b" = `x`;
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: 1 | 2 = 2;
                  x += 1;
                  switch (x) {
                    case 1:
                      return "a";
                    case 2:
                      return "b";
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: 1 | 2 = 2;
                  x++;
                  switch (x) {
                    case 1:
                      return "a";
                    case 2:
                      return "b";
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: 1 | 2 = 2;
                  [x] = [3];
                  switch (x) {
                    case 1:
                      return "a";
                    case 2:
                      return "b";
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: 1 | 2 = 2;
                  ({ x } = { x: 3 });
                  switch (x) {
                    case 1:
                      return "a";
                    case 2:
                      return "b";
                  }
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLiteralSelfIndexes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type R = { 0: string; 1: R[0] };
                function f() {
                  const r: R = { 0: "x", 1: "a" };
                  return r[1].toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type R = { a: string; b: R[("a")] };
                function f() {
                  const r: R = { a: "x", b: "a" };
                  return r.b.toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                type R = { 0: int; 1: R[0] };
                function g(x: R[1]) {
                  return x + 1;
                }
                function f() {
                  return g(2);
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLiteralTypesOfConstants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  readonly kind = "a";
                  go(): string {
                    return "1"
                  }
                }
                class B {
                  readonly kind = "b";
                  stop(): string {
                    return "2"
                  }
                }
                function run(x: A|B): string {
                  return x.kind === "a"?x.go(): x.stop()
                }
                export function f(): string {
                  return run(new A())+run(new B())
                }""")).isEqualTo("12");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  kind = "a" as const;
                  go(): string {
                    return "1"
                  }
                }
                class B {
                  kind = "b" as const
                }
                function run(x: A|B): string {
                  if (x.kind === "a")return x.go();
                  return ""
                }
                export function f(): string {
                  return run(new A())
                }""")).isEqualTo("1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  readonly type = "A";
                  a = 1
                }
                class B {
                  readonly type = "B";
                  b = "x"
                }
                type N = A|B;
                function g(n: N): string {
                  switch (n.type) {
                    case "A": return "a"+n.a;
                    case "B": return n.b.toUpperCase()
                  }
                }
                export function f(): Object {
                  return g(new A())+g(new B())
                }""")).isEqualTo("a1X");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Add {
                  readonly op = "add" as const;
                  constructor(public l: Ex, public r: Ex) {}
                }
                class Num {
                  readonly op = "num" as const;
                  constructor(public v: number) {}
                }
                type Ex = Add|Num;
                function ev(e: Ex): number {
                  return e.op === "num"?e.v: ev(e.l)+ev(e.r)
                }
                export function f(): Object {
                  return ev(new Add(new Num(1), new Add(new Num(2), new Num(0.5))))
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                const KINDS = ["a", "b"] as const;
                type K = typeof KINDS[number];
                function g(k: K): number {
                  switch (k) {
                    case "a": return 1;
                    case "b": return 2
                  }
                }
                export function f(): Object {
                  let s = 0;
                  for (const k of KINDS)s += g(k);
                  return s+KINDS.length
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                const A = "a", B = "b";
                type U = {t: typeof A, n: number}| {
                  t: typeof B, s: string
                };
                function g(u: U): string {
                  switch (u.t) {
                    case A: return ""+u.n/2;
                    case B: return u.s.toUpperCase()
                  }
                }
                export function f(): Object {
                  return g({t: A, n: 1})+g({t: B, s: "q"})
                }""")).isEqualTo("0.5Q");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static readonly X = "x";
                  static readonly N = 5;
                  readonly z = [1, 2]
                }
                export function f(): Object {
                  let v = A.X;
                  v = "other";
                  let n = A.N;
                  n = n/2;
                  return [v, n, A.X.toUpperCase(), new A().z.length]
                }""")).hasToString("[other, 2, X, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const k = "a";
                  let j = k;
                  j = "b";
                  const n = 5;
                  let m = n;
                  m += 0.5;
                  const o = {k, n};
                  o.n = 1.5;
                  const l = [n, k.length];
                  l.push(2.5);
                  return [j, m, o.k.toUpperCase(), o.n, l.join(), k === "a"?n: 0]
                }""")).hasToString("[b, 5.5, A, 1.5, 5,1,2.5, 5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const c = true;
                  const a = c?"x": "y";
                  let b = c?"x": "y";
                  b = "zz";
                  switch (b) {
                    case "x": return 1;
                    case "y": return 2
                  }
                  return b+a
                }""")).isEqualTo("zzx");
        Assertions.assertThat(run(jdkVersion, "$", """
                class T {
                  readonly s = "on";
                  readonly t = "off";
                  pick(b: boolean): string {
                    let r = b?this.s: this.t;
                    r = "none";
                    switch (r) {
                      case "on": return "1";
                      case "off": return "0"
                    }
                    return r
                  }
                }
                export function f(): Object {
                  return new T().pick(true)
                }""")).isEqualTo("none");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLiteralWithClassIntersection(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class Item {
                  name: String = "a";
                }
                interface Rated {
                  ratio: double;
                }
                function rate<T extends Item>(item: T): Rated & T {
                  return { ...item, ratio: 5 } as Rated & T;
                }
                function f() {
                  return rate(new Item()).ratio / 2;
                }""",
                "An object literal cannot be converted to Item");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLiteralsWithComputedKeysInConditionals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let k: string = "b";
                  let c = 1;
                  let r = c > 2 ? (c, { a: "x", b: 2 }) : { a: 300, [k]: true };
                  return JSON.stringify(r);
                }""")).isEqualTo("{\"a\":300,\"b\":true}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let k: string = "b";
                  let c = 1;
                  let r = c > 2 ? (c < 0 ? { a: "x", b: [1] } : {}) : { a: ["a"], [k]: 1 };
                  return JSON.stringify(r);
                }""")).isEqualTo("{\"a\":[\"a\"],\"b\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let c = 1;
                  let r = c > 2 ? (c < 0 ? { a: "x", b: [1] } : {}) : { a: ["a"], b: 1 };
                  return JSON.stringify(r);
                }""")).isEqualTo("{\"a\":[\"a\"],\"b\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let c = 1;
                  let r = c > 2 ? (c < 0 ? { a: "x", b: [1] } : { a: 1 }) : { a: ["a"], b: 1 };
                  return JSON.stringify(r);
                }""")).isEqualTo("{\"a\":[\"a\"],\"b\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let c = 1;
                  let r = c > 2 ? { a: ["a"], b: 1 } : (c < 0 ? { a: "x", b: [1] } : { a: 1 });
                  return JSON.stringify(r);
                }""")).isEqualTo("{\"a\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let c = 1;
                  let x = { a: "x" };
                  let r = c > 2 ? x : { a: 1, b: 2 };
                  let s = c > 2 ? x : { a: 1, ...{ c: 2 } };
                  return JSON.stringify([r, s]);
                }""")).isEqualTo("[{\"a\":1,\"b\":2},{\"a\":1,\"c\":2}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMemberTypesAcrossDeclarations(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Product {
                  price: double = 1.5;
                  sizes: Array<double> = [1.5];
                }
                interface Label {
                  price: Product["price"];
                  size: Product["sizes"][number];
                }
                function f() {
                  const l: Label = { price: 5, size: 3 };
                  return [l.price / 2, l.size / 2];
                }""")).hasToString("[2.5, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Label {
                  price: Product["price"];
                  size: Product["sizes"][number];
                }
                class Product {
                  price: double = 1.5;
                  sizes: Array<double> = [1.5];
                }
                function f() {
                  const l: Label = { price: 5, size: 3 };
                  return [l.price / 2, l.size / 2];
                }""")).hasToString("[2.5, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Product {
                  format(n: int): String {
                    return `p${n}`;
                  }
                }
                interface Label {
                  format: Product["format"];
                }
                function f() {
                  const l: Label = { format: (n) => `l${n}` };
                  return l.format(5).toUpperCase();
                }""")).isEqualTo("L5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function format(n: int): String {
                  return `p${n}`;
                }
                interface Label {
                  format: typeof format;
                }
                function f() {
                  const l: Label = { format };
                  return l.format(5).toUpperCase();
                }""")).isEqualTo("P5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Label {
                  format: Product["format"];
                }
                interface Product {
                  format(n: int): String;
                }
                function f() {
                  const l: Label = { format: (n) => `l${n}` };
                  return l.format(5).toUpperCase();
                }""")).isEqualTo("L5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function format(n: int): String {
                  return `p${n}`;
                }
                class Label {
                  format: typeof format = format;
                }
                function f() {
                  return new Label().format(5).toUpperCase();
                }""")).isEqualTo("P5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Measures {
                  last: Measures["fourth"];
                  fourth: Measures["third"];
                  third: Measures["second"];
                  second: Measures["first"];
                  first: double;
                }
                function f() {
                  const m: Measures = { first: 1, second: 2, third: 3, fourth: 4, last: 5 };
                  return m.last / 2;
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMemberTypesFromConstants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const KINDS = ["a", "b"] as const;
                type Kind = typeof KINDS[number];
                class Item {
                  kind: Kind = "a";
                }
                function f() {
                  return new Item().kind;
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                const KINDS = ["a", "b"] as const;
                type Kind = typeof KINDS[number];
                interface Item {
                  kind: Kind;
                }
                function f() {
                  const i: Item = { kind: "b" };
                  return i.kind;
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                const half = (a: number) => a / 2;
                type Fn = typeof half;
                class Runner {
                  constructor(public run: Fn = half) {}
                }
                function f() {
                  return new Runner().run(5);
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMethodsOfUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Dog {
                  speak(): string {
                    return "w"
                  }
                }
                class Cat {
                  speak(): string {
                    return "m"
                  }
                }
                function g(x: Dog|Cat): string {
                  return x.speak()
                }
                export function f(): string {
                  return g(new Dog())+g(new Cat())
                }""")).isEqualTo("wm");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Pet {
                  speak(): string
                }
                class Dog implements Pet {
                  speak(): string {
                    return "w"
                  }
                }
                class Cat implements Pet {
                  speak(): string {
                    return "m"
                  }
                }
                export function f(): string {
                  const l: Array<Dog|Cat> = [new Dog(), new Cat()];
                  return l.map(x => x.speak()).join("")
                }""")).isEqualTo("wm");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  t: "a";
                  go(): string
                }
                interface B {
                  t: "b";
                  go(): string
                }
                function g(x: A|B): string {
                  return x.go()
                }
                export function f(): string {
                  return g({t: "a", go: () => "1"})+g({t: "b", go: () => "2"})
                }""")).isEqualTo("12");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|Array<string>): boolean {
                  return x.includes("a")
                }
                export function f(): boolean {
                  return g("abc") && g(["a"])
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  run(): string {
                    return "A"
                  }
                }
                class B {
                  run(): number {
                    return 1
                  }
                }
                function g(x: A|B): string {
                  const r = x.run();
                  return typeof r === "string"?r: ""+r/2
                }
                export function f(): Object {
                  return g(new A())+g(new B())
                }""")).isEqualTo("A0.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(x: number, y: string = "d"): string {
                    return x+y
                  }
                }
                class B {
                  m(x: number): string {
                    return "B"+x
                  }
                }
                export function f(): Object {
                  const l: Array<A|B> = [new A(), new B()];
                  let i = 0;
                  return l.map(o => o.m(i++)).join()+i
                }""")).isEqualTo("0d,B12");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|Array<number>): number {
                  return x.length+x.indexOf(x[0] as any)
                }
                function h(x: string|Array<string>): Object {
                  return x.slice(1)
                }
                export function f(): Object {
                  return [g("abc"), g([5, 6]), h("abc"), h(["p", "q"])]
                }""")).hasToString("[3.0, 2.0, bc, [q]]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(x: number): string {
                    return "A"+x
                  }
                }
                class B {
                  m(x: number): string {
                    return "B"+x
                  }
                }
                let n = 0;
                function nx(): number {
                  n++;
                  return n
                }
                export function f(): Object {
                  const l: Array<A|B> = [new A(), new B(), new A()];
                  let r = "";
                  for (const o of l)r += o.m(nx())+o.m(nx()+nx());
                  return r+n
                }""")).isEqualTo("A1A5B4B11A7A179");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(g: (x: number) => number): number {
                    return g(1)
                  }
                }
                class B {
                  m(g: (x: number) => number): number {
                    return g(2)
                  }
                }
                function h(o: A|B, k: number): number {
                  return o.m(x => x/4+k)
                }
                export function f(): Object {
                  return [h(new A(), 1), h(new B(), 2)]
                }""")).hasToString("[1.25, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  log: Array<string> = [];
                  add(s: string): void {
                    this.log.push("a"+s)
                  }
                }
                class B {
                  log: Array<string> = [];
                  add(s: string): void {
                    this.log.push("b"+s)
                  }
                }
                export function f(): Object {
                  const a = new A(), b = new B();
                  for (const o of [a, b] as Array<A|B>) {
                    o.add("x");
                    o.add(o.log.length+"")
                  }
                  return a.log.join()+b.log.join()
                }""")).isEqualTo("ax,a1bx,b1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  next?: A|B;
                  v(): string {
                    return "a"
                  }
                }
                class B {
                  next?: A|B;
                  v(): string {
                    return "b"
                  }
                }
                export function f(): Object {
                  const a = new A();
                  a.next = new B();
                  a.next.next = new A();
                  return a.next.v()+a.next.next!.v()+(a.next.next?.next?.v() ?? "-")
                }""")).isEqualTo("ba-");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamedIndexesInRecursiveAliases(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Key = "id";
                type Item = { id: String; parent: Item[Key] };
                function f() {
                  const item: Item = { id: "a", parent: "b" };
                  return item.parent.toUpperCase();
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = { id: String; code: int; link: Item["id" | "code"] };
                function f() {
                  const item: Item = { id: "a", code: 1, link: "b" };
                  return "" + item.link;
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNarrowerInheritedField(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Base {
                  size?: number;
                  limit: number | null = 1;
                }
                class Child extends Base {
                  size: number = 7;
                  limit: number = 5;
                }
                function f() {
                  const c = new Child();
                  return c.size / 2 + c.limit / 2;
                }""")).isEqualTo(6.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNestedNumericConstraints(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Shape = { size: { width: double } };
                function same<T extends Shape>(shape: T): T {
                  return shape;
                }
                function f() {
                  return same({ size: { width: 5 } }).size.width / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T extends Array<double>>(list: T): T {
                  return list;
                }
                function same<T extends Record<String, double>>(map: T): T {
                  return map;
                }
                function f() {
                  return [first([5])[0] / 2, same({ a: 5 })["a"] / 2];
                }""")).hasToString("[2.5, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { ratio: double };
                function create<T extends Options>(factory: () => T): T {
                  return factory();
                }
                function f() {
                  return create(() => ({ ratio: 5 })).ratio / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Range = { size: long };
                function same<T extends Range>(range: T): T {
                  return range;
                }
                function f() {
                  return same({ size: 2147483647 }).size + 1;
                }""")).isEqualTo(2147483648L);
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
    public void testNumericIndexedTypeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function get<T, K extends keyof T>(x: T, k: K): T[K] {
                  return x[k];
                }
                function f() {
                  const a: [int, string] = [1, "s"];
                  return get(a, 1).toUpperCase();
                }""")).isEqualTo("S");
        Assertions.assertThat(run(jdkVersion, "$", """
                function get<T, K extends keyof T>(x: T, k: K): T[K] {
                  return x[k];
                }
                function f() {
                  const a = { 1: "a", 2: 5 };
                  return get(a, 1).toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function get<T, K extends keyof T>(x: T, k: K): T[K] {
                  return x[k];
                }
                function f() {
                  const a: [int, string] = [1, "s"];
                  return get(a, "1").toUpperCase();
                }""")).isEqualTo("S");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericKeyTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Names = Record<int, String>;
                function get(names: Names, id: keyof Names): String {
                  return names[id];
                }
                function f() {
                  return get({ 1: "a", 2: "b" }, 2);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Names {
                  [id: int]: String;
                }
                function get(names: Names, id: keyof Names): String {
                  return names[id];
                }
                function f() {
                  return get({ 1: "a", 2: "b" }, 2);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function get<T, K extends keyof T>(source: T, key: K): T[K] {
                  return source[key];
                }
                function f() {
                  const names: Record<int, String> = { 1: "a" };
                  return [get(names, 1), get({ x: "b" }, "x")];
                }""")).hasToString("[a, b]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericRecordsWithStringKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const codes: Record<int, String> = { 1: "a" };
                  const texts: Record<string, String> = codes;
                  texts["5"] = "z";
                  return [texts["1"], codes[5]];
                }""")).isEqualTo(List.of("a", "z"));
        Assertions.assertThat(run(jdkVersion, "$", """
                function read(x: Record<string, String>): String;
                function read(x: Record<int, String>): int;
                function read(x: any): any { return 2; }
                function f() {
                  const codes: Record<int, String> = { 1: "a" };
                  return read(codes) + 1;
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericTupleConstraints(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function same<T extends [double, long]>(x: T): T {
                  return x;
                }
                function f() {
                  const a = same([5, 2147483647]);
                  return [a[0] / 2, a[1] + 1];
                }""")).isEqualTo(List.of(2.5D, 2147483648D));
        Assertions.assertThat(run(jdkVersion, "$", """
                function same<T extends [double, string]>(x: T): T {
                  return x;
                }
                function f() {
                  const a = same([5, "abc"]);
                  return a[1].toUpperCase() + a[0] / 2;
                }""")).isEqualTo("ABC2.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T extends [double, long]>(x: T): T {
                  return x;
                }
                function f() {
                  return first([5, 2147483647])[1] + 1;
                }""")).isEqualTo(2147483648L);
        Assertions.assertThat(run(jdkVersion, "$", """
                function same<T extends [double, ...string[]]>(x: T): T {
                  return x;
                }
                function f() {
                  return same([2, "b", "a"])[2].toUpperCase();
                }""")).isEqualTo("A");
        assertNotCompilable(jdkVersion, """
                function same<T extends [double, string]>(x: T): T {
                  return x;
                }
                function f() {
                  return same([2, 4]);
                }""", "Type int cannot be converted to String");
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
    public void testObjectTypeMemberChecks(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                type User = { id: int };
                class Item {
                  name: String = "a";
                }
                function id(user: User): int {
                  return user.id;
                }
                function f() {
                  return id(new Item());
                }""",
                "The members of Item do not fit the required object type");
        assertNotCompilable(jdkVersion, """
                type User = { id: int };
                type Group = { name: String };
                function id(user: User): int {
                  return user.id;
                }
                function f() {
                  const group: Group = { name: "a" };
                  return id(group);
                }""",
                "The members of Object do not fit the required object type");
        assertNotCompilable(jdkVersion, """
                type User = { id: int };
                class Item {
                  id: String = "a";
                }
                function f() {
                  const users: Array<User> = [new Item()];
                  const id: int = users[0].id;
                  return id;
                }""",
                "The members of Item do not fit the required object type");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testObjectTypesOfArrowParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Point = {x: number;y: number};
                const ratio = (p: Point) => p.x/p.y;
                export function f(): number {
                  return ratio({x: 1, y: 2})
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                const upper = (p: {name: string}) => p.name.toUpperCase();
                export function f(): string {
                  return upper({name: "Ada"})
                }""")).isEqualTo("ADA");
        Assertions.assertThat(run(jdkVersion, "$", """
                const half = ({n}: {n: number}) => n/2;
                export function f(): number {
                  return half({n: 1})
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Point = {x: number;y: number};
                export function f(): Object {
                  const l = [{x: 1, y: 2}, {x: 3, y: 4}];
                  return l.map((p: Point) => p.x/p.y)
                }""")).hasToString("[0.5, 0.75]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const g = (x: string|number) => typeof x === "number"?x/2: 0;
                export function f(): number {
                  return g(1)
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type U = {k: "a", v: number}| {
                  k: "b", v: string
                };
                const g = (u: U) => u.k === "b"?u.v.toUpperCase(): "";
                export function f(): string {
                  return g({k: "b", v: "z"})
                }""")).isEqualTo("Z");
        Assertions.assertThat(run(jdkVersion, "$", """
                const half = function(p: {n: number}) {
                  return p.n/2
                };
                export function f(): number {
                  return half({n: 1})
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  show = (p: {name: string}) => p.name.toUpperCase()
                }
                export function f(): string {
                  return new C().show({name: "a"})
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                const g = (x: string|Array<string>) => typeof x === "string"?x: x.join("-");
                export function f(): string {
                  return g(["a", "b"])
                }""")).isEqualTo("a-b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOmittedDefaultTypeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Gauge<T = double> {
                  value: T;
                  constructor(value: T) {
                    this.value = value;
                  }
                }
                class Panel {
                  gauge: Gauge = new Gauge(5);
                  half(): double {
                    return this.gauge.value / 2;
                  }
                }
                function f() {
                  return new Panel().half();
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Message<T = String> {
                  body: T;
                }
                function show(l: Array<Message>): String {
                  return l[0].body.toUpperCase();
                }
                function f() {
                  return show([{ body: "a" }]);
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Repository<K = String> {
                  abstract key(): K;
                }
                class Users extends Repository {
                  key(): String {
                    return "a";
                  }
                }
                function f() {
                  const r: Repository = new Users();
                  return r.key().toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOpenAndInheritedKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Sizes = { total: int; [name: String]: int };
                function size(sizes: Sizes, name: keyof Sizes): int {
                  return sizes[name];
                }
                function f() {
                  return size({ total: 3, a: 1 }, "a");
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                type Entity = HasId & Named;
                function get<K extends keyof Entity>(entity: Entity, key: K) {
                  return entity[key];
                }
                function f() {
                  return get({ id: 1, name: "a" }, "name").toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOpenIntersectionMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function half<T>(item: T & { ratio: double }): double {
                  return item.ratio / 2;
                }
                function f() {
                  return half({ name: "a", ratio: 5 });
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Aged {
                  age: int;
                }
                interface Named {
                  name: String;
                }
                function describe<T extends Named>(item: T & { age: int }): String {
                  return item.name.toUpperCase() + (item.age + 1);
                }
                function f() {
                  return describe({ name: "a", age: 5 });
                }""")).isEqualTo("A6");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Point {
                  x: int;
                }
                function total<T extends Point>(points: Array<T & { y: int }>): int {
                  let sum = 0;
                  for (const p of points) sum += p.x * p.y;
                  return sum;
                }
                function f() {
                  return total([{ x: 1, y: 2 }, { x: 3, y: 4 }]);
                }""")).isEqualTo(14);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Rated {
                  ratio: double;
                }
                function half<T>(item: Rated & T): double {
                  return item.ratio / 2;
                }
                function f() {
                  return half({ name: "a", ratio: 5 });
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Named {
                  name: String;
                }
                interface Rated {
                  ratio: double;
                }
                function show<T extends Named>({ name, ratio }: T & Rated): String {
                  return name + ratio / 2;
                }
                function f() {
                  return show({ name: "a", ratio: 5 });
                }""")).isEqualTo("a2.5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalMethodArgumentsInStructuralAssignments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Format = { format(value: int): String };
                class Printer {
                  format(value: int, base: int = 10): String {
                    return value + "/" + base;
                  }
                }
                function print(format: Format): String {
                  return format.format(5);
                }
                function f() {
                  return print(new Printer());
                }""")).isEqualTo("5/10");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Load = { load: (id: int) => String };
                class Loader {
                  load(id: int, language?: String): String {
                    return id + (language ?? "-");
                  }
                }
                function f() {
                  const load: Load = new Loader();
                  return load.load(3);
                }""")).isEqualTo("3-");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalReadsOnIntersections(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                class A {
                  y: int = 2;
                }
                class B extends A {
                  x: int = 1;
                }
                function read(a: I & A) {
                  return a?.y;
                }
                function f() {
                  return read(new B());
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                class A {
                  get y() {
                    return 2;
                  }
                }
                class B extends A {
                  x: int = 1;
                }
                function read(a: I & A) {
                  return a?.y;
                }
                function f() {
                  return read(new B());
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                class A {
                  y: int = 2;
                }
                class B extends A implements I {
                  x: int = 1;
                }
                function read(a: I & A) {
                  return a?.y;
                }
                function f() {
                  return read(new B());
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                interface J {
                  y: int;
                }
                class B {
                  x = 1;
                  y = 2;
                }
                function read(a: I & J) {
                  return a?.y;
                }
                function f() {
                  return read(new B());
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                class A {
                  y: int = 2;
                }
                class B extends A {
                  x: int = 1;
                }
                function read(a: A & I) {
                  return a?.x;
                }
                function f() {
                  return read(new B());
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                interface J {
                  y: int;
                }
                class B {
                  x = 1;
                  y = 2;
                }
                function read(a: I & J) {
                  return a?.["y"];
                }
                function f() {
                  return read(new B());
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                interface J {
                  y: int;
                }
                class B {
                  x = 1;
                  y = 2;
                }
                function read(a: (I & J) | null) {
                  return a?.y;
                }
                function f() {
                  return [read(null), read(new B())];
                }""")).hasToString("[null, 2]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalSourcesForRequiredProperties(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                type T = { x: string };
                function use(a: T) {
                  return a.x.toUpperCase();
                }
                function f() {
                  const a: { x?: string } = {};
                  return use(a);
                }""",
                "The members of Object do not fit the required object type");
        assertNotCompilable(jdkVersion, """
                type T = { x: int };
                function use(a: T) {
                  return a.x;
                }
                function f() {
                  const a: { x?: int } = {};
                  return use(a);
                }""",
                "The members of Object do not fit the required object type");
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = { x: int };
                function use(a: T) {
                  return a.x;
                }
                function g(a: { x?: int }) {
                  if ("x" in a) return use(a);
                  return 0;
                }
                function f() {
                  return g({ x: 1 });
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPredicatesWithOmittedParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  id: int;
                }
                interface Admin extends User {
                  role: String;
                }
                function isAdmin(user: User, strict = true): user is Admin {
                  return "role" in user;
                }
                function f() {
                  const user: User = { id: 1, role: "a" } as Admin;
                  return isAdmin(user) ? user.role.toUpperCase() : "";
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  id: int;
                }
                interface Admin extends User {
                  role: String;
                }
                class Access {
                  isAdmin(user: User, area?: String): user is Admin {
                    return "role" in user;
                  }
                }
                function f() {
                  const user: User = { id: 1, role: "a" } as Admin;
                  return new Access().isAdmin(user) ? user.role.toUpperCase() : "";
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testQualifiedTypeQueries(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const config = { db: { host: "h", port: 80 } };
                type Db = typeof config.db;
                function url(d: Db): String {
                  return d.host.toUpperCase() + d.port;
                }
                function f() {
                  return url(config.db);
                }""")).isEqualTo("H80");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Settings {
                  static defaults: Array<String> = ["a"];
                }
                function first(l: typeof Settings.defaults): String {
                  return l[0].toUpperCase();
                }
                function f() {
                  return first(Settings.defaults);
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace Names {
                  export const MAIN = { title: "t" };
                }
                function show(n: typeof Names.MAIN): String {
                  return n.title.toUpperCase();
                }
                function f() {
                  return show(Names.MAIN);
                }""")).isEqualTo("T");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Math2 {
                  static inc(n: int): int {
                    return n + 1;
                  }
                }
                function apply(h: typeof Math2.inc): int {
                  return h(5);
                }
                function f() {
                  return apply(Math2.inc);
                }""")).isEqualTo(6);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testQueriesOnInstanceMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Formatter {
                  format(value: int): String {
                    return "n" + value;
                  }
                }
                const formatter = new Formatter();
                type Format = typeof formatter.format;
                function f() {
                  const format: Format = (value) => "x" + value;
                  return format(1);
                }""")).isEqualTo("x1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Api {
                  load(name: String): String;
                }
                const api: Api = { load: (name) => "file " + name };
                function run(load: typeof api.load): String {
                  return load("a");
                }
                function f() {
                  return run((name) => name.toUpperCase());
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testQueriesOnPendingMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Settings {
                  constructor(public ratio: double) {}
                }
                const SETTINGS = new Settings(5);
                const RATIO = SETTINGS.ratio;
                class Meter {
                  ratio(): typeof RATIO {
                    return 5;
                  }
                }
                function f() {
                  return new Meter().ratio() / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  ratio: double;
                }
                const SETTINGS: Settings = { ratio: 5 };
                const RATIO = SETTINGS.ratio;
                function ratio(): typeof RATIO {
                  return 5;
                }
                function f() {
                  return ratio() / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Base {
                  ratio: double = 5;
                }
                class Settings extends Base {}
                const SETTINGS = new Settings();
                const DEFAULTS = { ratio: SETTINGS.ratio };
                interface Options {
                  values: typeof DEFAULTS;
                }
                function f() {
                  const options: Options = { values: { ratio: 5 } };
                  return options.values.ratio / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Offer {
                  price: Product["price"];
                }
                class Product {
                  constructor(public price: double) {}
                }
                function f() {
                  const offer: Offer = { price: 5 };
                  return offer.price / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T> {
                  constructor(private readonly value: T) {}
                  get(): T {
                    return this.value;
                  }
                }
                const DEFAULTS = { ratio: new Box(2.5).get() };
                type Ratio = (typeof DEFAULTS)["ratio"];
                class Meter {
                  ratio: Ratio = 5;
                }
                function f() {
                  return new Meter().ratio / 2;
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReadonlyPredicates(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                type Ident = { id: int };
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                function f() {
                  const x = { id: 2, name: "a" } as const;
                  if (has(x)) x.id++;
                  return x.id;
                }""",
                "Cannot change x.id");
        assertNotCompilable(jdkVersion, """
                type Ident = { id: int };
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                function f() {
                  const x = { id: 2, name: "a" } as const;
                  if (has(x)) delete x.id;
                  return x.id;
                }""",
                "Cannot change x.id");
        assertNotCompilable(jdkVersion, """
                type Ident = { id: int };
                function has(x: any): x is Ident {
                  return x.id !== undefined;
                }
                function f() {
                  const x = { id: 2, name: "a" } as const;
                  if (has(x)) x.id = 3;
                  return x.id;
                }""",
                "Cannot change x.id");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRecordFirstIntersectionMembers(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                interface I {
                  x: int;
                }
                function f() {
                  const a: Record<string, int> & I = { y: 2 };
                  return a.x;
                }""",
                "The property x of the interface I & LinkedHashMap is missing");
        assertNotCompilable(jdkVersion, """
                interface I {
                  x: int;
                }
                function f() {
                  const a: Record<string, any> & I = { x: "oops", y: 2 };
                  const b: I = a;
                  return b.x;
                }""",
                "Type String cannot be converted to int");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: string;
                }
                function f() {
                  const a: Record<string, any> & I = { x: "hello", y: 2 };
                  return a.x.toUpperCase();
                }""")).isEqualTo("HELLO");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: string;
                }
                function f() {
                  const a: Record<string, any> & I = { x: "hello", y: 2 };
                  a.x = 3;
                  return a.x;
                }""")).isEqualTo("3");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRecordIntersectionDeletion(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                function use(a: I) {
                  return a.x;
                }
                function f() {
                  const a: I & Record<string, int> = { x: 1, y: 2 };
                  return delete a.y;
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                function use(a: I) {
                  return a.x;
                }
                function f() {
                  const a: I & Record<string, int> = { x: 1, y: 2 };
                  const d = delete a["y"];
                  return [d, "y" in a];
                }""")).hasToString("[true, false]");
        assertNotCompilable(jdkVersion, """
                interface I {
                  x: int;
                }
                function use(a: I) {
                  return a.x;
                }
                function f() {
                  const a: Record<string, int> & I = { x: 1, y: 2 };
                  const d = delete a.x;
                  return [d, a.x, JSON.stringify(a)];
                }""",
                "Cannot delete required property x");
        assertNotCompilable(jdkVersion, """
                interface I {
                  x: int;
                }
                function f() {
                  const a: Record<string, int> & I = { x: 1, y: 2 };
                  const b: I = a;
                  delete a.x;
                  return b.x;
                }""",
                "Cannot delete required property x");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRecursiveAliasesInArrowParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Tree<T> = { value: T; children: Array<Tree<T>> };
                const sum = (tree: Tree<int>): int =>
                  tree.value + tree.children.reduce((total, child) => total + sum(child), 0);
                function f() {
                  return sum({ value: 1, children: [{ value: 2, children: [] }] });
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Tree<T> = { value: T; children: Array<Tree<T>> };
                function f() {
                  const value = (tree: Tree<int>) => tree.value;
                  return value({ value: 1, children: [] });
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Tree<T> = { value: T; children: Array<Tree<T>> };
                class Printer {
                  private readonly show: (tree: Tree<String>) => String = (tree) => tree.value;
                  print(tree: Tree<String>): String {
                    return this.show(tree);
                  }
                }
                function f() {
                  return new Printer().print({ value: "a", children: [] });
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRecursiveArgumentInference(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type NodeA<T> = { v: T; next?: NodeA<Array<T>> };
                function id<T>(x: NodeA<T>): T {
                  return x.v;
                }
                function asB(a: NodeA<string>) {
                  return id(a);
                }
                function f() {
                  return asB({ v: "v" });
                }""")).isEqualTo("v");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRecursiveKeyConstraints(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function total<T extends Record<keyof T, int>>(o: T): T {
                  return o;
                }
                function f() {
                  return total({ a: 1, b: 2 }).b;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Store<T extends Record<keyof T, any>> {
                  constructor(public state: T) {}
                  get<K extends keyof T>(key: K): T[K] {
                    return this.state[key];
                  }
                }
                function f() {
                  return new Store({ a: "x" }).get("a");
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                function size<T extends Array<T[number]>>(l: T): int {
                  return l.length;
                }
                function f() {
                  return size([1]);
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Patch<Q> = { [K in keyof Q]?: Q[K] };
                function check<T extends Patch<T>>(o: T): int {
                  return 1;
                }
                function f() {
                  return check({ id: 1 });
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRequiredMembersAfterPredicates(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Draft = { id?: int; name: String };
                function isSaved(draft: any): draft is { id: int } {
                  return draft.id !== undefined;
                }
                function idOf(saved: { id: int }): int {
                  return saved.id;
                }
                function read(draft: Draft): int {
                  return isSaved(draft) ? idOf(draft) : 0;
                }
                function f() {
                  return [read({ id: 1, name: "a" }), read({ name: "b" })];
                }""")).isEqualTo(List.of(1, 0));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRequiredPropertiesOfContextualObjects(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                type T = { x: int };
                function use(a: T) {
                  return a.x;
                }
                function f() {
                  return use({});
                }""",
                "Missing required property x");
        assertNotCompilable(jdkVersion, """
                type T = { x: int };
                function use(a: T) {
                  return a.x;
                }
                function f() {
                  return use({ y: 1 });
                }""",
                "Missing required property x");
        assertNotCompilable(jdkVersion, """
                type T = { x: int };
                function use(a: T) {
                  return a.x;
                }
                function f() {
                  const a = { y: 1 };
                  return use({ ...a });
                }""",
                "Missing required property x");
        assertNotCompilable(jdkVersion, """
                type T = { x: int };
                function f() {
                  const a: T = {};
                  return a.x;
                }""",
                "Missing required property x");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRestParametersAsLists(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(...l: Array<string>): string {
                  return l.map(x => x.toUpperCase()).join("")
                }
                export function f(): string {
                  return g("a", "b")
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                function total(start: number, ...l: Array<number>): number {
                  return l.reduce((s, x) => s+x, start)
                }
                export function f(): number {
                  return total(2, 1, 2.5)
                }""")).isEqualTo(5.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const g = (...n: Array<number>) => n.reduce((a, b) => a+b, 0);
                  const h = (p: string, ...r: Array<string>) => r.map(x => p+x);
                  return [g(1, 2.5), g(), h("a", "b", "c").join()]
                }""")).hasToString("[3.5, 0, ab,ac]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function mx(...n: Array<number>): number {
                  let m = n[0];
                  for (const x of n)if (x>m)m = x;
                  return m
                }
                class L {
                  l: Array<string> = [];
                  add(...x: Array<string>): this {
                    this.l = this.l.concat(x);
                    x.push("z");
                    return this
                  }
                }
                export function f(): Object {
                  return [mx(1, 5, 2.5)/2, new L().add("a", "b").add().l.join()]
                }""")).hasToString("[2.5, a,b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function tag(s: string, ...v: Array<any>): string {
                  const o = () => v.length;
                  return s+v.join("|")+o()
                }
                export function f(): Object {
                  return tag("a", 1, "b", null, [1, 2])
                }""")).isEqualTo("a1|b||1,24");
        Assertions.assertThat(run(jdkVersion, "$", """
                class L {
                  private l: Array<string>;
                  constructor(...x: Array<string>) {
                    this.l = x;
                    x = x.filter(y => y !== "b");
                    this.l = [...this.l, ...x]
                  }
                  static of(...x: Array<string>): L {
                    const l = new L();
                    l.l = x.map(y => y+"!");
                    return l
                  }
                  s(): string {
                    return this.l.join()
                  }
                }
                class M extends L {
                  constructor(p: string, ...q: Array<string>) {
                    super(p, "b");
                    q.push("z");
                    this.e = q
                  }
                  e: Array<string>
                }
                export function f(): Object {
                  return [new L("a", "b", "c").s(), L.of("q").s(), new M("m", "n").s(), new M("m", "n").e.join()]
                }""")).hasToString("[a,b,c,a,c, q!, m,b,m, n,z]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Lg {
                  log(l: string, ...a: Array<any>): string
                }
                class C implements Lg {
                  log(l: string, ...a: Array<any>): string {
                    const g = () => a.length;
                    a.push(1);
                    return l+a.join("|")+g()
                  }
                }
                export function f(): Object {
                  const l: Lg = new C();
                  const m: Lg = {log: (x, ...y) => x+y.map(z => z+"").join("")};
                  return l.log("a", 1, "b")+l.log("e")+m.log("q", 5, 6)
                }""")).isEqualTo("a1|b|13e11q56");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: number, b: string = "d", ...c: Array<number>): string {
                  return a+b+c.reduce((x, y) => x+y, 0)
                }
                export function f(): Object {
                  return g(1)+g(1, "x")+g(1, undefined, 2, 3)+g(1, "y", 2.5)
                }""")).isEqualTo("1d01x01d51y2.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function sum(l: number[]): number {
                  let s = 0;
                  for (const x of l)s += x;
                  return s
                }
                function h(...x: Array<number>): number {
                  return sum(x)+x.length
                }
                function r(n: number, ...x: Array<number>): number {
                  return n === 0?h(1, 2, 3): r(n-1)
                }
                export function f(): Object {
                  return [h(1, 2.5), r(2)]
                }""")).hasToString("[5.5, 9.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testResultsOfReduce(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return ["a", "b"].reduce((r, x) => r+x, "").toUpperCase()
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return ["a", "b"].reduce<Array<string>>((r, x) => {
                    r.push(x+x);
                    return r
                  }, []).join()
                }""")).isEqualTo("aa,bb");
        Assertions.assertThat(run(jdkVersion, "$", """
                type S = {n: number;l: Array<string>};
                export function f(): string {
                  const s = ["a", "b"].reduce((s, x) => ({n: s.n+1, l: [...s.l, x]}), {n: 0, l: []} as S);
                  return s.l.join()
                }""")).isEqualTo("a,b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class V {
                  constructor(public n: number) {}
                  add(o: V): V {
                    return new V(this.n+o.n)
                  }
                }
                export function f(): number {
                  return [new V(1), new V(2)].reduce((a, b) => a.add(b)).add(new V(5)).n
                }""")).isEqualTo(8.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const l = ["a", "bb"].map<number>(x => x.length);
                  return l[1]/4
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  return [1, 2, 3].reduce<number>((a, x) => a+x/2, 0)
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type S = {n: number;l: Array<string>};
                function add(s: S, x: string): S {
                  return {n: s.n+1, l: [...s.l, x]}
                }
                export function f(): string {
                  return ["x", "y"].reduce(add, {n: 0, l: []}).l.join()
                }""")).isEqualTo("x,y");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r = ["a", "bb", "a"].reduce<Record<string, number>>((m, x) => {
                    m[x] = (m[x] ?? 0)+1;
                    return m
                  }, {});
                  return JSON.stringify(r)+r["a"]/4
                }""")).isEqualTo("{\"a\":2,\"bb\":1}0.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Record<string, Array<string>> = ["ab", "ac", "b"].reduce((m, x) => {
                    (m[x[0]] ??= []).push(x);
                    return m
                  }, {} as Record<string, Array<string>>);
                  return JSON.stringify(r)
                }""")).isEqualTo("{\"a\":[\"ab\",\"ac\"],\"b\":[\"b\"]}");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [1.5, 2, 3].reduce((a, b) => a>b?a: b)/2+[["a", 1], ["b", 2]].map(p => p[0]).join()
                }""")).isEqualTo("1.5a,b");
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = {n: string, v: number};
                export function f(): Object {
                  const ps: Array<P> = [{n: "a", v: 1}, {n: "b", v: 2}];
                  const m = ps.reduce((b, p) => p.v>b.v?p: b);
                  const t = ps.reduce((s, p) => s+p.v, 0.5);
                  return m.n.toUpperCase()+t+ps.reduceRight((s, p) => s+p.n, "")
                }""")).isEqualTo("B3.5ba");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSatisfiesWithDeclaredType(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = {x: number};
                export function f(): number {
                  const p = {x: 1} satisfies P;
                  return p.x/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): number {
                  const l = [1] satisfies Array<number>;
                  return l[0]/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type P = {x: number};
                export function f(): Object {
                  const p = {x: 1} satisfies P;
                  const c = {red: [255, 0, 0], green: "#0f0"} satisfies Record<string, Array<number>|string>;
                  return [p.x/2, c.green.toUpperCase(), c.red[0]/2]
                }""")).hasToString("[0.5, #0F0, 127.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Rt = Record<string, {path: string, n?: number}>;
                export function f(): Object {
                  const r = {home: {path: "/"}, about: {path: "/a", n: 1}} satisfies Rt;
                  return r.home.path+r.about.path.toUpperCase()+r.about.n/2
                }""")).isEqualTo("//A0.5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSatisfiesWithMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  get(): number;
                }
                function f() {
                  let x = {
                    x: 5,
                    get() {
                      return this.x / 2;
                    }
                  } satisfies P;
                  return x.get();
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  get(): number;
                  y?: string;
                }
                function f() {
                  let x = {
                    x: 5,
                    get() {
                      return this.x / 2;
                    },
                  } satisfies P;
                  x.x = 7;
                  let p: P = x;
                  return [x.get(), p.get(), p.y ?? "u", p === (x as any)].join();
                }""")).isEqualTo("3.5,3.5,u,true");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSatisfiesWithOtherExpressions(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = "no" satisfies number;
                  return x;
                }""", "The expression does not satisfy the type number");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = { x: "bad" };
                  let y = x satisfies { x: number };
                  return y.x;
                }""", "The expression does not satisfy the type { x: number }");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = { ...{ x: "bad" } } satisfies { x: number };
                  return x.x;
                }""", "The expression does not satisfy the type { x: number }");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = { ...{ y: true } } satisfies { x: number };
                  return JSON.stringify(x);
                }""", "The expression does not satisfy the type { x: number }");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [...["bad"]] satisfies Array<number>;
                  return x[0];
                }""", "The expression does not satisfy the type Array<number>");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSatisfiesWithTuples(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: [number, string] = [1, "a"];
                  let b: [number, string, number] = [...a, 5];
                  return b[2] / 2;
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [1] satisfies [number, number];
                  return x.length;
                }""", "The expression does not satisfy the type [number, number]");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [1, 2, 3] satisfies [number, number];
                  return x.length;
                }""", "The expression does not satisfy the type [number, number]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let a: [number, string] = [1, "a"];
                  let b: [number, string, number] = [...a, 5];
                  let c: [string, ...number[]] = ["s", ...[1, 2], 3];
                  let d: [number, number, number] = [...[1, 2] as [number, number], 7];
                  return [b[2] / 2, b[1], c.length, (c[1] as number) / 2, d[2] / 2, d[0] / 2].join();
                }""")).isEqualTo("2.5,a,4,0.5,3.5,0.5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSatisfiesWithUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = { k: "num", v: 5 } satisfies { k: "str"; s: string } | { k: "num"; v: number };
                  return x.v / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = { k: "num", v: 5 } satisfies { k: "str"; v: string } | { k: "num"; v: number };
                  return x.v / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = [5] satisfies Array<string> | Array<number>;
                  return x[0] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = { k: "num", v: 5 } satisfies { k: "num"; v: number } | { k: "str"; v: string };
                  let y = [5, 6] satisfies number[] | string[];
                  let z = { a: [1, 2] } satisfies { a: number[] };
                  return [x.v / 2, y[0] / 4, z.a[0] / 2, x.k].join();
                }""")).isEqualTo("2.5,1.25,0.5,num");
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = { t: "a"; n: number } | { t: "b"; s: string };
                function f() {
                  let l = [{ t: "a", n: 1 }, { t: "b", s: "x" }] satisfies A[];
                  return JSON.stringify(l);
                }""")).isEqualTo("[{\"t\":\"a\",\"n\":1},{\"t\":\"b\",\"s\":\"x\"}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSecondaryIntersectionRequirements(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface I {
                  x: int;
                }
                interface A {
                  y: int;
                }
                class B {
                  x: int = 1;
                  y: int = 2;
                }
                function use(a: I & A) {
                  return a.x + a.y;
                }
                function f() {
                  const b = { x: 1 };
                  return use(b);
                }""",
                "Missing or incompatible member y");
        assertNotCompilable(jdkVersion, """
                interface I {
                  x: int;
                }
                class A {
                  y: int = 2;
                }
                class B {
                  x: int = 1;
                }
                function use(a: I & A) {
                  return a.x + a.y;
                }
                function f() {
                  return use(new B());
                }""",
                "The value must extend A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSelfReferentialAliasQueries(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Item = { id: int; parent: Item["id"] | null; name: String };
                function f() {
                  const item: Item = { id: 1, parent: 4, name: "a" };
                  return item.parent! + item.id;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                type User = { id: int; group: Group["name"] };
                type Group = { name: String; owner: User["id"] };
                function f() {
                  const user: User = { id: 1, group: "a" };
                  return user.group.toUpperCase() + user.id;
                }""")).isEqualTo("A1");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Column = { name: String; width: int; compare: (key: keyof Column) => int };
                function f() {
                  const column: Column = { name: "a", width: 5, compare: (key) => key === "name" ? 1 : 2 };
                  return column.compare("name");
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function read<T extends { id: T["id"] }>(item: T): int {
                  return 1;
                }
                function f() {
                  return read({ id: 5 });
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                type State = { count: int; history: Array<State["count"]> };
                class Store {
                  readonly state: State = { count: 1, history: [] };
                  increase(): this {
                    this.state.history.push(this.state.count);
                    this.state.count++;
                    return this;
                  }
                }
                function f() {
                  return new Store().increase().increase().state.history;
                }""")).hasToString("[1, 2]");
        assertNotCompilable(jdkVersion, """
                type Row = { a: Row["b"]; b: Row["a"] };
                function f() {
                  const row: Row = { a: 1, b: 2 };
                  return row.a;
                }""", "Circular indexed access type");
        assertNotCompilable(jdkVersion, """
                type List<T = List> = Array<T>;
                function f() {
                  const list: List = [];
                  return list.length;
                }""", "The default type of T refers to itself");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSharedRecordIntersectionStorage(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                function f() {
                  const a: I & Record<string, int> = { x: 1, y: 2 };
                  const b: Record<string, int> = a;
                  return b.y;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                function f() {
                  const a: I & Record<string, int> = { x: 1, y: 2 };
                  const b: Record<string, int> = a;
                  b.y = 3;
                  return a.y;
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                function use(a: Record<string, int>) {
                  return a.y;
                }
                function f() {
                  const a: I & Record<string, int> = { x: 1, y: 2 };
                  return use(a);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                }
                function use(a: Record<string, int> & I) {
                  return a.y;
                }
                function f() {
                  const a: I & Record<string, int> = { x: 1, y: 2 };
                  return use(a);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  x: int;
                  m(): int;
                }
                function f() {
                  const a: I & Record<string, any> = { x: 1, y: 2, m() { return this.x; } };
                  const b: Record<string, any> = a;
                  b.x = 4;
                  a.y = 5;
                  return [a.m(), b.y, b.x];
                }""")).isEqualTo(List.of(4, 5, 4));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralPredicatesOnUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                  id: int;
                }
                interface Order {
                  name: String;
                  total: int;
                }
                interface WithId {
                  id: int;
                }
                function hasId(value: any): value is WithId {
                  return value.id !== undefined;
                }
                function label(entry: User | Order): String {
                  return hasId(entry) ? entry.name.toUpperCase() + entry.id : entry.name;
                }
                function f() {
                  return [label({ name: "a", id: 2 }), label({ name: "b", total: 1 })];
                }""")).isEqualTo(List.of("A2", "b"));
        Assertions.assertThat(run(jdkVersion, "$", """
                class User {
                  name = "u";
                  id = 5;
                }
                class Guest {
                  name = "g";
                }
                interface WithId {
                  id: int;
                }
                function hasId(value: any): value is WithId {
                  return "id" in value;
                }
                function upper(named: { name: String }): String {
                  return named.name.toUpperCase();
                }
                function label(person: User | Guest): String {
                  if (!hasId(person)) return person.name;
                  return upper(person);
                }
                function f() {
                  return [label(new User()), label(new Guest())];
                }""")).isEqualTo(List.of("U", "g"));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralPredicatesPreserveMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type HasId = { id: int };
                function hasId(value: any): value is HasId {
                  return value.id !== undefined;
                }
                class User {
                  readonly id: int = 4;
                  constructor(readonly name: String) {}
                }
                function f() {
                  const user = new User("a");
                  return hasId(user) ? user.name.toUpperCase() + user.id : "";
                }""")).isEqualTo("A4");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Point = { x: int };
                type Label = { x: int; text: String };
                function isPoint(value: any): value is Point {
                  return value.x !== undefined;
                }
                function show(label: Label): String {
                  if (!isPoint(label)) return "";
                  return label.text.toUpperCase() + label.x;
                }
                function f() {
                  return show({ x: 1, text: "a" });
                }""")).isEqualTo("A1");
        Assertions.assertThat(run(jdkVersion, "$", """
                type HasId = { id: int };
                function check(value: any): asserts value is HasId {
                  if (value.id === undefined) throw new Error("no id");
                }
                class User {
                  id: int = 1;
                  next(): int {
                    return this.id + 1;
                  }
                }
                function f() {
                  const user = new User();
                  check(user);
                  return user.next();
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface HasId {
                  id: int;
                }
                interface Named {
                  name: String;
                }
                class User implements HasId, Named {
                  id = 1;
                  name = "a";
                  greet(): String {
                    return "hi " + this.name;
                  }
                }
                function isEntity(value: any): value is HasId & Named {
                  return true;
                }
                function f() {
                  const user = new User();
                  return isEntity(user) ? user.greet() : "";
                }""")).isEqualTo("hi a");
        Assertions.assertThat(run(jdkVersion, "$", """
                type HasId = { id: int };
                function hasId(value: any): value is HasId {
                  return value.id !== undefined;
                }
                class User {
                  readonly id: int = 4;
                  constructor(readonly name: String) {}
                }
                function f() {
                  return [new User("a"), new User("b")].filter(hasId).map((user) => user.name.toUpperCase());
                }""")).hasToString("[A, B]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralTypeArgumentBounds(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function first<T extends { a: int }>(x: T): int {
                  return x.a;
                }
                function f() {
                  return first({ a: 5.5 });
                }""",
                "Type argument does not satisfy the constraint of T");
        assertNotCompilable(jdkVersion, """
                function first<T extends { a: int }>(x: T): int {
                  return x.a;
                }
                function f() {
                  return first({ a: "abc" });
                }""",
                "Type argument does not satisfy the constraint of T");
        assertNotCompilable(jdkVersion, """
                function first<T extends { a: int }>(x: T): int {
                  return x.a;
                }
                function f() {
                  return first<{ a: string }>({ a: "abc" });
                }""",
                "Type argument does not satisfy the constraint of T");
        assertNotCompilable(jdkVersion, """
                class C<T extends { id: int }> {
                  constructor(public x: T) {}
                  get(): int {
                    return this.x.id;
                  }
                }
                function f() {
                  return new C({ name: "a" }).get();
                }""",
                "Type argument does not satisfy the constraint of T");
        assertNotCompilable(jdkVersion, """
                class C<T extends { id: int }> {
                  constructor(public x: T) {}
                  get(): int {
                    return this.x.id;
                  }
                }
                function f() {
                  return new C({ id: 1.75 }).get();
                }""",
                "Type argument does not satisfy the constraint of T");
        assertNotCompilable(jdkVersion, """
                function first<T extends Array<double>>(a: T): double {
                  return a[0];
                }
                function f() {
                  return first(["abc"]);
                }""",
                "Type argument does not satisfy the constraint of T");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  n: int;
                  m(): int;
                }
                interface B {
                  s: string;
                  m(): string;
                }
                class C {
                  n = 1;
                  m() {
                    return 7;
                  }
                }
                function g(x: A | B) {
                  return x.m();
                }
                function f() {
                  return g(new C());
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  n: int;
                  m(): int;
                }
                interface B {
                  s: string;
                  m(): string;
                }
                class C {
                  n = 1;
                  m() {
                    return 7;
                  }
                }
                class D {
                  s = "s";
                  m() {
                    return "d";
                  }
                }
                function g(x: B | A) {
                  return x.m() + "";
                }
                function h(x: A | B) {
                  return x.m() + "";
                }
                function f() {
                  return g(new C()) + g(new D()) + h(new C()) + h(new D()) + g({ n: 1, m: () => 3 }) +
                    h({ s: "q", m: () => "e" });
                }""")).isEqualTo("7d7d3e");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSubstitutedIntersectionMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function merge<A, B>(a: A, b: B): A & B {
                  return { ...a, ...b } as A & B;
                }
                function f() {
                  return merge({ a: 5 }, { b: "q" }).b.toUpperCase();
                }""")).isEqualTo("Q");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                }
                function stamp<T>(o: T, created: int): T & { created: int } {
                  return { ...o, created } as T & { created: int };
                }
                function f() {
                  const u: User = { name: "a" };
                  const r = stamp(u, 5);
                  return r.name.toUpperCase() + r.created;
                }""")).isEqualTo("A5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchWithUnions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  kind: "a";
                  go(): string
                }
                interface B {
                  kind: "b";
                  stop(): string
                }
                function run(x: A|B): string {
                  switch (x.kind) {
                    case "a": return x.go();
                    case "b": return x.stop()
                  }
                }
                export function f(): string {
                  return run({kind: "a", go: () => "1"})+","+run({kind: "b", stop: () => "2"})
                }""")).isEqualTo("1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                type U = {k: "a", v: number}| {
                  k: "b", v: string
                };
                function g(u: U): number {
                  switch (u.k) {
                    case "a": return u.v/2;
                    case "b": return u.v.length
                  }
                }
                export function f(): number {
                  return g({k: "a", v: 1})
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number): string {
                  switch (typeof x) {
                    case "string": return x.toUpperCase();
                    default: return "n"
                  }
                }
                export function f(): string {
                  return g("a")
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string|number): number {
                  switch (typeof x) {
                    case "number": return x/2;
                    default: return 0
                  }
                }
                export function f(): number {
                  return g(1)
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type U = {k: "a", v: number}| {
                  k: "b", v: Array<string>
                };
                function g(u: U): string {
                  switch (u.k) {
                    case "b": return u.v.join("-");
                    default: return "n"
                  }
                }
                export function f(): string {
                  return g({k: "b", v: ["x", "y"]})
                }""")).isEqualTo("x-y");
        Assertions.assertThat(run(jdkVersion, "$", """
                type S = {t: "c", r: number}| {
                  t: "s", a: number
                }
                | {
                  t: "r", w: number, h: number
                };
                function area(s: S): number {
                  switch (s.t) {
                    case "c": return s.r*s.r*3;
                    case "s": return s.a*s.a;
                    case "r": return s.w*s.h
                  }
                }
                export function f(): Object {
                  return [area({t: "c", r: 1}), area({t: "s", a: 1.5}), area({t: "r", w: 2, h: 3})]
                }""")).hasToString("[3.0, 2.25, 6.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type S = {t: "c", r: number}| {
                  t: "s", r: string
                };
                function g(s: S): string {
                  switch (s.t) {
                    case "c": {
                      const x = s.r/2;
                      return "c"+x
                    }
                    default: return s.r.toUpperCase()
                  }
                }
                export function f(): Object {
                  return g({t: "c", r: 1})+g({t: "s", r: "q"})
                }""")).isEqualTo("c0.5Q");
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = {k: "a", v: number}| {
                  k: "b", v: string
                }
                | {
                  k: "c", v: Array<string>
                };
                function g(x: A): string {
                  switch (x.k) {
                    case "a": case "b": return "ab"+x.v;
                    case "c": return x.v.join("-")
                  }
                }
                export function f(): Object {
                  return g({k: "a", v: 1})+g({k: "b", v: "z"})+g({k: "c", v: ["p", "q"]})
                }""")).isEqualTo("ab1abzp-q");
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = {k: "a", v: number}| {
                  k: "b", v: string
                };
                function g(x: A): string {
                  let r = "";
                  switch (x.k) {
                    case "a": r += x.v/2;
                    case "b": r += x.v;
                    break;
                    default: r = "d"
                  }
                  return r
                }
                export function f(): Object {
                  return g({k: "a", v: 1})+g({k: "b", v: "z"})
                }""")).isEqualTo("0.51z");
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = {k: "a", v: number}| {
                  k: "b", v: string
                };
                function g(x: A): string {
                  switch (x.k) {
                    case "a": return "n"+x.v/2
                  }
                  return x.v.toUpperCase()
                }
                export function f(): Object {
                  return g({k: "a", v: 1})+g({k: "b", v: "z"})
                }""")).isEqualTo("n0.5Z");
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = string|number|boolean;
                function g(x: T): string {
                  switch (typeof x) {
                    case "string": return x.toUpperCase();
                    case "number": return ""+x/2;
                    case "boolean": return x?"T": "F"
                  }
                }
                export function f(): Object {
                  return g("a")+g(1)+g(true)
                }""")).isEqualTo("A0.5T");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Kind {
                  A, B, C
                }
                type U = {k: Kind.A, n: number}| {
                  k: Kind.B, s: string
                }
                | {
                  k: Kind.C
                };
                function g(u: U): string {
                  switch (u.k) {
                    case Kind.A: return ""+u.n/2;
                    case Kind.B: return u.s.toUpperCase();
                    case Kind.C: return "c"
                  }
                }
                export function f(): Object {
                  return g({k: Kind.A, n: 1})+g({k: Kind.B, s: "b"})+g({k: Kind.C})
                }""")).isEqualTo("0.5Bc");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Ev = {t: "key", code: number}| {
                  t: "click", x: number, y: number
                };
                function h(e: Ev): string {
                  switch (e.t) {
                    case "key": return "k"+(e.code+0.5);
                    case "click": return "c"+(e.x+e.y/2)
                  }
                }
                export function f(): Object {
                  const l: Array<Ev> = [{t: "key", code: 65}, {t: "click", x: 1, y: 3}];
                  return l.map(h)
                }""")).hasToString("[k65.5, c2.5]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTupleElementTypeByInteger(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const KINDS = ["a", "b"] as const;
                class Item {
                  kind: (typeof KINDS)[int] = "a";
                }
                function f() {
                  return new Item().kind.toUpperCase();
                }""")).isEqualTo("A");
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
    public void testTupleLengthChecks(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: [int] = [1, 2];
                  return x.length;
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: [int, int] = [1];
                  return x.length;
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: [int, int] = [1, 2];
                  x[3] = 5;
                  return x.length;
                }""");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let x: [int, int] = [1, 2];
                  x.pop();
                  return x[1] + 1;
                }""")).isInstanceOf(JsRangeError.class);
        assertNotCompilable(jdkVersion, """
                function f() {
                  let pair: [int, int] = [1, 2];
                  const end = 2;
                  pair[end] = 5;
                  return pair.length;
                }""", "Tuple index out of bounds");
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "$", """
                function f() {
                  let pair: [int, int] = [1, 2];
                  let k = 1;
                  pair.pop();
                  return pair[k] + 1;
                }""")).isInstanceOf(JsRangeError.class).hasMessageContaining("index 1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTupleObjectAndCallbackInference(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function swap<A, B>(p: [A, B]): [B, A] {
                  return [p[1], p[0]];
                }
                function f() {
                  const p: [string, number] = ["a", 3];
                  const [n, s] = swap(p);
                  return [s.toUpperCase(), n / 2];
                }""")).hasToString("[A, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function unwrap<T>(b: { value: T }): T {
                  return b.value;
                }
                function f() {
                  return unwrap({ value: "a" }).toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function collect<T>(g: (x: T) => number): Array<T> {
                  return [];
                }
                function f() {
                  const l = collect((s: string) => s.length);
                  l.push("a");
                  return l[0].toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTupleRestPositions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: [int, ...number[]] = [1, 5];
                  return x[1] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = [5] satisfies [...number[]];
                  return x[0] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x = [1, 5] satisfies [int, ...string[], number];
                  return x[1] / 2;
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [1, "x"] satisfies [int, ...int[]];
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x = [1, 5] satisfies [int, ...string[], boolean];
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let a: [int, int] = [1, 2];
                  let x = a satisfies [int];
                  return JSON.stringify(x);
                }""");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let a: [int, string] = [1, "x"];
                  let x = a satisfies [string, int];
                  return JSON.stringify(x);
                }""");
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
    public void testTypeArgumentsOfJavaClasses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import {HashMap} from "java.util";
                export function f(): number {
                  const m = new HashMap<string, number>();
                  m.put("a", 1);
                  return m.get("a")/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {List} from "java.util";
                export function f(): string {
                  const l: List<string> = ["xy"];
                  return l.get(0).toUpperCase()
                }""")).isEqualTo("XY");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                export function f(): number {
                  const l = new ArrayList<number>();
                  l.add(1);
                  let s = 0;
                  for (const x of l)s += x/2;
                  return s
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                export function f(): int {
                  const l = new ArrayList<String>();
                  l.add("a");
                  l.add("b");
                  let n: int = 0;
                  for (const s of l)n += s.length();
                  return n
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Map} from "java.util";
                export function f(): string {
                  const m: Map<string, string> = {
                    a: "b"
                  };
                  let r = "";
                  for (const e of m.entrySet())r += e.getKey().toUpperCase();
                  return r
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Supplier} from "java.util.function";
                export function f(): number {
                  const s: Supplier<number> = () => 1;
                  return s.get()/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Predicate} from "java.util.function";
                export function f(): boolean {
                  const p: Predicate<string> = x => x.startsWith("a");
                  return p.test("ab")
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Optional} from "java.util";
                export function f(): string {
                  const o: Optional<string> = Optional.of("ab");
                  return o.get().toUpperCase()
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {List} from "java.util";
                export function f(): Object {
                  const l: List<string> = ["b", "a"];
                  l.sort((x, y) => x.compareTo(y));
                  return l
                }""")).hasToString("[a, b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {HashMap} from "java.util";
                export function f(): Object {
                  const m = new HashMap<number, string>();
                  m.put(1, "a");
                  return [m.get(1), m.containsKey(1), m.getOrDefault(2, "z"), m.remove(1), m.size()]
                }""")).hasToString("[a, true, z, a, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {HashMap} from "java.util";
                export function f(): Object {
                  const m = new HashMap<string, number>();
                  m.put("a", 1);
                  m.put("b", 2);
                  let s = 0;
                  for (const e of m.entrySet())s += e.getValue()/4;
                  for (const [k, v] of m)s += v/4;
                  return s
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {HashMap} from "java.util";
                export function f(): Object {
                  const m = new HashMap<string, number>();
                  m.put("a", 1);
                  const r: Array<string> = [];
                  m.forEach((k, v) => {
                    r.push(k.toUpperCase()+v/2)
                  });
                  return r
                }""")).hasToString("[A0.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                export function f(): Object {
                  const l = new ArrayList<string>();
                  l.add("b");
                  l.add("a");
                  return l.stream().map(x => x.toUpperCase()).sorted().toList()
                }""")).hasToString("[A, B]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                import {Collectors} from "java.util.stream";
                export function f(): Object {
                  const l = new ArrayList<string>();
                  l.add("bb");
                  l.add("a");
                  return l.stream().filter(x => x.length()>1).collect(Collectors.joining("-"))
                }""")).isEqualTo("bb");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                export function f(): Object {
                  const l = new ArrayList<number>([1, 2]);
                  return [l.get(0)/2, l[1]/4, l.size()]
                }""")).hasToString("[0.5, 0.5, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {LinkedHashMap} from "java.util";
                export function f(): Object {
                  const m = new LinkedHashMap<string, Array<number>>();
                  m.computeIfAbsent("a", k => []).push(1);
                  m.computeIfAbsent("a", k => []).push(2);
                  return m.get("a")[0]/4
                }""")).isEqualTo(0.25D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {HashSet} from "java.util";
                export function f(): Object {
                  const s = new HashSet<number>();
                  s.add(1);
                  s.add(1.5);
                  return [s.contains(1), s.contains(1.5), s.remove(1), s.size()]
                }""")).hasToString("[true, true, true, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Optional} from "java.util";
                function g(o: Optional<string>): string {
                  return o.map(x => x+"!").orElse("none")
                }
                export function f(): Object {
                  return g(Optional.of("a"))+g(Optional.empty())
                }""")).isEqualTo("a!none");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Function} from "java.util.function";
                export function f(): Object {
                  const g: Function<string, number> = x => x.length();
                  return g.apply("abc")/2
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {BiFunction} from "java.util.function";
                export function f(): Object {
                  const g: BiFunction<number, number, number> = (a, b) => a/b;
                  return g.apply(1, 2)
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Iterator, ArrayList} from "java.util";
                export function f(): Object {
                  const l = new ArrayList<string>();
                  l.add("q");
                  const i: Iterator<string> = l.iterator();
                  return i.next().toUpperCase()
                }""")).isEqualTo("Q");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {List} from "java.util";
                export function f(): Object {
                  const l = List.of("a", "b");
                  return l.get(1).toUpperCase()+l.size()
                }""")).isEqualTo("B2");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                class P {
                  constructor(public n: number) {}
                }
                export function f(): Object {
                  const l = new ArrayList<P>();
                  l.add(new P(3));
                  let s = 0;
                  for (const p of l)s += p.n;
                  return s/2+l.get(0).n
                }""")).isEqualTo(4.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                class S extends ArrayList<string> {
                  first(): string {
                    return this.get(0).toUpperCase()
                  }
                }
                export function f(): Object {
                  const s = new S();
                  s.add("x");
                  return s.first()+s.get(0).length()
                }""")).isEqualTo("X1");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayDeque} from "java.util";
                export function f(): Object {
                  const q = new ArrayDeque<int>();
                  q.add(5);
                  q.push(3);
                  return q.pop()/2+q.peek()
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Collections, ArrayList} from "java.util";
                export function f(): Object {
                  const l = new ArrayList<number>();
                  l.add(3);
                  l.add(1);
                  Collections.sort(l);
                  return Collections.max(l)/2
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                interface N {
                  name: string
                }
                export function f(): Object {
                  const l = new ArrayList<N>();
                  l.add({name: "a"});
                  return l.get(0).name.toUpperCase()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Callable} from "java.util.concurrent";
                export function f(): Object {
                  const c: Callable<number> = () => 3;
                  return c.call()/2
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {HashMap} from "java.util";
                export function f(): Object {
                  const m = new HashMap<string, HashMap<string, number>>();
                  m.put("a", new HashMap<string, number>());
                  m.get("a").put("b", 1);
                  return m.get("a").get("b")/2
                }""")).isEqualTo(0.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Stream} from "java.util.stream";
                export function f(): Object {
                  return Stream.of("a", "bb").map(x => x.length()).reduce(0, (a, b) => a+b)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {Stream} from "java.util.stream";
                export function f(): Object {
                  return Stream.of("a", "bb").mapToInt(x => x.length()).sum()
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import {ArrayList} from "java.util";
                export function f(): Object {
                  const l: ArrayList<string> = new ArrayList();
                  l.add("w");
                  return l.get(0).toUpperCase()
                }""")).isEqualTo("W");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeArgumentsOfOptionalCalls(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  m<T>(x: T): T {
                    return x;
                  }
                }
                function f() {
                  let c: C | null = new C();
                  return c?.m<number>(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g<T>(x: T): T {
                  return x;
                }
                function f() {
                  return g?.<number>(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let g = <T,>(x: T) => x;
                  return g?.<number>(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  m<T>(x: T): T {
                    return x;
                  }
                }
                function f() {
                  let c = new C();
                  return c.m?.<number>(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g<T>(x: T): T {
                  return x;
                }
                function f() {
                  const h = g<number>;
                  return h(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const g = <T,>(x: T) => x;
                  const h = g<number>;
                  return h(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function id<T>(x: T): T {
                  return x;
                }
                class C {
                  v = 1;
                  m<T>(x: T): T {
                    return x;
                  }
                  n(): C | null {
                    return null;
                  }
                }
                function f() {
                  let c: C | null = new C();
                  let d: C | null = null;
                  const h = id<number>;
                  const s = id<string>;
                  return [
                    c?.m<number>(5)! / 2,
                    h(5) / 2,
                    s("a").length,
                    id<number>?.(7) / 2,
                    d?.m<number>(5),
                    c.n()?.m<number>(1) ?? "z",
                    [5, 7].map(id<number>)[1] / 2,
                  ].join();
                }""")).isEqualTo("2.5,2.5,1,3.5,,z,3.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A<T> {
                  constructor(public v: T) {}
                  map<U>(g: (x: T) => U): A<U> {
                    return new A<U>(g(this.v));
                  }
                }
                function f() {
                  let a: A<number> | null = new A<number>(5);
                  return a?.map<string>((x) => (x / 2) + "!").v + (a?.map((x) => x / 2)?.v! / 2);
                }""")).isEqualTo("2.5!1.25");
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
    public void testTypeGuardsForFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): string;
                }
                function g(x: P | string) {
                  if (typeof x === "object") return x.m();
                  return x.toUpperCase();
                }
                function f() {
                  let x: P = {
                    m() {
                      return "ok";
                    }
                  };
                  return g(x);
                }""")).isEqualTo("ok");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): string;
                }
                function g(x: P | string) {
                  switch (typeof x) {
                    case "object":
                      return x.m();
                    case "string":
                      return x.toUpperCase();
                  }
                }
                function f() {
                  let x: P = {
                    m() {
                      return "ok";
                    }
                  };
                  return g(x);
                }""")).isEqualTo("ok");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): string;
                }
                interface F {
                  (x: number): string;
                }
                type U = P | F | string;
                function g(x: U): string {
                  if (typeof x === "function") return x(2);
                  if (typeof x === "object") return x.m();
                  return x.toUpperCase();
                }
                function f() {
                  let p: P = {
                    m() {
                      return "ok";
                    },
                  };
                  let h: F = (x) => "f" + x;
                  return g(p) + g(h) + g("s");
                }""")).isEqualTo("okf2S");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): string;
                }
                function g(x: P | (() => string) | number) {
                  switch (typeof x) {
                    case "function":
                      return x();
                    case "object":
                      return x.m();
                    default:
                      return "n" + x / 2;
                  }
                }
                function f() {
                  return g({ m: () => "a" } as P) + g(() => "b") + g(5);
                }""")).isEqualTo("abn2.5");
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
                }""")).hasToString("[4.0, [2.0, 5.0], a]");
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
                }""")).hasToString("[4.0, 6.0]");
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
                }""")).hasToString("[a!, 1.0]");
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
    public void testTypeGuardsWithChangedMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v: string | number }) {
                  if (typeof x.v === "string") {
                    x["v"] = 2;
                    return x.v + 1;
                  }
                  return 1;
                }
                function f() {
                  return g({ v: "yes" });
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v: string | number }) {
                  if (typeof x.v === "string") {
                    const k = "v";
                    x[k] = 2;
                    return x.v + 1;
                  }
                  return 1;
                }
                function f() {
                  return g({ v: "yes" });
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number) {
                  let mutate = () => {
                    x = 2;
                  };
                  if (typeof x === "string") {
                    mutate();
                    return x + 1;
                  }
                  return 1;
                }
                function f() {
                  return g("yes");
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v: string | number }) {
                  let y = x;
                  if (typeof x.v === "string") {
                    y.v = 2;
                    return x.v + 1;
                  }
                  return 1;
                }
                function f() {
                  return g({ v: "yes" });
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v: string | number }) {
                  const k = "v";
                  if (typeof x[k] === "string") return x["v"].length;
                  else return x.v * 2;
                }
                function f() {
                  return g({ v: "abc" }) + g({ v: 4 });
                }""")).isEqualTo(11.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v: string | number; w: string | number }, k: "v" | "w") {
                  if (typeof x.v === "string") {
                    x[k] = 5;
                    return x.v + 1;
                  }
                  return 0;
                }
                function f() {
                  return g({ v: "a", w: "b" }, "v") + ":" + g({ v: "a", w: "b" }, "w");
                }""")).isEqualTo("6:a1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                  }
                  run() {
                    if (typeof this.v === "string") {
                      this.next();
                      return this.v + 1;
                    }
                    return -1;
                  }
                  same() {
                    if (typeof this.v === "number") {
                      this.other();
                      return this.v + 1;
                    }
                    return -2;
                  }
                  other() {}
                }
                function f() {
                  let p = new P();
                  return p.run() + ":" + p.same();
                }""")).isEqualTo("8:8");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "abc";
                  log() {
                    return 1;
                  }
                  run() {
                    if (typeof this.v === "string") {
                      this.log();
                      const s = this.v;
                      return s.toUpperCase() + this.v.length;
                    }
                    return "";
                  }
                }
                function f() {
                  return new P().run();
                }""")).isEqualTo("ABC3");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(l: Array<string | number>) {
                  let r = "";
                  let last: string | number = 0;
                  l.forEach((x) => {
                    last = x;
                  });
                  if (typeof last === "string") r += last + "!";
                  else r += last + 1;
                  return r;
                }
                function f() {
                  return g([1, "a"]) + g(["a", 5]);
                }""")).isEqualTo("a!6");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number) {
                  let t = 0;
                  const inc = () => {
                    t++;
                    x = t;
                  };
                  if (typeof x === "string") {
                    let r = x.length;
                    inc();
                    inc();
                    r += (x as any) + 0;
                    return r;
                  }
                  return -1;
                }
                function f() {
                  return g("abc");
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                  }
                  a(): string | number {
                    if (typeof this.v === "string") {
                      this.next();
                      return this.v;
                    }
                    return -1;
                  }
                  b(): any {
                    if (typeof this.v === "string") {
                      this.next();
                      let y: any = this.v;
                      return y;
                    }
                    return -1;
                  }
                  c() {
                    if (typeof this.v === "string") {
                      this.next();
                      return `${this.v}`;
                    }
                    return "x";
                  }
                  d() {
                    if (typeof this.v === "string") {
                      this.next();
                      return this.h(this.v);
                    }
                    return "x";
                  }
                  h(x: string | number) {
                    return x + "!";
                  }
                }
                function f() {
                  return [new P().a(), new P().b(), new P().c(), new P().d()].join();
                }""")).isEqualTo("7,7,7,7!");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                  }
                  a() {
                    if (typeof this.v === "string") {
                      this.next();
                      let l: any[] = [this.v];
                      let o: any = { k: this.v };
                      let y: string | number = this.v;
                      return l[0] + "" + o.k + y;
                    }
                    return "x";
                  }
                  b() {
                    if (typeof this.v === "string") {
                      this.next();
                      return typeof this.v;
                    }
                    return "";
                  }
                  c() {
                    if (typeof this.v === "string") {
                      this.next();
                      return this.v ? 1 : 2;
                    }
                    return 0;
                  }
                }
                function f() {
                  return [new P().a(), new P().b(), new P().c()].join();
                }""")).isEqualTo("777,number,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                  }
                  a() {
                    if (typeof this.v === "string") {
                      this.next();
                      if (typeof this.v === "string") return "s";
                      return "n";
                    }
                    return "x";
                  }
                  b() {
                    if (typeof this.v === "string") {
                      this.next();
                      const y = this.v as any;
                      return y * 2;
                    }
                    return 0;
                  }
                  c() {
                    if (typeof this.v === "string") {
                      this.next();
                      return (this.v as any) * 2;
                    }
                    return 0;
                  }
                  d() {
                    if (typeof this.v === "string") {
                      this.next();
                      return [this.v, 1].join();
                    }
                    return "";
                  }
                }
                function f() {
                  return [new P().a(), new P().b(), new P().c(), new P().d()].join(";");
                }""")).isEqualTo("n;14;14;7,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number) {
                  const inc = () => {
                    x = 4;
                  };
                  if (typeof x === "string") {
                    inc();
                    return x;
                  }
                  return 0;
                }
                function h(x: string | number): any {
                  const inc = () => {
                    x = 4;
                  };
                  if (typeof x === "string") {
                    inc();
                    return [x, `${x}`, "4", x === (4 as any)];
                  }
                  return 0;
                }
                function f() {
                  return g("a") + ":" + JSON.stringify(h("a"));
                }""")).isEqualTo("4:[4,\"4\",\"4\",true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class N {
                  next: N | null = null;
                  v = 1;
                  cut() {
                    this.next = null;
                  }
                }
                function g(n: N) {
                  if (n.next !== null) {
                    n.cut();
                    let r = "";
                    r += n.next;
                    r += n.next === null ? "null" : "set";
                    let y: N | null = n.next;
                    return r + (y ?? "nn");
                  }
                  return "";
                }
                function f() {
                  let n = new N();
                  n.next = new N();
                  return g(n);
                }""")).isEqualTo("nullnullnn");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: number | null = 5;
                  clear() {
                    this.v = null;
                  }
                  a() {
                    if (this.v !== null) {
                      this.clear();
                      let y: number | null = this.v;
                      return [y, this.v, this.v ?? "d"].join("|");
                    }
                    return "";
                  }
                  b(): number | null {
                    if (this.v !== null) {
                      this.clear();
                      return this.v;
                    }
                    return 0;
                  }
                  c() {
                    if (this.v !== null) {
                      this.clear();
                      return "" + this.v;
                    }
                    return "";
                  }
                }
                function f() {
                  return new P().a() + ":" + new P().b() + ":" + new P().c();
                }""")).isEqualTo("||d:null:null");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  k = 1;
                }
                class B extends A {
                  b = 2;
                }
                class H {
                  v: A = new B();
                  set() {
                    this.v = new A();
                  }
                  g(): A {
                    if (this.v instanceof B) {
                      this.set();
                      return this.v;
                    }
                    return new B();
                  }
                  h() {
                    if (this.v instanceof B) {
                      this.set();
                      let a: A = this.v;
                      return a.k + this.take(this.v);
                    }
                    return 0;
                  }
                  take(a: A) {
                    return a.k * 10;
                  }
                }
                function f() {
                  return new H().g().k + ":" + new H().h();
                }""")).isEqualTo("1:11");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | null = "a";
                  w: string | number | null = "b";
                  clear() {
                    this.v = null;
                    this.w = null;
                  }
                  a() {
                    if (this.v && this.w) {
                      this.clear();
                      return [`${this.w}`, !this.v, !!this.w, this.v == null, this.w === null, typeof this.w]
                        .join();
                    }
                    return "";
                  }
                  b() {
                    if (typeof this.w === "string") {
                      this.clear();
                      while (this.w) return "bad";
                      return this.w ? "bad" : "ok";
                    }
                    return "";
                  }
                }
                function f() {
                  return new P().a() + new P().b();
                }""")).isEqualTo("null,true,false,true,true,objectok");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                    return true;
                  }
                  a() {
                    if (typeof this.v === "string" && this.next()) {
                      return JSON.stringify([this.v, { v: this.v }]) + (this.v as any);
                    }
                    return "x";
                  }
                  b(): string | number {
                    return typeof this.v === "string" && this.next() ? this.v : 0;
                  }
                }
                function f() {
                  return new P().a() + new P().b();
                }""")).isEqualTo("[7,{\"v\":7}]77");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                  }
                  log() {
                    return 1;
                  }
                  a() {
                    if (typeof this.v === "string") {
                      this.log();
                      const s = this.v + 1;
                      return s.toUpperCase() + s.length;
                    }
                    return "";
                  }
                }
                function f() {
                  return new P().a();
                }""")).isEqualTo("A12");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | null = "q";
                  next() {
                    this.v = "w";
                  }
                  log() {
                    return 1;
                  }
                  a() {
                    if (this.v) {
                      this.log();
                      const s = this.v + this.v;
                      return s.toUpperCase() + this.v.length + this.v.toUpperCase();
                    }
                    return "";
                  }
                }
                function f() {
                  return new P().a();
                }""")).isEqualTo("QQ1Q");
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                    return true;
                  }
                  log() {
                    return true;
                  }
                  a() {
                    if (typeof this.v === "string" && this.log()) return this.v.toUpperCase() + this.v.length;
                    return "";
                  }
                  b() {
                    return typeof this.v === "string" && this.log() && this.v.length === 1
                      ? this.v.toUpperCase()
                      : "";
                  }
                  c() {
                    if (typeof this.v !== "string" || !this.log()) return "x";
                    return this.v.toUpperCase();
                  }
                }
                function f() {
                  let p = new P();
                  return p.a() + p.b() + p.c();
                }""")).isEqualTo("A1AA");
        Assertions.assertThat(run(jdkVersion, "$", """
                class T {
                  l: T | null = null;
                  r: T | null = null;
                  constructor(public v: number) {}
                  add(v: number) {
                    if (v < this.v) {
                      if (this.l) this.l.add(v);
                      else this.l = new T(v);
                    } else {if (this.r) this.r.add(v);
                      else this.r = new T(v);}
                  }
                  sum(): number {
                    let s = this.v;
                    if (this.l !== null) s += this.l.sum();
                    if (this.r !== null) {
                      s += this.r.sum();
                      s += this.r.v;
                    }
                    return s;
                  }
                }
                function f() {
                  let t = new T(5);
                  for (const v of [3, 8, 1, 4, 9]) t.add(v);
                  return t.sum();
                }""")).isEqualTo(51.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class P {
                  v: string | number = "a";
                  next() {
                    this.v = 7;
                  }
                  log() {
                    return 1;
                  }
                  a() {
                    if (typeof this.v === "string") {
                      this.log();
                      const s = this.v;
                      const g = () => s.length + s.toUpperCase();
                      let t = this.v + "x";
                      t = t + "y";
                      return g() + s.length + t.length;
                    }
                    return "";
                  }
                  b() {
                    if (typeof this.v === "string") {
                      this.log();
                      let s = this.v;
                      s = s + "z";
                      s += 1;
                      return s.length + s;
                    }
                    return "";
                  }
                }
                function f() {
                  return new P().a() + new P().b();
                }""")).isEqualTo("1A133az1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface C {
                  k: "c";
                  r: number;
                }
                interface S {
                  k: "s";
                  w: number;
                }
                class P {
                  s: C | S = { k: "c", r: 2 };
                  set() {
                    this.s = { k: "s", w: 9 };
                  }
                  log() {}
                  a() {
                    if (this.s.k === "c") {
                      this.log();
                      const c = this.s;
                      return c.r * 2 + this.s.r;
                    }
                    return 0;
                  }
                }
                function f() {
                  return new P().a();
                }""")).isEqualTo(6.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypePredicatesInFilter(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  run(): string {
                    return "a"
                  }
                }
                class B {}
                export function f(): string {
                  const l: Array<A|B> = [new A(), new B()];
                  return l.filter((x): x is A => x instanceof A).map(x => x.run()).join()
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                function isText(x: unknown): x is string {
                  return typeof x === "string"
                }
                export function f(): string {
                  const l: Array<string|number> = ["a", 1];
                  return l.filter(isText).map(s => s.toUpperCase()).join()
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  run(): string {
                    return "a"
                  }
                }
                class B {}
                export function f(): Object {
                  const l: Array<A|B|null> = [new A(), null, new B()];
                  return l.filter((x): x is A => x instanceof A).map(x => x.run()).join()+l.filter((x): x is A|B => x !== null).length
                }""")).isEqualTo("a2");
        Assertions.assertThat(run(jdkVersion, "$", """
                function isNum(x: string|number): x is number {
                  return typeof x === "number"
                }
                export function f(): Object {
                  const l: Array<string|number> = ["a", 1, 2];
                  const n = l.filter(isNum);
                  let s = 0;
                  for (const x of n)s += x/4;
                  return [s, l.find(isNum)!/2]
                }""")).hasToString("[0.75, 0.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function isStr(x: unknown): x is string {
                  return typeof x === "string"
                }
                export function f(): Object {
                  const l: Array<string|number> = ["a", 1, "bc", 2.5];
                  const s = l.filter(isStr);
                  const n = l.filter((x): x is number => typeof x === "number");
                  return [s.map(x => x.length).join(), n.reduce((a, b) => a+b, 0)]
                }""")).hasToString("[1,2, 3.5]");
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
    public void testUnionsWithTruthyMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type R = {ok: true, value: number}| {
                  ok: false, error: string
                };
                function p(s: string): R {
                  return s === ""?{ok: false, error: "empty"}: {
                    ok: true, value: s.length
                  }
                }
                export function f(): Object {
                  let r = "";
                  for (const s of ["", "abc"]) {
                    const x = p(s);
                    if (x.ok) {
                      r += x.value/2
                    } else {
                      r += x.error.toUpperCase()
                    }
                  }
                  return r
                }""")).isEqualTo("EMPTY1.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                type R = {ok: true, v: number}| {
                  ok: false, v: string
                };
                function g(r: R): string {
                  if (!r.ok)return r.v.toUpperCase();
                  return ""+r.v/2
                }
                export function f(): Object {
                  return g({ok: true, v: 1})+g({ok: false, v: "e"})
                }""")).isEqualTo("0.5E");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Res<T> = {
                  ok: true, value: T
                }
                | {
                  ok: false, error: string
                };
                function div(a: number, b: number): Res<number> {
                  return b === 0?{ok: false, error: "zero"}: {
                    ok: true, value: a/b
                  }
                }
                function show(r: Res<number>): string {
                  if (!r.ok)return r.error;
                  return "="+(r.value+1)
                }
                export function f(): Object {
                  return [show(div(3, 2)), show(div(1, 0))]
                }""")).hasToString("[=2.5, zero]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Res<T> = {
                  ok: true, value: T
                }
                | {
                  ok: false, error: string
                };
                function all<T>(l: Array<Res<T>>): Res<Array<T>> {
                  const o: Array<T> = [];
                  for (const r of l) {
                    if (r.ok)o.push(r.value);
                    else return r
                  }
                  return {ok: true, value: o}
                }
                export function f(): Object {
                  const a = all<number>([{ok: true, value: 1}, {ok: true, value: 2.5}]);
                  const b = all<number>([{ok: true, value: 1}, {ok: false, error: "e"}]);
                  return [a.ok && a.value.join(), !b.ok && b.error]
                }""")).hasToString("[1,2.5, e]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testValuesOfLiteralTypes(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function g(x: 0 | 1 | 2) {
                  switch (x) {
                    case 0:
                      return 3;
                    case 1:
                      return 5;
                    case 2:
                      return 9;
                  }
                }
                function f() {
                  return g(7);
                }""", "The value 7 is not one of the values 0, 1, 2 of the declared type");
        assertNotCompilable(jdkVersion, """
                function g(x: "a" | "b") {
                  switch (x) {
                    case "a":
                      return 1;
                    case "b":
                      return 2;
                  }
                }
                function f() {
                  return g("c");
                }""", "The value \"c\" is not one of the values \"a\", \"b\" of the declared type");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: "a" | "b" = "c";
                  return x;
                }""", "The value \"c\" is not one of the values \"a\", \"b\" of the declared type");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: "a" | "b" = "a";
                  x = "c";
                  return x;
                }""", "The value \"c\" is not one of the values \"a\", \"b\" of the declared type");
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
