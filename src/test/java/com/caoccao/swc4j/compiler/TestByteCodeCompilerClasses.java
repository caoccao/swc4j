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

import java.lang.reflect.Constructor;
import java.util.Arrays;

/**
 * Tests for classes, members and the resolution of names in compiled programs.
 */
public class TestByteCodeCompilerClasses extends BaseTestCompilePrograms {

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAbstractObjectMethods(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                abstract class Shape {
                  abstract toString(): String;
                }
                class Square extends Shape {}
                function f() {
                  return `${new Square()}`.length > 0;
                }""",
                "Class Square is not abstract and does not implement toString(): String of Shape");
        assertNotCompilable(jdkVersion, """
                abstract class Key {
                  abstract equals(other: any): boolean;
                }
                class Id extends Key {
                  constructor(readonly value: int) {
                    super();
                  }
                }
                function f() {
                  return new Id(1).equals(new Id(1));
                }""",
                "Class Id is not abstract and does not implement equals(Object): boolean of Key");
        assertNotCompilable(jdkVersion, """
                abstract class Key {
                  abstract hashCode(): int;
                }
                class Id extends Key {}
                function f() {
                  const key: Key = new Id();
                  return key.hashCode() === key.hashCode();
                }""",
                "Class Id is not abstract and does not implement hashCode(): int of Key");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCapturedConstructorDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function label(prefix: String): String {
                  return new (class {
                    constructor(readonly text = prefix + "!") {}
                  })().text;
                }
                function f() {
                  return label("a");
                }""")).isEqualTo("a!");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const step = 5;
                  return new (class {
                    constructor(public value = step) {}
                    next(): int {
                      return this.value + step;
                    }
                  })(1).next();
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return ["a", "b"].map((name) =>
                    new (class {
                      constructor(readonly value = name) {}
                    })().value.toUpperCase()
                  );
                }""")).hasToString("[A, B]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstructorDefaultsAfterEarlierParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Range {
                  private from: int;
                  private to: int;
                  constructor(from: int, to = from + 10) {
                    this.from = from;
                    this.to = to;
                  }
                  size(): int {
                    return this.to - this.from;
                  }
                }
                function f() {
                  return [new Range(1).size(), new Range(1, 5).size()];
                }""")).hasToString("[10, 4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class NotFound extends Error {
                  constructor(name: String, message = name + " not found") {
                    super(message);
                  }
                }
                function f() {
                  try {
                    throw new NotFound("a");
                  } catch (e) {
                    return (e as Error).message;
                  }
                }""")).isEqualTo("a not found");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Area {
                  readonly value: int;
                  constructor({ width, height }: { width: int; height: int }, value = width * height) {
                    this.value = value;
                  }
                }
                function f() {
                  return new Area({ width: 2, height: 3 }).value;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Shape {
                  readonly sides: int;
                  constructor(names: Array<String>, sides = names.length) {
                    this.sides = sides;
                  }
                }
                class Square extends Shape {}
                function f() {
                  return new Square(["a", "b"]).sides;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Label {
                  readonly text: String;
                  constructor(name: String, text = name.toUpperCase()) {
                    this.text = text;
                  }
                }
                function f() {
                  return new Label("a").text;
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstructorDefaultsFromDeclarations(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                let last: int = 0;
                function nextId(): int {
                  return ++last;
                }
                class User {
                  constructor(public name: String, public id = nextId()) {}
                }
                function f() {
                  return [new User("a").id, new User("b").id, new User("c", 9).id];
                }""")).hasToString("[1, 2, 9]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Logger {
                  static create(): Logger {
                    return new Logger();
                  }
                  lines: Array<String> = [];
                  log(text: String): void {
                    this.lines.push(text);
                  }
                }
                class Service {
                  constructor(private readonly logger = Logger.create()) {}
                  run(): int {
                    this.logger.log("start");
                    return this.logger.lines.length;
                  }
                }
                function f() {
                  return new Service().run();
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Settings {
                  static readonly DEFAULT = new Settings(3);
                  constructor(readonly retries: int) {}
                }
                class Client {
                  constructor(readonly settings = Settings.DEFAULT) {}
                }
                function f() {
                  return new Client().settings.retries + 1;
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                function defaultRate(): double {
                  return 5;
                }
                class Price {
                  readonly total: double;
                  constructor(net: double, rate = defaultRate()) {
                    this.total = net * rate / 2;
                  }
                }
                function f() {
                  return [new Price(1).total, new Price(1, 3).total];
                }""")).hasToString("[2.5, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Base {
                  constructor(protected readonly seed = start()) {}
                }
                class Child extends Base {
                  next(): int {
                    return this.seed + 1;
                  }
                }
                function start() {
                  return 7;
                }
                function f() {
                  return new Child().next();
                }""")).isEqualTo(8);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstructorParameterTypeQueries(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function load() {
                  return { port: 80, host: "local" };
                }
                const CONFIG = load();
                class Server {
                  constructor(readonly config: typeof CONFIG) {}
                }
                function f() {
                  return new Server({ port: 1, host: "remote" }).config.host.toUpperCase();
                }""")).isEqualTo("REMOTE");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Product {
                  price: double = 5;
                }
                class Offer {
                  constructor(readonly price: Product["price"]) {}
                }
                function f() {
                  return new Offer(3).price / 2;
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function parse(text: String): int {
                  return text.length;
                }
                class TextReader {
                  constructor(private readonly parser: typeof parse) {}
                  read(text: String): int {
                    return this.parser(text);
                  }
                }
                function f() {
                  return new TextReader(parse).read("abc") + new TextReader((t) => 1).read("");
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                function parse(text: String): int {
                  return text.length;
                }
                class TextReader {
                  constructor(private readonly parser = parse) {}
                  read(text: String): int {
                    return this.parser(text);
                  }
                }
                function f() {
                  return new TextReader().read("abc") + new TextReader((t) => 1).read("");
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultArgumentsAndOverloads(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(x: int): int {
                      return x;
                    }
                    g(x: int, y: int = 1): int {
                      return x+y;
                    }
                    f(): int {
                      return this.g(3);
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(a: int, b: int = a+1, c: int = a+b): int {
                      return a+b+c
                    }
                    f(): int {
                      return this.g(2)-this.g(1, 1)+3
                    }
                  }
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(a: long, b: double = a, c: long = 2): long {
                      return a+c
                    }
                    f(): long {
                      return this.g(1)
                    }
                  }
                }""")).isEqualTo(3L);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static g(a: int = 2): int {
                      return a
                    }
                    f(): int {
                      return Test.g()
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    constructor(public a: int = 3, b: int = a) {}
                    f(): int {
                      return this.a
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    v: int = 4;
                    g(x: int = this.v): int {
                      return x
                    }
                    f(): int {
                      return this.g()
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { IntSupplier } from "java.util.function";
                namespace n {
                  export class Test {
                    g(x: int, h: IntSupplier = () => x+1): int {
                      return h()
                    }
                    f(): int {
                      return this.g(6)
                    }
                  }
                }""")).isEqualTo(7);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultArgumentsOfEarlierParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(x: int, y: int = x+1): int {
                      return y;
                    }
                    f(): int {
                      return this.g(3)
                    }
                  }
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultOverloadsOfInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: number): number;
                }
                function f() {
                  let p: P = {
                    m(x: number = 5) {
                      return x;
                    }
                  };
                  return p.m();
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: number): number;
                }
                function f() {
                  let p: P = {
                    m(x: number = 5) {
                      return x;
                    }
                  };
                  return p.m(3);
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m(x?: int): int;
                }
                interface B {
                  m(x?: int): int;
                }
                interface I extends A, B {}
                function f() {
                  let i: I = {
                    m(x?: int) {
                      return x ?? 1;
                    }
                  };
                  return i.m();
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(x: int = 5) {
                    return x;
                  }
                }
                class B extends A {
                  m(x?: int) {
                    return x ?? 7;
                  }
                }
                function f() {
                  let b = new B();
                  let a: A = b;
                  return a.m() + ":" + b.m();
                }""")).isEqualTo("7:7");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: number): number;
                }
                class C implements P {
                  m(x: number = 5) {
                    return x;
                  }
                }
                class D extends C {
                  m(x: number = 7) {
                    return x;
                  }
                }
                function f() {
                  let p: P = new D();
                  let c: C = new D();
                  return [p.m(), c.m(), p.m(2), new C().m(), c.m(undefined)].join();
                }""")).isEqualTo("7,7,2,5,7");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m(x?: int): int;
                }
                interface B {
                  m(x?: int): int;
                }
                class C implements A, B {
                  m(x?: int) {
                    return x ?? 1;
                  }
                }
                function f() {
                  let a: A = new C();
                  let b: B = new C();
                  return [a.m(), b.m(), a.m(4), b.m(undefined)].join();
                }""")).isEqualTo("1,1,4,1");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m(x?: int): int;
                }
                interface B {
                  m(x?: int): int;
                }
                interface I extends A, B {
                  n: int;
                }
                class C {
                  n = 3;
                  m(x: int = 9) {
                    return x + this.n;
                  }
                }
                function f() {
                  let i: I = new C();
                  return [i.m(), i.m(1), i.n].join();
                }""")).isEqualTo("12,4,3");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultParametersInOverrides(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Shape {
                  scale(f: double): String {
                    return "base";
                  }
                }
                class Square extends Shape {
                  scale(f = 2): String {
                    return `square ${f}`;
                  }
                }
                function f() {
                  const s: Shape = new Square();
                  return s.scale(5);
                }""")).isEqualTo("square 5");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Shape {
                  abstract scale(f: double): String;
                }
                class Square extends Shape {
                  scale(f = 2): String {
                    return `square ${f}`;
                  }
                }
                function f() {
                  const s: Shape = new Square();
                  return s.scale(5);
                }""")).isEqualTo("square 5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Shape<T> {
                  scale(f: T): String;
                }
                class Square implements Shape<double> {
                  scale(f = 2): String {
                    return `square ${f}`;
                  }
                }
                function f() {
                  const s: Shape<double> = new Square();
                  return s.scale(5);
                }""")).isEqualTo("square 5");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Shape {
                  scale(f: double): String;
                }
                class Square implements Shape {
                  factor = 2;
                  scale(f = this.factor): String {
                    return `square ${f}`;
                  }
                }
                function f() {
                  const s: Shape = new Square();
                  return s.scale(5);
                }""")).isEqualTo("square 5");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeferredParameterPropertyOverrides(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Entity {
                  constructor(readonly id: int, readonly createdAt = now()) {}
                  describe(): String {
                    return "#" + this.id;
                  }
                }
                function now() {
                  return 5;
                }
                class User extends Entity {
                  constructor(readonly id: int) {
                    super(0);
                  }
                }
                function f() {
                  return new User(7).describe();
                }""")).isEqualTo("#7");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Base {
                  constructor(protected name = defaultName()) {}
                  rename(name: String): void {
                    this.name = name;
                  }
                }
                function defaultName() {
                  return "base";
                }
                class Sub extends Base {
                  protected name: String = "sub";
                  get(): String {
                    return this.name;
                  }
                }
                function f() {
                  const sub = new Sub();
                  sub.rename("b");
                  return sub.get();
                }""")).isEqualTo("b");
        assertNotCompilable(jdkVersion, """
                class Item {
                  constructor(readonly at = now()) {}
                  at() {
                    return 1;
                  }
                }
                function now() {
                  return 5;
                }
                function f() {
                  return 1;
                }""",
                "Duplicate member at in Item: a field and a method have the same name");
        assertNotCompilable(jdkVersion, """
                class Base {
                  constructor(public value: int, private at = now()) {}
                }
                function now() {
                  return 5;
                }
                class Sub extends Base {
                  constructor(public value: String) {
                    super(1);
                  }
                }
                function f() {
                  return 1;
                }""",
                "The type String of the field value does not fit its type int in the superclass Base");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Base {
                  constructor(protected name = defaultName()) {}
                  rename(name: String): void {
                    this.name = name;
                  }
                }
                function defaultName() {
                  return "base";
                }
                class Greeter extends Base {
                  constructor(protected name: String) {
                    super(name);
                  }
                  greet(): String {
                    return "hi " + this.name;
                  }
                }
                function f() {
                  const greeter = new Greeter("a");
                  greeter.rename("b");
                  return greeter.greet();
                }""")).isEqualTo("hi b");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Counter {
                  constructor(protected count = start()) {}
                  increase(): void {
                    this.count += 1;
                  }
                }
                function start() {
                  return 1;
                }
                class Clicks extends Counter {
                  constructor(protected count: int) {
                    super(count);
                  }
                  click(): int {
                    this.increase();
                    return this.count;
                  }
                }
                function f() {
                  return new Clicks(4).click();
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDependentMemberAndParentTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Product {
                  price: double = 5;
                }
                abstract class Item {
                  abstract cost: Product["price"];
                }
                class Book extends Item {
                  cost: Product["price"] = 3;
                }
                function f() {
                  const item: Item = new Book();
                  return item.cost / 2;
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Product {
                  price: double = 5;
                }
                class Store<T> {
                  protected readonly items: Array<T> = [];
                  add(item: T): this {
                    this.items.push(item);
                    return this;
                  }
                  first(): T {
                    return this.items[0];
                  }
                }
                class Prices extends Store<Product["price"]> {
                  half(): double {
                    return this.first() / 2;
                  }
                }
                function f() {
                  return new Prices().add(3).half();
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function rate() {
                  return 2.5;
                }
                const RATE = rate();
                interface Convert<T> {
                  to(value: T): T;
                }
                class Half implements Convert<typeof RATE> {
                  to(value: typeof RATE): typeof RATE {
                    return value / 2;
                  }
                }
                function f() {
                  const c: Convert<double> = new Half();
                  return c.to(5);
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Product {
                  price: double = 5;
                }
                class PriceList {
                  [name: String]: Product["price"];
                }
                function f() {
                  const list = new PriceList();
                  list["a"] = 5;
                  return list["a"] / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function rate() { return 2.5; }
                const RATE = rate();
                interface Base<T> { ratio: T; }
                interface Item extends Base<typeof RATE> { id: int; }
                function f() {
                  const item: Item = { ratio: 5, id: 1 };
                  return item.ratio / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Product { ratio = 2.5; }
                interface Parent<T> { price: T; }
                interface Leaf extends Parent<Product["ratio"]> {}
                function f() {
                  const item: Leaf = { price: 5 };
                  return item.price / 2;
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDuplicateDeclarations(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Test {
                    f(): int {
                      return 1
                    }
                  }
                  export class Test {
                    f(): int {
                      return 2
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Test {
                    f(): int {
                      return 1
                    }
                  }
                  export class Test {
                    g(): int {
                      return 2
                    }
                  }
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum State {
                    A = 2, B = 4
                  }
                  export class Test {
                    f(): int {
                      return State.B.getValue()
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum State {
                    A = 2, B = 4
                  }
                  export class Test {
                    f(): int {
                      let s: State = State.B;
                      return s.getValue()
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum State {
                    A = 2, B = 4
                  }
                  export class Test {
                    f(): int {
                      return State.B.ordinal()
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum E {
                    A, B, C
                  }
                  export class Test {
                    f(): int {
                      let s: int = 0;
                      for (const e of E.values()) {
                        s += e.ordinal()
                      }
                      return s-1
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum E {
                    A = "a", B = "b"
                  }
                  export class Test {
                    f(): String {
                      return E.fromValue("b").name()
                    }
                  }
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum E {
                    A = "a", B = "b"
                  }
                  export class Test {
                    f(): String {
                      return E.valueOf("B").getValue()
                    }
                  }
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum E {
                    A = 1, B = 3
                  }
                  export class Test {
                    g(e: E): int {
                      switch (e) {
                        case E.A: return 1;
                        case E.B: return 3;
                        default: return 0
                      }
                    }
                    f(): int {
                      return this.g(E.B)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export enum E {
                    A = 1, B = 3
                  }
                  export class Test {
                    g(e: E): int {
                      switch (e) {
                        case E.A: return 1;
                        default: return 0
                      }
                    }
                    f(): int {
                      return this.g(null)
                    }
                  }
                }""")).isEqualTo(0);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFieldsOfOtherInstances(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Acc {
                    constructor(public x: int) {}
                  }
                  export class Test {
                    f(): int {
                      let a: Acc = new Acc(2);
                      a.x = 3;
                      return a.x;
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Parent {
                    x: int = 2;
                  }
                  export class Test extends Parent {
                    f(): int {
                      this.x = 4;
                      return this.x;
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    constructor(public x: int, protected y: int = 2) {}
                    s(): int {
                      return this.x+this.y
                    }
                  }
                  export class Test {
                    f(): int {
                      return new P(10).s()
                    }
                  }
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    v: int;
                    constructor(x: int) {
                      this.v = x
                    }
                  }
                  export class C extends P {
                    constructor() {
                      super(4);
                      this.v = this.v+5
                    }
                  }
                  export class Test {
                    f(): int {
                      return new C().v
                    }
                  }
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class C {
                    v: int = 1;
                    constructor(a: int) {
                      this.v = a
                    }
                    static of(): C {
                      return new C(11)
                    }
                  }
                  export class Test {
                    f(): int {
                      return C.of().v
                    }
                  }
                }""")).isEqualTo(11);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class L {
                    next: L = null;
                    constructor(public v: int) {}
                  }
                  export class Test {
                    f(): int {
                      const a: L = new L(1);
                      a.next = new L(2);
                      a.next.next = new L(3);
                      let s: int = 0;
                      let c: L = a;
                      while (c != null) {
                        s += c.v;
                        c = c.next
                      }
                      return s
                    }
                  }
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class L {
                    next: L = null;
                    constructor(public v: int) {}
                  }
                  export class Test {
                    f(): int {
                      const a: L = new L(1);
                      a.next = new L(2);
                      a.next.v += 3;
                      return a.next?.v+(a.next.next?.v ?? 1)
                    }
                  }
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    a: int[] = [1, 2];
                    f(): int {
                      this.a[0] += 9;
                      this.a[1] = this.a[0]++;
                      return this.a[1]*2
                    }
                  }
                }""")).isEqualTo(20);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    static c: int = 3
                  }
                  export class Test extends P {
                    f(): int {
                      return Test.c
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    static c(): int {
                      return 4
                    }
                  }
                  export class Test extends P {
                    f(): int {
                      return Test.c()
                    }
                  }
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFinalMethodsOfObject(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  notify(): void;
                }
                function f() {
                  let p: P = { notify() {} };
                  p.notify();
                  return 1;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  class: java.lang.Class;
                }
                class C implements P {
                  class: java.lang.Class = "s".getClass();
                }
                function f() {
                  return new C().class.getName();
                }""")).isEqualTo("java.lang.String");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface S {
                  notify(): string;
                  wait(ms: number): string;
                  notifyAll(): string;
                }
                class C implements S {
                  notify() {
                    return "n";
                  }
                  wait(ms: number) {
                    return "w" + ms;
                  }
                  notifyAll() {
                    return "a";
                  }
                }
                function f() {
                  let s: S = new C();
                  let t: S = {
                    notify() {
                      return "1";
                    },
                    wait(x) {
                      return "2";
                    },
                    notifyAll() {
                      return "3";
                    },
                  };
                  return s.notify() + s.wait(5) + s.notifyAll() + t.notify() + t.wait(1) + t.notifyAll();
                }""")).isEqualTo("nw5a123");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Subject {
                  l: Array<() => void> = [];
                  n = 0;
                  notify() {
                    this.l.forEach((g) => g());
                  }
                }
                class T extends Subject {
                  notify() {
                    this.n++;
                    super.notify();
                  }
                }
                function f() {
                  let s: Subject = new T();
                  s.l.push(() => {
                    s.n += 10;
                  });
                  s.notify();
                  s.notify();
                  return s.n;
                }""")).isEqualTo(22);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testForwardedConstructors(JdkVersion jdkVersion) throws Exception {
        Class<?> clazz = compile(jdkVersion, """
                namespace n {
                  export class Parent {
                    constructor(public x: int, y: int = 1) {}
                    private constructor(z: String) {}
                  }
                  export class Test extends Parent {
                    v: int = 3;
                    f(): int {
                      return this.x + this.v;
                    }
                  }
                }""", false).getClass("n.Test");
        Assertions.assertThat(Arrays.stream(clazz.getDeclaredConstructors()).map(Constructor::toString))
                .containsExactlyInAnyOrder("public n.Test(int)", "public n.Test(int,int)");
        Object test = clazz.getConstructor(int.class).newInstance(4);
        Assertions.assertThat(clazz.getMethod("f").invoke(test)).isEqualTo(7);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericsAndTypeAliases(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    id<T>(x: T): T {
                      return x
                    }
                    f(): int {
                      return this.id(3)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Box<T> {
                    constructor(public v: T) {}
                    get(): T {
                      return this.v
                    }
                  }
                  export class Test {
                    f(): String {
                      return new Box("s").get()
                    }
                  }
                }""")).isEqualTo("s");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Box<T extends Number> {
                    v: T;
                    constructor(v: T) {
                      this.v = v
                    }
                    get(): T {
                      return this.v
                    }
                  }
                  export class Test {
                    f(): int {
                      return new Box(7).get().intValue()
                    }
                  }
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const g = <T>(x: T): T => x;
                  return g(3)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  type Id = int;
                  export class Test {
                    g(x: Id): Id {
                      return x+1
                    }
                    f(): int {
                      return this.g(3)
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  type S = String;
                  export class Test {
                    f(): int {
                      let s: S = "hello";
                      return s.length
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int|null = 3;
                  return x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let x: String|null = "a";
                  return x
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInaccessibleMembers(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Parent {
                    private x: int = 2;
                  }
                  export class Test extends Parent {
                    f(): int {
                      return this.x;
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Parent {
                    private g(): int {
                      return 1;
                    }
                  }
                  export class Test extends Parent {
                    f(): int {
                      return this.g();
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class A {
                    private x: int = 1;
                    sum(o: A): int {
                      return this.x+o.x+1
                    }
                  }
                  export class Test {
                    f(): int {
                      return new A().sum(new A())
                    }
                  }
                }""")).isEqualTo(3);
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class A {
                    private x: int = 1
                  }
                  export class Test {
                    f(): int {
                      const a: A = new A();
                      a.x = 2;
                      return 1
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class A {
                    private x: int = 1
                  }
                  export class Test {
                    f(): int {
                      const a: A = new A();
                      a.x++;
                      return 1
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class A {
                    private static x(): int {
                      return 1
                    }
                  }
                  export class Test {
                    f(): int {
                      return A.x()
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Test {
                    private g(): int {
                      return 1
                    }
                    f(): int {
                      return new P().h()
                    }
                  }
                  export class P {
                    h(): int {
                      return new Test().g()
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    protected v: int = 4
                  }
                  export class Test extends P {
                    f(): int {
                      return this.v
                    }
                  }
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferenceFromInheritedConstructors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T> {
                  constructor(public value: T) {}
                }
                class Named<T> extends Box<T> {}
                function f() {
                  return new Named("q").value.toUpperCase();
                }""")).isEqualTo("Q");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T> {
                  constructor(public value: T) {}
                }
                class Names<T> extends Box<Array<T>> {
                  first(): T {
                    return this.value[0];
                  }
                }
                function f() {
                  return new Names(["q"]).first().toUpperCase();
                }""")).isEqualTo("Q");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Mapper<T> {
                  constructor(public apply: (v: T) => T) {}
                }
                class Twice<T> extends Mapper<T> {
                  run(v: T): T {
                    return this.apply(this.apply(v));
                  }
                }
                function f() {
                  return new Twice((s: String) => s + "!").run("a").toUpperCase();
                }""")).isEqualTo("A!!");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredReturnTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(b: boolean) {
                      if (b) {
                        let r: int = 1;
                        return r
                      } else {
                        let r: String = "s";
                        return 2
                      }
                    }
                    f(): int {
                      return this.g(true)
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(b: boolean) {
                      if (b) {
                        const r = 1;
                        return r
                      }
                      return 1.5
                    }
                    f(): double {
                      return this.g(false)
                    }
                  }
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g() {
                      const h = () => {
                        const k = () => {
                          return "s"
                        };
                        return 3
                      };
                      return h()
                    }
                    f(): int {
                      return this.g()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g() {
                      for (const x of [1, 2]) {
                        if (x == 2)return x
                      }
                      return 0
                    }
                    f(): Object {
                      return this.g()
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g() {
                      try {
                        const q: int = 7;
                        return q
                      } catch (e) {
                        return 0
                      } finally {}
                    }
                    f(): int {
                      return this.g()
                    }
                  }
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(b: boolean) {
                      if (b)return null;
                      return "n"
                    }
                    f(): Object {
                      return this.g(false)
                    }
                  }
                }""")).isEqualTo("n");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g() {
                      return this.h()+1
                    }
                    h() {
                      return this.k()+1
                    }
                    k() {
                      return 3
                    }
                    f(): int {
                      return this.g()
                    }
                  }
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedConstructors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    constructor(x: int) {
                      this.v = x
                    }
                    v: int = 1;
                  }
                  export class C extends P {
                    w: int = this.v+1;
                  }
                  export class Test {
                    f(): int {
                      let c: C = new C(3);
                      return c.v+c.w
                    }
                  }
                }""")).isEqualTo(7);
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class P {
                    constructor(x: int) {}
                  }
                  export class C extends P {
                    constructor() {}
                  }
                  export class Test {
                    f(): int {
                      return 1
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class C {
                    v: int;
                    constructor(x: int) {
                      let y: int = x+1;
                      this.v = y;
                    }
                  }
                  export class D extends C {
                    constructor(a: int) {
                      const b: int = a*2;
                      super(b);
                    }
                  }
                  export class Test {
                    f(): int {
                      return new D(2).v
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class C {
                    constructor(public a: int) {}
                  }
                  export class D extends C {
                    constructor() {
                      this(5)
                    }
                    constructor(b: int) {
                      super(b+1)
                    }
                  }
                  export class Test {
                    f(): int {
                      return new D().a
                    }
                  }
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class A {
                    constructor(protected x: int) {}
                  }
                  export class Test extends A {
                    constructor() {
                      const g = (): int => 10;
                      super(g()+1)
                    }
                    f(): int {
                      return this.x
                    }
                  }
                }""")).isEqualTo(11);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInheritedImplementations(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(x: int, y: int): int
                  }
                  export class C implements I {
                    a(x: int): int {
                      return x+1
                    }
                  }
                  export class Test {
                    f(): int {
                      const i: I = new C();
                      return i.a(3, 9)
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(): int
                  }
                  export abstract class B implements I {}
                  export class C extends B {
                    a(): int {
                      return 3
                    }
                  }
                  export class Test {
                    f(): int {
                      const i: I = new C();
                      return i.a()
                    }
                  }
                }""")).isEqualTo(3);
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export interface I {
                    a(): int
                  }
                  export abstract class B implements I {}
                  export class C extends B {}
                  export class Test {
                    f(): int {
                      return 1
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(): int
                  }
                  export class B {
                    a(): int {
                      return 3
                    }
                  }
                  export class C extends B implements I {}
                  export class Test {
                    f(): int {
                      const i: I = new C();
                      return i.a()
                    }
                  }
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceImplementation(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export interface Action {
                    g(): int;
                  }
                  export class Test implements Action {
                    f(): int {
                      let a: Action = this;
                      return a.g()
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export abstract class P {
                    abstract g(): String;
                    h(): String {
                      return this.g()
                    }
                  }
                  export class C extends P {
                    g(): String {
                      return "P"
                    }
                  }
                  export class Test {
                    f(): String {
                      return new C().h()
                    }
                  }
                }""")).isEqualTo("P");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export abstract class P {
                    abstract g(): String;
                  }
                  export class C extends P {}
                  export class Test {
                    f(): String {
                      return ""
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Comparator } from "java.util";
                namespace n {
                  export class C implements Comparator {
                    compare(a: Integer, b: Integer): int {
                      return b-a
                    }
                  }
                  export class Test {
                    f(): int {
                      let c: Comparator = new C();
                      return c.compare(2, 5)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    name: String
                  }
                  export class C implements I {
                    name: String = "x"
                  }
                  export class Test {
                    f(): String {
                      let i: I = new C();
                      return i.getName()
                    }
                  }
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    g(x: Object): Object
                  }
                  export class C implements I {
                    g(x: Integer): Integer {
                      return x+1
                    }
                  }
                  export class Test {
                    f(): int {
                      let i: I = new C();
                      return i.g(3)
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(x: int): int;
                    b?: String
                  }
                  export class C implements I {
                    b: String = null;
                    a(x: int): int {
                      return x+1
                    }
                  }
                  export class Test {
                    f(): int {
                      const i: I = new C();
                      return i.a(4)
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface A {
                    a(): int
                  }
                  export interface B extends A {
                    b(): int
                  }
                  export class C implements B {
                    a(): int {
                      return 1
                    }
                    b(): int {
                      return 3
                    }
                  }
                  export class Test {
                    f(): int {
                      const x: B = new C();
                      return x.a()+x.b()
                    }
                  }
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceProperties(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    x: int;
                    readonly y: boolean
                  }
                  export class C implements I {
                    constructor(public x: int, public y: boolean) {}
                  }
                  export class Test {
                    f(): int {
                      const i: I = new C(1, true);
                      i.setX(5);
                      return i.isY()?i.getX(): 0
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I<T> {
                    v: T;
                    get(k: T): T
                  }
                  export class C implements I<String> {
                    v: String = "v";
                    get(k: String): String {
                      return this.v+k
                    }
                  }
                  export class Test {
                    f(): String {
                      const i: I<String >= new C();
                      return i.get("") as String
                    }
                  }
                }""")).isEqualTo("v");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    readonly name: String
                  }
                  export class C implements I {
                    get name(): String {
                      return "g"
                    }
                  }
                  export class Test {
                    f(): String {
                      const i: I = new C();
                      return i.getName()
                    }
                  }
                }""")).isEqualTo("g");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    v: int
                  }
                  export class C implements I {
                    w: int = 0;
                    get v(): int {
                      return this.w
                    }
                    set v(x: int) {
                      this.w = x+1
                    }
                  }
                  export class Test {
                    f(): int {
                      const i: I = new C();
                      i.setV(5);
                      return i.getV()
                    }
                  }
                }""")).isEqualTo(6);
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export interface I {
                    v: int
                  }
                  export class C implements I {}
                  export class Test {
                    f(): int {
                      return 1
                    }
                  }
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInvalidConstructorAndIntersectionDeclarations(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class User {
                  constructor(public id: int);
                }
                function f() {
                  return 1;
                }""",
                "A constructor requires an implementation");
        assertNotCompilable(jdkVersion, """
                class User {
                  constructor(public { id }: { id: int } = { id: 1 }) {}
                }
                function f() {
                  return 1;
                }""",
                "A parameter property requires an identifier");
        assertNotCompilable(jdkVersion, """
                interface Sized {
                  size: int;
                }
                function f() {
                  const list: Sized & Array<int> = { size: 1 };
                  return list.size;
                }""",
                "An object literal cannot be converted to List");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testJavaInterop(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    toString(): String {
                      return "Test"
                    }
                    f(): String {
                      return `${this}`
                    }
                  }
                }""")).isEqualTo("Test");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { ArrayList } from "java.util";
                namespace n {
                  export class L extends ArrayList {
                    addTwo(): void {
                      this.add(1);
                      this.add(2)
                    }
                  }
                  export class Test {
                    f(): int {
                      let l: L = new L();
                      l.addTwo();
                      return l.size()
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { RuntimeException } from "java.lang";
                namespace n {
                  export class E extends RuntimeException {
                    constructor(m: String) {
                      super(m)
                    }
                  }
                  export class Test {
                    f(): String {
                      try {
                        throw new E("m")
                      } catch (e: RuntimeException) {
                        return e.getMessage()
                      }
                    }
                  }
                }""")).isEqualTo("m");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Math } from "java.lang";
                namespace n {
                  export class Test {
                    f(): int {
                      return Math.max(1, 3)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Math } from "java.lang";
                namespace n {
                  export class Test {
                    f(): double {
                      return Math.max(1, 3.0)
                    }
                  }
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Math } from "java.lang";
                namespace n {
                  export class Test {
                    f(): double {
                      let i: int = 4;
                      return Math.sqrt(i)
                    }
                  }
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { StringBuilder } from "java.lang";
                namespace n {
                  export class Test {
                    f(): String {
                      return new StringBuilder().append("a").append("b").append("c").toString()
                    }
                  }
                }""")).isEqualTo("abc");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { HashMap } from "java.util";
                namespace n {
                  export class Test {
                    f(): int {
                      const m: HashMap = new HashMap();
                      m.put("a", 1);
                      m.put("b", 2);
                      return m.size()
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { HashMap } from "java.util";
                namespace n {
                  export class Test {
                    f(): int {
                      const m: HashMap = new HashMap();
                      m.put("a", 1);
                      m["b"] = 2;
                      return m.get("b")
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { ArrayList, List } from "java.util";
                namespace n {
                  export class Test {
                    g(l: List): int {
                      return l.size()+l.length
                    }
                    f(): int {
                      const l: ArrayList = new ArrayList();
                      l.add(1);
                      l[1] = 2;
                      return this.g(l)-1
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Thread } from "java.lang";
                namespace n {
                  export class Test {
                    f(): String {
                      const t: Thread = new Thread(() => {}, "T1");
                      return t.getName()
                    }
                  }
                }""")).isEqualTo("T1");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Callable } from "java.util.concurrent";
                namespace n {
                  export class Test {
                    f(): int {
                      const c: Callable = () => 5;
                      return c.call()
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Collections, ArrayList, Comparator } from "java.util";
                namespace n {
                  export class Test {
                    f(): String {
                      const l: ArrayList = new ArrayList();
                      l.add("a");
                      l.add("b");
                      const c: Comparator = (x: String, y: String): int => y.compareTo(x);
                      Collections.sort(l, c);
                      return l.get(0)+","+l.get(1)
                    }
                  }
                }""")).isEqualTo("b,a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMethodSelection(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Test {
                    g(x: String, y: int): int {
                      return y;
                    }
                    f(): int {
                      return this.g(1, 2)
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Test {
                    g(x: int, y: int): int {
                      return y;
                    }
                    f(): int {
                      return this.g("bad", 2)
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                import { Math } from "java.lang";
                namespace n {
                  export class Test {
                    f(): int {
                      return Math.max("bad", 2)
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Collections, ArrayList } from "java.util";
                namespace n {
                  export class Test {
                    f(): int {
                      let x: ArrayList = new ArrayList();
                      Collections.reverse(x);
                      return 1
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Collections, ArrayList } from "java.util";
                namespace n {
                  export class Test {
                    f(): int {
                      let x: ArrayList = new ArrayList();
                      Collections.sort(x);
                      return 1
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Parent {
                    g(): int {
                      return 3;
                    }
                  }
                  export class Acc extends Parent {}
                  export class Test {
                    run(a: Parent): int {
                      return a.g()
                    }
                    f(): int {
                      let a: Acc = new Acc();
                      return this.run(a)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(a: Object[]): int {
                      return a.length
                    }
                    f(): int {
                      const s: String[] = ["a"];
                      return this.g(s)
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static g(b: int, ...a: Object[]): int {
                      return a.length
                    }
                    f(): int {
                      return Test.g(1, "x", 2)
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(x: int): String {
                      return "int"
                    }
                    g(x: double): String {
                      return "double"
                    }
                    g(x: String): String {
                      return "s"
                    }
                    f(): String {
                      return this.g(1)
                    }
                  }
                }""")).isEqualTo("int");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(x: int): String {
                      return "int"
                    }
                    g(x: double): String {
                      return "double"
                    }
                    f(): String {
                      return this.g(1.5)
                    }
                  }
                }""")).isEqualTo("double");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class A {}
                  export class B extends A {}
                  export class Test {
                    g(x: Object): String {
                      return "o"
                    }
                    g(x: B): String {
                      return "b"
                    }
                    f(): String {
                      return this.g(new A())
                    }
                  }
                }""")).isEqualTo("o");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class A {}
                  export class B extends A {}
                  export class Test {
                    g(x: A): String {
                      return "a"
                    }
                    g(x: B): String {
                      return "b"
                    }
                    f(): String {
                      return this.g(new B())
                    }
                  }
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(...a: int[]): int {
                      let s: int = 0;
                      for (const i of a) {
                        s += i
                      }
                      return s
                    }
                    f(): int {
                      return this.g(1, 2, 3)+this.g()
                    }
                  }
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    g(s: String, ...a: String[]): String {
                      return a.join(s)
                    }
                    f(): String {
                      return this.g("-", "a", "b")
                    }
                  }
                }""")).isEqualTo("a-b");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    f(): int {
                      return this.g(null)
                    }
                    g(x: String): int {
                      return x == null?1: 2
                    }
                  }
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Test {
                    f(): int {
                      return this.nope()
                    }
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                namespace n {
                  export class Test {
                    f(): int {
                      return this.nope
                    }
                  }
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamesOfGeneratedClasses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test$Lambda$1 {
                    v: int = 2
                  }
                  export class Test$Lambda$2 {
                    v: int = 1
                  }
                  export class Test {
                    f(): int {
                      const g = (): int => 2;
                      return g()+new Test$Lambda$1().v+new Test$Lambda$2().v
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$1", """
                export class $ {
                  v: int = 1
                }
                export function g(): int {
                  return 2+new $().v
                }
                export class T {}
                export function f(): int {
                  return g()
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamespaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  class Acc {
                    x: int = 3
                  }
                  export class Test {
                    f(): int {
                      let a: Acc = new Acc();
                      return a.x;
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  class Acc {
                    g(): int {
                      return 3;
                    }
                  }
                  export class Test {
                    f(): int {
                      let a: Acc = new Acc();
                      return a.g();
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export class Counter {
                  x: int = 2;
                  next(): int {
                    return this.x
                  }
                }
                export function f(): int {
                  let a: Counter = new Counter();
                  return a.next()
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "Test", """
                export class Counter {
                  x: int = 2;
                  next(): int {
                    return this.x
                  }
                }
                export class Test {
                  f(): int {
                    let a: Counter = new Counter();
                    return a.next()
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  class Hid {
                    v(): int {
                      return 8
                    }
                  }
                  export class Test {
                    f(): int {
                      return new Hid().v()
                    }
                  }
                }""")).isEqualTo(8);
        assertNotCompilable(jdkVersion, """
                namespace n {
                  class Hid {
                    v(): int {
                      return 8
                    }
                  }
                }
                namespace m {
                  export class Test {
                    f(): int {
                      return new Hid().v()
                    }
                  }
                }""");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class A {
                    static v: int = 1
                  }
                  export namespace o {
                    export class A {
                      static v: int = 2
                    }
                    export class T {
                      g(): int {
                        return A.v
                      }
                    }
                  }
                  export class Test {
                    f(): int {
                      return new o.T().g()
                    }
                  }
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalInterfaceMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(x: int): int;
                    b?: String;
                    c?(x: int): int
                  }
                  export class C implements I {
                    a(x: int): int {
                      return x+1
                    }
                  }
                  export class Test {
                    f(): Object {
                      const i: I = new C();
                      return i.getB()
                    }
                  }
                }""")).isNull();
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(x: int): int;
                    b?: String;
                    c?(x: int): int
                  }
                  export class C implements I {
                    a(x: int): int {
                      return x+1
                    }
                  }
                  export class Test {
                    f(): int {
                      const i: I = new C();
                      return i.c(1)
                    }
                  }
                }""")).isInstanceOf(JsTypeError.class).hasMessage("c is not a function");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(x: int): int;
                    c?(x: int): int
                  }
                  export class C implements I {
                    a(x: int): int {
                      return x+1
                    }
                    c(x: int): int {
                      return x
                    }
                  }
                  export class Test {
                    f(): int {
                      const i: I = new C();
                      return i.c(7)
                    }
                  }
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(x: int): int;
                    c?(x: int): int
                  }
                  export class Test {
                    f(): int {
                      const i: I = (x: int): int => x+1;
                      return i(2)
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThatThrownBy(() -> run(jdkVersion, "n.Test", """
                namespace n {
                  export interface I {
                    a(x: int): int;
                    c?(x: int): String
                  }
                  export class Test {
                    f(): Object {
                      const i: I = (x: int): int => x+1;
                      return i.c(2)
                    }
                  }
                }""")).isInstanceOf(JsTypeError.class).hasMessage("c is not a function");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsForDefaultArguments(JdkVersion jdkVersion) throws Exception {
        Class<?> clazz = compile(jdkVersion, """
                export function f(x: int, y: int = x, z: long = x + y): long {
                  return x * 100 + y * 10 + z;
                }""", false).getClass("$");
        Assertions.assertThat(clazz.getMethod("f", int.class).invoke(null, 1)).isEqualTo(112L);
        Assertions.assertThat(clazz.getMethod("f", int.class, int.class).invoke(null, 1, 2)).isEqualTo(123L);
        Assertions.assertThat(clazz.getMethod("f", int.class, int.class, long.class).invoke(null, 1, 2, 9L)).isEqualTo(129L);
        assertNotCompilable(jdkVersion, "export function f(x?: int, y: int): int { return y }");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverridesOfBoxedInterfaceParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Counter {
                  next(step?: int): String;
                }
                class Base implements Counter {
                  next(step: int = 1): String {
                    return "base " + step;
                  }
                }
                class Sub extends Base {
                  next(step?: int): String {
                    return "sub " + (step ?? 5);
                  }
                }
                function f() {
                  const sub = new Sub();
                  const base: Base = sub;
                  const counter: Counter = sub;
                  return [sub.next(4), base.next(4), counter.next(4), base.next()];
                }""")).isEqualTo(java.util.List.of("sub 4", "sub 4", "sub 4", "sub 5"));
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Task {
                  abstract run(times?: int): String;
                }
                class Print extends Task {
                  run(times: int = 1): String {
                    return "print " + times;
                  }
                }
                class Quiet extends Print {
                  run(times?: int): String {
                    return "quiet " + (times ?? 0);
                  }
                }
                function f() {
                  const tasks: Array<Print> = [new Print(), new Quiet()];
                  return tasks.map((task) => task.run(2));
                }""")).isEqualTo(java.util.List.of("print 2", "quiet 2"));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Sink<T> {
                  write(value: T, times?: int): String;
                }
                class Plain<T> implements Sink<T> {
                  write(value: T, times: int = 3): String {
                    return "plain";
                  }
                }
                class Marked extends Plain<{ id: int }> {
                  write(value?: { id: int }, times?: int): String {
                    return "marked " + value!.id;
                  }
                }
                function f() {
                  return new Marked().write({ id: 3 }, 1);
                }""")).isEqualTo("marked 3");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Counter {
                  next(step?: int): String;
                }
                class Base implements Counter {
                  next(step: int = 1): String {
                    return "base " + step;
                  }
                }
                class Sub extends Base {
                  next(step?: int): String {
                    return "sub, " + super.next(step);
                  }
                }
                function f() {
                  return [new Sub().next(4), new Sub().next()];
                }""")).isEqualTo(java.util.List.of("sub, base 4", "sub, base 1"));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverridesOfSharedDefaultEntries(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { name: String };
                class Base {
                  greet({ name }: Options = { name: "?" }): String {
                    return "base " + name;
                  }
                }
                class Sub extends Base {
                  greet(options: Options): String {
                    return "sub " + options.name;
                  }
                }
                function f() {
                  const greeter: Base = new Sub();
                  const list: Array<Options> = [{ name: "a" }];
                  return [greeter.greet({ name: "a" }), greeter.greet(list[0])];
                }""")).isEqualTo(java.util.List.of("sub a", "sub a"));
        Assertions.assertThat(run(jdkVersion, "$", """
                class Shape {
                  scale({ by }: { by: int } = { by: 1 }): int {
                    return by;
                  }
                }
                class Square extends Shape {
                  scale({ by }: { by: int }): int {
                    return by * by;
                  }
                }
                function resize(shape: Shape, options?: { by: int }): int {
                  return shape.scale(options ?? { by: 7 });
                }
                function f() {
                  return [resize(new Square(), { by: 3 }), resize(new Square()), resize(new Shape())];
                }""")).isEqualTo(java.util.List.of(9, 49, 7));
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Settings {
                  size?: { width: int };
                }
                class Panel {
                  draw({ width }: { width: int } = { width: 10 }): String {
                    return "panel " + width;
                  }
                }
                class Dialog extends Panel {
                  draw(size?: { width: int }): String {
                    return "dialog " + (size?.width ?? 0);
                  }
                }
                function f() {
                  const settings: Settings = { size: { width: 5 } };
                  const panels: Array<Panel> = [new Panel(), new Dialog()];
                  return panels.map((panel) => panel.draw(settings.size));
                }""")).isEqualTo(java.util.List.of("panel 5", "dialog 5"));
        Assertions.assertThat(run(jdkVersion, "$", """
                class Base {
                  scale(n: int = 1, next: () => int = () => ++n): int { return next(); }
                }
                class Square extends Base {
                  scale(n: int, next: () => int): int { return n * n; }
                }
                function f() {
                  const shape: Base = new Square();
                  const values = [3];
                  return shape.scale(values[0], () => 2);
                }""")).isEqualTo(9);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testParameterPropertyOrder(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class User {
                  active = true;
                  constructor(public id: int) {}
                }
                function f() {
                  return JSON.stringify(new User(1));
                }""")).isEqualTo("{\"id\":1,\"active\":true}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class User {
                  constructor(public id = nextId()) {}
                  active = true;
                }
                function nextId() {
                  return 7;
                }
                function f() {
                  return JSON.stringify(new User());
                }""")).isEqualTo("{\"id\":7,\"active\":true}");
        Assertions.assertThat(run(jdkVersion, "$", """
                class User {
                  active = true;
                  constructor(public id: int, public name: String) {}
                }
                function f() {
                  const names: Array<String> = [];
                  for (const name in new User(1, "a")) names.push(name);
                  return names;
                }""")).hasToString("[id, name, active]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPrivateNames(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    #x: int = 2;
                    x: int = 1;
                    f(): int {
                      return this.#x+this.x
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    #g(): int {
                      return 2;
                    }
                    g(): int {
                      return 1;
                    }
                    f(): int {
                      return this.#g()+this.g()
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static #n: int = 4;
                    static #inc(): int {
                      return ++Test.#n
                    }
                    f(): int {
                      return Test.#inc()
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    #a: int = 1;
                    add(o: Test): int {
                      return this.#a+o.#a+1
                    }
                    f(): int {
                      return this.add(new Test())
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    #p: int = 5;
                    #g(): int {
                      return this.#p
                    }
                    f(): int {
                      const h = (): int => this.#g();
                      return h()
                    }
                  }
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRepeatedInterfaces(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {}
                interface B extends A, A {}
                function f() {
                  return 1;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface C extends java.util.List<string>, java.util.List<string> {}
                function f() {
                  return 1;
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSealedJavaInterfaces(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface I extends java.lang.constant.ConstantDesc {}
                function f() {
                  return 1;
                }""", "The interface java.lang.constant.ConstantDesc is sealed and does not permit I as a subtype");
        assertNotCompilable(jdkVersion, """
                abstract class C implements java.lang.constant.ConstantDesc {}
                function f() {
                  return 1;
                }""", "The interface java.lang.constant.ConstantDesc is sealed and does not permit C as a subtype");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStandaloneFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function g(x: int): int {
                  return x+1
                }
                export function f(): int {
                  return g(3)
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(x: int = 2): int {
                  return x == 0?1: x*f(x-1)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.$", """
                namespace n {
                  export function g(x: int): int {
                    return x+1
                  }
                  export function f(): int {
                    return g(3)
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function a(x: int): int {
                  return b(x)*2
                }
                function b(x: int): int {
                  return x+1
                }
                export function f(): int {
                  return a(2)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function fact(n: int): int {
                  if (n <= 1)return 1;
                  return n*fact(n-1)
                }
                export function f(): int {
                  return fact(5)
                }""")).isEqualTo(120);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function g(x: int): String {
                  return "i"+x
                }
                export function g(x: String): String {
                  return "s"+x
                }
                export function f(): String {
                  return g("1")
                }""")).isEqualTo("s1");
        assertNotCompilable(jdkVersion, """
                export function g(x: int): int {
                  return x
                }
                export function f(): int {
                  return g("a")
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export class C {
                  static s: int = 1;
                  m(): int {
                    return h()+C.s
                  }
                }
                export function h(): int {
                  return 2
                }
                export function f(): int {
                  return new C().m()
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStaticInitializers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "A", """
                class A {
                  static x: long = 2;
                  static f(): long {
                    return A.x;
                  }
                }""")).isEqualTo(2L);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static x: Integer = 2;
                    static f(): Integer {
                      return Test.x
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static x: double = 2;
                    static f(): double {
                      return Test.x
                    }
                  }
                }""")).isEqualTo(2.0D);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static a: int = 10;
                    static b: int = Test.a*2;
                    static c: int;
                    static {
                      Test.c = Test.a+Test.b;
                    }
                    f(): int {
                      return Test.c
                    }
                  }
                }""")).isEqualTo(30);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStaticThis(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static x: int = 1;
                    static f(): int {
                      return this.x
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static x: int = 1;
                    static f(): int {
                      this.x = 3;
                      return Test.x;
                    }
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static g(): int {
                      return 2;
                    }
                    static f(): int {
                      return this.g();
                    }
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    static g(): int {
                      return 5
                    }
                    static h(): int {
                      return this.g()+Test.g()
                    }
                    f(): int {
                      return Test.h()
                    }
                  }
                }""")).isEqualTo(10);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { Runnable } from "java.lang";
                namespace n {
                  export class Test {
                    static c: int = 0;
                    static g(): int {
                      const r: Runnable = () => {
                        this.c++
                      };
                      r.run();
                      return this.c
                    }
                    f(): int {
                      return Test.g()
                    }
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSuperMethods(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    g(): int {
                      return 2
                    }
                  }
                  export class Test extends P {
                    g(): int {
                      return super.g()+3
                    }
                    f(): int {
                      return this.g()
                    }
                  }
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class P {
                    g(): int {
                      return 2
                    }
                  }
                  export class Test extends P {
                    g(): int {
                      return 3
                    }
                    f(): int {
                      const h = (): int => super.g();
                      return h()
                    }
                  }
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTypeArgumentsOfParents(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class B extends A<string> {
                  x: int = 1;
                }
                class A<T> {
                  v: T | null = null;
                }
                export function f(): int {
                  return new B().x;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface B extends A<string> {
                  x: int;
                }
                interface A<T> {
                  v: T;
                }
                class C implements D<int>, B {
                  v = "s";
                  x = 1;
                  w = 5;
                }
                interface D<T> {
                  w: T;
                }
                export function f(): int {
                  return new C().x;
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                class B extends A<string, int> {
                  x: int = 1;
                }
                class A<T> {
                  v: T | null = null;
                }
                export function f(): int {
                  return new B().x;
                }""", "The type A needs 1 type arguments, but got 2");
        assertNotCompilable(jdkVersion, """
                interface B extends A<string, int> {
                  x: int;
                }
                interface A<T> {
                  v: T;
                }
                export function f(): int {
                  return 1;
                }""", "The type A needs 1 type arguments, but got 2");
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace n {
                  export class B extends m.A<string> {
                    x: int = 1;
                  }
                }
                namespace m {
                  export class A<T> {
                    v: T | null = null;
                  }
                }
                export function f(): int {
                  return new n.B().x;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface B<T> extends A<C<T>> {
                  x: int;
                }
                interface A<T> {
                  v: T;
                }
                class C<T> {
                  y: int = 1;
                }
                class D implements B<string> {
                  x = 1;
                  v = new C<string>();
                }
                export function f(): int {
                  const d: A<C<string>> = new D();
                  return d.v.y;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class E extends D {}
                class D extends B<int> {
                  w = "a";
                }
                class B<U> extends A<string, U> {}
                class A<T, U = T> {
                  v: T | null = null;
                  u: U | null = null;
                }
                export function f(): string {
                  let e = new E();
                  e.u = 1;
                  e.v = "a";
                  return e.v + e.u;
                }""")).isEqualTo("a1");
        assertNotCompilable(jdkVersion, """
                class A<T> {
                  v: T | null = null;
                }
                class B extends A<string, int> {}
                export function f(): int {
                  return 1;
                }""", "The type A needs 1 type arguments, but got 2");
        Assertions.assertThat(run(jdkVersion, "$", """
                import { ArrayList, HashMap } from "java.util";
                class A<T, U = T> {
                  v: T | null = null;
                }
                class B extends A<string> {}
                class C extends A<int, string> {}
                class D<T> extends A<T> {}
                class E extends A {}
                class F extends ArrayList<string> {}
                class G extends HashMap<string, int> {}
                class H extends HashMap {}
                export function f(): int {
                  return 1;
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                import { HashMap } from "java.util";
                class G extends HashMap<string> {}
                export function f(): int {
                  return 1;
                }""", "The type java.util.HashMap needs 2 type arguments, but got 1");
        assertNotCompilable(jdkVersion, """
                interface A<T = string, U> {}
                interface B<T> extends A<T> {}
                export function f(): int {
                  return 1;
                }""", "The type A needs 2 type arguments, but got 1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVoidAsTypeArgument(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                interface B<T extends void> {}
                function f() {
                  return 1;
                }""", "The constraint of the type parameter T cannot be void");
        assertNotCompilable(jdkVersion, """
                interface A<T> {}
                interface B<T> extends A<T, string> {}
                function f() {
                  return 1;
                }""", "The type A needs 1 type arguments, but got 2");
    }
}
