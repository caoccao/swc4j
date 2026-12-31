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
import java.util.stream.Collectors;
import java.util.stream.IntStream;

/**
 * Tests for calls, parameters and function values in compiled programs.
 */
public class TestByteCodeCompilerFunctions extends BaseTestCompilePrograms {

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAdaptingRestToRest(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(...b: Array<any>) {
                  return b.length;
                }
                function f() {
                  const g: (a: int, ...n: Array<any>) => int = add;
                  return [g(1), g(1, 2), g(1, 2, 3)];
                }""")).isEqualTo(List.of(1, 2, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                const add = (...b: Array<any>) => b.length;
                function f() {
                  const g: (a: int, ...n: Array<any>) => int = add;
                  return [g(1), g(1, 2), g(1, 2, 3)];
                }""")).isEqualTo(List.of(1, 2, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(...b: Array<int>) {
                  return b.length;
                }
                function f() {
                  const g: (a: int, ...n: Array<int>) => int = add;
                  return [g(1), g(1, 2), g(1, 2, 3)];
                }""")).isEqualTo(List.of(1, 2, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(a: int, ...b: Array<int>) {
                  return a + b.length;
                }
                function f() {
                  const g: (...n: Array<int>) => int = add;
                  return [g(1), g(1, 2), g(1, 2, 3)];
                }""")).isEqualTo(List.of(1, 2, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                const add = (a: int, ...b: Array<int>) => a + b.length;
                function f() {
                  const g: (...n: Array<int>) => int = add;
                  return [g(1), g(1, 2), g(1, 2, 3)];
                }""")).isEqualTo(List.of(1, 2, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const g: (a: int, ...n: Array<int>) => int = (...b: Array<int>) => b.length;
                  return g(3, 4, 5);
                }""")).isEqualTo(3);
    }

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
    public void testArrowDefaultTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const shout = (names = ["anyone"]) => names.map((name) => name.toUpperCase());
                function f() {
                  return [shout(), shout(["b"])];
                }""")).hasToString("[[ANYONE], [B]]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const greet = (user = { name: "nobody", age: 1 }) => user.name.toUpperCase() + user.age;
                function f() {
                  return [greet(), greet({ name: "a", age: 2 })];
                }""")).hasToString("[NOBODY1, A2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const half = (values = [1.5]) => values[0] / 2;
                function f() {
                  return [half(), half([5])];
                }""")).hasToString("[0.75, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const middle = (low: double, range = { low, high: low + 1 }) => (range.low + range.high) / 2;
                function f() {
                  return [middle(1), middle(1, { low: 2, high: 5 })];
                }""")).hasToString("[1.5, 3.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Text {
                  readonly first = (words = ["none"]) => words[0].toUpperCase();
                }
                function f() {
                  return new Text().first(["b"]);
                }""")).isEqualTo("B");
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
    public void testCommonCallbackSignatures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(short = true) {
                  const g = short ? () => 1.5 : () => "a";
                  return g();
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function parser(kind: string) {
                  if (kind === "n") return (s: string) => s.length / 2;
                  return (s: string) => s.toUpperCase();
                }
                function f() {
                  return [parser("n")("abc"), parser("t")("abc")];
                }""")).hasToString("[1, ABC]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(s: string) {
                  return s.length / 2;
                }
                function upper(s: string) {
                  return s.toUpperCase();
                }
                function f(short = true) {
                  return (short ? half : upper)("abc");
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(b = true) {
                  const g = b ? (x: number) => 1 : (x: number) => 2.5;
                  return g(1);
                }""")).isEqualTo(1.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCommonDefaultedPrimitiveSignatures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(flag: boolean) {
                  return flag ? () => 1 : (n: int = 2) => n;
                }
                function f() {
                  return [g(true)(), g(false)(), g(false)(4)];
                }""")).isEqualTo(List.of(1, 2, 4));
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(flag: boolean) {
                  return flag ? () => 1 : (n: int = 2) => n;
                }
                function f() {
                  return g(false)(undefined);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(flag: boolean) {
                  return flag ? (x: int) => x : (x: int, y: int = 4) => x + y;
                }
                function f() {
                  return [g(true)(2), g(false)(2)];
                }""")).isEqualTo(List.of(2, 6));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCommonFunctionArity(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function operation(name: String) {
                  switch (name) {
                    case "inc":
                      return (n: int) => n + 1;
                    case "twice":
                      return (n: int) => n * 2;
                    default:
                      return () => 0;
                  }
                }
                function f() {
                  return [operation("inc")(3), operation("twice")(3), operation("?")(1)];
                }""")).hasToString("[4, 6, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const done: boolean = false;
                  const next = done ? () => 0 : (n: int) => n + 1;
                  return next(1);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                const STEPS = [() => 5, (n: int) => n + 1];
                function f() {
                  return [STEPS[0](7), STEPS[1](1)];
                }""")).hasToString("[5, 2]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCommonRestSignatures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(flag: boolean) {
                  return flag ? () => 1 : (...n: Array<int>) => n.length;
                }
                function f() {
                  return g(false)(1, 2, 3);
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(flag: boolean) {
                  return flag ? (x: int) => x : (x: int, ...n: Array<int>) => x + n.length;
                }
                function f() {
                  return [g(true)(2, 3), g(false)(2, 3)];
                }""")).isEqualTo(List.of(2, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(flag: boolean) {
                  return flag ? (...n: Array<int>) => n.length : (...n: Array<int>) => "" + n.length;
                }
                function f() {
                  return g(false)(1, 2, 3);
                }""")).isEqualTo("3");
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
    public void testComputedCalls(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const TABLE = { add: (a: number, b: number) => a + b, div: (a: number, b: number) => a / b };
                type Op = keyof typeof TABLE;
                function run(op: Op, a: number, b: number) {
                  return TABLE[op](a, b);
                }
                function f() {
                  return [run("add", 1, 2), run("div", 5, 2)];
                }""")).hasToString("[3.0, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Calc {
                  half(n: number) {
                    return n / 2;
                  }
                  twice(n: number) {
                    return n * 2;
                  }
                }
                function run(c: Calc, k: "half" | "twice") {
                  return c[k](5);
                }
                function f() {
                  return [run(new Calc(), "half"), run(new Calc(), "twice")];
                }""")).hasToString("[2.5, 10.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Calc {
                  half(n: number): number;
                }
                function run(c: Calc, k: keyof Calc) {
                  return c[k](5);
                }
                function f() {
                  const c: Calc = { half: (n) => n / 2 };
                  return run(c, "half");
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testContextualCallbackValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Button {
                  onClick: (e: { x: number; id: string }) => string = (e) => e.id;
                }
                function f() {
                  const b = new Button();
                  b.onClick = (e) => e.id.toUpperCase() + e.x / 2;
                  return b.onClick({ x: 5, id: "q" });
                }""")).isEqualTo("Q2.5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(upper = true) {
                  const g: (s: string) => string = upper ? (s) => s.toUpperCase() : (s) => s.trim();
                  return g("ab");
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                function show(format?: (s: string) => string) {
                  const g = format ?? ((s) => s.toUpperCase());
                  return g("ab");
                }
                function f() {
                  return show();
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                function make(kind: string): (s: string) => string {
                  return kind === "up" ? (s) => s.toUpperCase() : (s) => s;
                }
                function f() {
                  return make("up")("a");
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function use(g: (x: string) => string) { return g("a"); }
                function f(b = true) {
                  return use(b ? x => x.toUpperCase() : x => x.trim());
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testContextualRestParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const join: (...parts: Array<String>) => String = (...p) => p.map((x) => x.toUpperCase()).join("-");
                function f() {
                  return join("a", "b");
                }""")).isEqualTo("A-B");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Log {
                  write(...parts: Array<String>): String;
                }
                const log: Log = { write: (...p) => p.map((x) => x.toUpperCase()).join("-") };
                function f() {
                  return log.write("a", "b");
                }""")).isEqualTo("A-B");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Run = (...hs: Array<(s: String) => int>) => int;
                const run: Run = (...hs) => hs.reduce((sum, h) => sum + h("ab"), 0);
                function f() {
                  return run((s) => s.length, (s) => 1);
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeclaredOverloadSignatures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function parse(x: String): int;
                function parse(x: int): String;
                function parse(x: any): any {
                  return typeof x === "number" ? "n" + x : x.length;
                }
                function f() {
                  return parse(5).toUpperCase();
                }""")).isEqualTo("N5");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Registry {
                  get(k: "size"): int;
                  get(k: "name"): String;
                  get(k: String): any {
                    return k === "size" ? 5 : "q";
                  }
                }
                function f() {
                  const r = new Registry();
                  return [r.get("size") + 1, r.get("name").toUpperCase()];
                }""")).hasToString("[6, Q]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Source {
                  on(e: "data", h: (n: int) => void): void;
                  on(e: "text", h: (s: String) => void): void;
                  on(e: String, h: any): void {
                    (h as (x: any) => void)(e === "data" ? 5 : "q");
                  }
                }
                function f() {
                  let r = "";
                  const s = new Source();
                  s.on("data", (n) => {
                    r += n + 1;
                  });
                  s.on("text", (t) => {
                    r += t.toUpperCase();
                  });
                  return r;
                }""")).isEqualTo("6Q");
        assertNotCompilable(jdkVersion, """
                function parse(x: String): int;
                function parse(x: int): String;
                function parse(x: any): any {
                  return typeof x === "number" ? "n" + x : x.length;
                }
                function f() {
                  return parse(true);
                }""",
                "No overload of parse accepts these arguments");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Parser {
                  run(x: int): String;
                  run(x: String): int;
                  run(x: any): any { return "x"; }
                  static run(x: String): String { return x; }
                }
                function f() {
                  return Parser.run("x");
                }""")).isEqualTo("x");
        assertNotCompilable(jdkVersion, """
                function parse(x: "n"): int;
                function parse(x: "s"): String;
                function parse(x: any): any { return x; }
                function f() {
                  return parse("q");
                }""", "No overload of parse accepts these arguments");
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
    public void testDefaultValuesBeforeRequiredParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(a: int = 1, b: int): int {
                  return a+b
                }
                export function f(): int {
                  return add(undefined, 2)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(a: int = 5, b: int): int {
                    return a+b
                  }
                }
                export function f(): int {
                  return new A().m(undefined, 2)
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(a: number = 1, b: number, c?: number): number {
                  return a+b+(c ?? 0)
                }
                class T {
                  constructor(public p: string = "x", public q: number) {}
                  m(a: number = 2, b: number): number {
                    return a*b
                  }
                }
                export function f(): Object {
                  return [add(undefined, 2), add(5, 2, 1), new T(undefined, 3).p, new T("z", 3).m(undefined, 4)]
                }""")).hasToString("[3.0, 8.0, x, 8.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultValuesOfManyParameters(JdkVersion jdkVersion) throws Exception {
        // Each bit mask of the undefined arguments stands for 31 parameters
        for (int count : new int[]{31, 32, 62, 63, 100}) {
            String params = IntStream.range(0, count).mapToObj(i -> "a" + i + ": int = " + i)
                    .collect(Collectors.joining(", "));
            String sum = IntStream.range(0, count).mapToObj(i -> "a" + i).collect(Collectors.joining(" + "));
            String args = "undefined, ".repeat(count - 1);
            int expectedSum = IntStream.range(0, count - 1).sum() + 1000;
            Assertions.assertThat(run(jdkVersion, "$", """
                    function g(%s): int {
                      return %s
                    }
                    export function f(): int {
                      return g(%s1000)
                    }""".formatted(params, sum, args))).as("function with %s parameters", count).isEqualTo(expectedSum);
            Assertions.assertThat(run(jdkVersion, "$", """
                    class A {
                      constructor(%s) {
                        this.sum = %s
                      }
                      sum: int
                      m(%s): int {
                        return %s
                      }
                    }
                    class B extends A {
                      m(): int {
                        return -1
                      }
                      n(): int {
                        return super.m(%s1000)
                      }
                    }
                    export function f(): int {
                      return new A(%s1000).sum - new B().n()
                    }""".formatted(params, sum, params, sum, args, args))).as("class with %s parameters", count).isEqualTo(0);
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultValuesThroughFunctionValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number = 1): number {
                  return x*2
                }
                export function f(): Object {
                  const h: (x?: number) => number = g;
                  const o: {n?: number} = {};
                  return [h(), h(o.n), h(3), [1, 2].map(g).join()]
                }""")).hasToString("[2.0, 2.0, 6.0, 2,4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number = 1, y: string = "y"): string {
                  return x+y
                }
                export function f(): Object {
                  const h: (x?: number, y?: string) => string = g;
                  const o: {n?: number, s?: string} = {};
                  return [h(), h(o.n, "q"), h(3), h(3, o.s)]
                }""")).hasToString("[1y, 1q, 3y, 3y]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static s(x: number = 1): number {
                    return x
                  }
                  i(x: number = 2): number {
                    return x
                  }
                }
                export function f(): Object {
                  const h: (x?: number) => number = A.s;
                  const o: {n?: number} = {};
                  const a = new A();
                  const k: (x?: number) => number = x => a.i(x);
                  return [h(), h(o.n), h(3), k(), k(5)]
                }""")).hasToString("[1.0, 1.0, 3.0, 2.0, 5.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Cb = (e?: number) => number;
                const h: Cb = (e = 5) => e*2;
                export function f(): Object {
                  const c: Cb = (e: number = 1) => e;
                  const o: {n?: number} = {};
                  return [h(), h(1), h(o.n), c(), c(o.n)]
                }""")).hasToString("[10.0, 2.0, 10.0, 1.0, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function r(d: number, x?: string): string {
                  return d === 0?""+(x ?? "-"): r(d-1, x)
                }
                function s(n: number = 3, acc: string = ""): string {
                  return n <= 0?acc: s(n-1, acc+n)
                }
                export function f(): Object {
                  return [r(2), r(2, "q"), s(), s(2, "z")]
                }""")).hasToString("[-, q, 321, z21]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultValuesWithUndefinedVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function pad(s: string, n: number = 4, c: string = "0"): string {
                  return s.padStart(n, c)
                }
                export function f(): Object {
                  const c: {w?: number, c?: string} = {c: "*"};
                  return [pad("7", c.w, c.c)]
                }""")).hasToString("[***7]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function pad(s: string, n: number = 4, c: string = "0"): string {
                  return s.padStart(n, c)
                }
                export function f(): Object {
                  const c: {w?: number, c?: string} = {c: "*"};
                  return [pad("7", c.w)]
                }""")).hasToString("[0007]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function pad(s: string, n: number = 4, c: string = "0"): string {
                  return s.padStart(n, c)
                }
                export function f(): Object {
                  const c: {w?: number, c?: string} = {c: "*"};
                  return [["1", "22"].map(x => pad(x, c.w)).join()]
                }""")).hasToString("[0001,0022]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  constructor(public a: number = 1, public b: string = "b", public c: boolean = true) {}
                  m(x: number = 5, y: string = "y", z: number = 9): string {
                    return ""+x+y+z
                  }
                }
                class B extends A {
                  m(x: number = 6, y: string = "Y", z: number = 8): string {
                    return "B"+super.m(x, y)+super.m()
                  }
                }
                export function f(): Object {
                  const o: {n?: number, s?: string} = {};
                  const a = new A(o.n);
                  const b = new A(o.n, o.s);
                  const c: A = new B();
                  return [a.a, a.b, a.c, b.b, a.m(o.n), a.m(o.n, o.s), c.m(o.n), c.m(3, o.s)]
                }""")).hasToString("[1.0, b, true, b, 5y9, 5y9, B6Y95y9, B3Y95y9]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(a: number, b: number = 7): string {
                  return a+"/"+b
                }
                class A {
                  static s(x: string = "d"): string {
                    return x
                  }
                  private p(x: number = 3): number {
                    return x
                  }
                  q(x?: number): number {
                    return this.p(x)
                  }
                  constructor(public z: string = "z") {}
                }
                export function f(): Object {
                  const o: {n?: number, s?: string} = {};
                  const e: {n?: number, s?: string} = {n: 1, s: "s"};
                  return [g(1, o.n), g(1, e.n), A.s(o.s), A.s(e.s), new A(o.s).z, new A(e.s).z, new A().q(), new A().q(5)]
                }""")).hasToString("[1/7, 1/1, d, s, z, s, 3.0, 5.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: string|null = "d"): string {
                  return ""+s
                }
                export function f(): Object {
                  const n: string|null = null;
                  return [g(n), g(), g("x")]
                }""")).hasToString("[null, d, x]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class B {
                  h(a: number = 1, b: string = "b"): string {
                    return a+b
                  }
                }
                class C extends B {
                  h(a: number = 5, b: string = "c"): string {
                    return "C"+super.h(a, b)
                  }
                }
                export function f(): Object {
                  const o: {a?: number, b?: string} = {};
                  const c: B = new C();
                  return [c.h(o.a, o.b), c.h(2, o.b), c.h(o.a, "q")]
                }""")).hasToString("[C5c, C2c, C5q]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Lvl {
                  lvl?: number
                }
                function lg(m: string, {lvl = 1}: Lvl = {}, ...r: Array<string>): string {
                  return m+lvl+r.join("")
                }
                export function f(): Object {
                  const c: {o?: Lvl} = {};
                  return lg("a", c.o)+lg("b", {lvl: 3}, "x", "y")
                }""")).isEqualTo("a1b3xy");
        Assertions.assertThat(run(jdkVersion, "$", """
                function pad(s: string, n: number = 4, c: string = "0"): string {
                  return s.padStart(n, c)
                }
                export function f(): Object {
                  const c: {w?: number, c?: string} = {c: "*"};
                  return [pad("7", c.w, c.c), pad("7"), pad("7", 2), ["1", "22"].map(x => pad(x, c.w)).join()]
                }""")).hasToString("[***7, 0007, 07, 0001,0022]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDefaultsAfterDestructuring(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function area({ w, h }: { w: double; h: double }, scale = w): double {
                  return w * h * scale;
                }
                function f() {
                  return area({ w: 2, h: 3 });
                }""")).isEqualTo(12.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                const total = ([a, b]: Array<int>, sum = a + b): int => sum;
                function f() {
                  return total([1, 2]);
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box {
                  constructor({ w }: { w: int }, readonly half = w / 2.0) {}
                }
                function f() {
                  return new Box({ w: 5 }).half;
                }""")).isEqualTo(2.5D);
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
    public void testDestructuringOnceWithDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                let calls = 0;
                function next() {
                  return ++calls;
                }
                function g({ x = next() }: { x?: int }, y = x) {
                  return [x, y, calls];
                }
                function f() {
                  return g({});
                }""")).isEqualTo(List.of(1, 1, 1));
        Assertions.assertThat(run(jdkVersion, "$", """
                let calls = 0;
                function next() {
                  return ++calls;
                }
                class A {
                  v: int;
                  constructor({ x = next() }: { x?: int }, public y = x) {
                    this.v = x;
                  }
                }
                function f() {
                  const a = new A({});
                  return [a.v, a.y, calls];
                }""")).isEqualTo(List.of(1, 1, 1));
        Assertions.assertThat(run(jdkVersion, "$", """
                let calls = 0;
                function next() {
                  return ++calls;
                }
                function g([x = next()]: Array<int>, y = x) {
                  return [x, y, calls];
                }
                function f() {
                  return g([]);
                }""")).isEqualTo(List.of(1, 1, 1));
        Assertions.assertThat(run(jdkVersion, "$", """
                function g({ x }: { x: int }, y = ++x, z = x) {
                  return [x, y, z];
                }
                function f() {
                  return g({ x: 1 });
                }""")).isEqualTo(List.of(2, 2, 2));
        Assertions.assertThat(run(jdkVersion, "$", """
                let calls = 0;
                function next() {
                  return ++calls;
                }
                function g({ x = next() }: { x?: int } = {}) {
                  return [x, calls];
                }
                function f() {
                  return g();
                }""")).isEqualTo(List.of(1, 1));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDynamicFunctionWrites(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Field {
                  format: (n: number) => number = (n) => n;
                }
                function f() {
                  const x = new Field();
                  const a: any = x;
                  a.format = (n) => n * 2;
                  return x.format(2.5);
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Field {
                  add: (a: number) => (b: number) => number = (a) => (b) => a + b;
                }
                function f() {
                  const x = new Field();
                  const a: any = x;
                  a.add = (p: any) => (q: any) => p * q;
                  return x.add(2)(3);
                }""")).isEqualTo(6.0D);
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
    public void testFixedParametersForRestSignatures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const g: (...xs: Array<number>) => number = (a, b) => a / b;
                  return g(5, 2);
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(a: number, b: number) {
                  return a + b;
                }
                function f() {
                  const g: (...xs: Array<number>) => number = add;
                  return g(1, 2.5);
                }""")).isEqualTo(3.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionConstantsWithRestTargets(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const subtract = (a: int, b: int) => a - b;
                function call(callback: (...values: Array<int>) => int): int {
                  return callback(5, 3);
                }
                function f() {
                  return call(subtract);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Handler = (...values: Array<any>) => any;
                const shout = (text: String) => text + "!";
                function emit(handler: Handler) {
                  return handler("a");
                }
                function f() {
                  return emit(shout);
                }""")).isEqualTo("a!");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Operation = { run: (...values: Array<int>) => int };
                function f() {
                  const add = (a: int, b: int) => a + b;
                  const operation: Operation = { run: add };
                  return operation.run(1, 2);
                }""")).isEqualTo(3);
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
    public void testFunctionTypeQueries(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function add(a: number, b: number) {
                  return a + b;
                }
                function f() {
                  const mul: typeof add = (x, y) => x * y;
                  return mul(2.5, 2);
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Calc {
                  half(x: number) {
                    return x / 2;
                  }
                }
                type Op = Calc["half"];
                function f() {
                  const g: Op = (x) => x * 2;
                  return g(2.5);
                }""")).isEqualTo(5.0D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionValuesAsTypeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function log<T>(callback: T, names: Array<String>, name: String): T {
                  names.push(name);
                  return callback;
                }
                function f() {
                  const names: Array<String> = [];
                  const inc = log((n: int) => n + 1, names, "inc");
                  return [inc(1), names];
                }""")).hasToString("[2, [inc]]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function pair<A, B>(a: A, b: B): [A, B] {
                  return [a, b];
                }
                function f() {
                  const [value, twice] = pair(4, (n: int) => n * 2);
                  return twice(value);
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T> {
                  constructor(readonly value: T) {}
                }
                function shout(text: String) {
                  return text.toUpperCase();
                }
                function f() {
                  return new Box(shout).value("a");
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function orElse<T>(value: T | null, other: T): T {
                  return value ?? other;
                }
                function f() {
                  return orElse(null, (n: int) => n + 1)(1);
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFunctionsBesideNullOnlyResults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const NOTHING = () => null;
                function f() {
                  const isCached: boolean = false;
                  const load = isCached ? NOTHING : () => "text";
                  return load()?.length;
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                const NOTHING = () => null;
                function find(name: String) {
                  return name === "a" ? () => "A" : NOTHING;
                }
                function f() {
                  return [find("a")()?.length, find("b")()];
                }""")).hasToString("[1, null]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const none = () => null;
                  const readers = [none, () => "text"];
                  return readers.map((read) => read()?.length);
                }""")).hasToString("[null, 4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const isFixed: boolean = true;
                  const none = () => undefined;
                  const limit = isFixed ? () => 5 : none;
                  return limit()! + 1;
                }""")).isEqualTo(6);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericRestCallbacks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const pipe = <T>(x: T, ...hs: Array<(v: T) => T>): T => hs.reduce((a, h) => h(a), x);
                function f() {
                  return pipe("a", (s) => s + "b", (s) => s.toUpperCase());
                }""")).isEqualTo("AB");
        Assertions.assertThat(run(jdkVersion, "$", """
                const chain = <T>(...hs: Array<(v: T) => T>) => (x: T): T => hs.reduce((a, h) => h(a), x);
                function f() {
                  return chain<String>((s) => s + "b", (s) => s.toUpperCase())("a");
                }""")).isEqualTo("AB");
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
    public void testIncompatibleDefaultParameterReferences(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function twice(n: int = 2): int {
                  return n * 2;
                }
                function f() {
                  const h: (s: String) => int = twice;
                  return h("9");
                }""",
                "No overload of twice can be used");
        assertNotCompilable(jdkVersion, """
                function label(s: String = "none"): String {
                  return `<${s}>`;
                }
                interface Format {
                  show(n: int): String;
                }
                function f() {
                  const x: Format = { show: label };
                  return x.show(5);
                }""",
                "No overload of label can be used");
        assertNotCompilable(jdkVersion, """
                function half(n = 2) {
                  return `${n}`;
                }
                function f() {
                  const h: (n: double) => String = half;
                  return h(7.5);
                }""",
                "No overload of half can be used");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredClosureResultAfterLoop(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function count(value: int | String) {
                  while (typeof value === "string") value = value.length;
                  const twice = () => value * 2;
                  return twice();
                }
                function f() {
                  return count("abc");
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Parser {
                  depth(value: Array<int> | int) {
                    while (Array.isArray(value)) value = value[0];
                    return (() => value + 1)();
                  }
                }
                function f() {
                  return new Parser().depth([4]);
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInferredDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function greet(name = "World") {
                  return "Hello " + name.toUpperCase();
                }
                function f() {
                  return greet();
                }""")).isEqualTo("Hello WORLD");
        Assertions.assertThat(run(jdkVersion, "$", """
                function scale(a: number, b = a * 2) {
                  return b / 2;
                }
                function f() {
                  return [scale(1), scale(1, 5)];
                }""")).hasToString("[1.0, 2.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class User {
                  constructor(public name = "anon", private age = 1) {}
                  hi() {
                    return this.name.toUpperCase() + this.age;
                  }
                }
                function f() {
                  return new User("bob", 2).hi();
                }""")).isEqualTo("BOB2");
        Assertions.assertThat(run(jdkVersion, "$", """
                function apply(x: number, g = (n: number) => n * 2) {
                  return g(x);
                }
                function f() {
                  return [apply(2.5), apply(1, (n) => n + 1)];
                }""")).hasToString("[5.0, 2.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Calc {
                  run(x: number, y?: number): number;
                }
                class Div implements Calc {
                  run(x: number, y = 2) {
                    return x / y;
                  }
                }
                function f() {
                  const c: Calc = new Div();
                  return c.run(5);
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let name = "z";
                  const upper = (x = name) => x.toUpperCase();
                  return upper();
                }""")).isEqualTo("Z");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testJavaArraysForTypeParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T>(l: T[]): T {
                  return l[0]
                }
                export function f(): number {
                  const l: number[] = [1.5, 2];
                  return first(l)
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function count<T>(l: T[]): int {
                  return l.length
                }
                export function f(): int {
                  const l: int[] = [1, 2];
                  return count(l)
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first<T>(l: T[]): T {
                  return l[0]
                }
                function cnt<T>(l: readonly T[]): number {
                  return l.length
                }
                export function f(): Object {
                  const a: number[] = [1.5, 2];
                  const b: string[] = ["q"];
                  const c: boolean[] = [true];
                  return [first(a)/3, first(b).toUpperCase(), cnt(c), first(c)]
                }""")).hasToString("[0.5, Q, 1.0, true]");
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
    public void testMissingRestArgumentsAndNullableDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function get(a: string | null = "a") {
                  return "" + a;
                }
                function f() {
                  const g: (...a: Array<string | null>) => string = get;
                  return [g(), g(null), g("b")];
                }""")).isEqualTo(List.of("a", "null", "b"));
        Assertions.assertThat(run(jdkVersion, "$", """
                function get(a: string | null = "a", b: string | null = "b") {
                  return "" + a + b;
                }
                function f() {
                  const g: (...a: Array<string | null>) => string = get;
                  return [g(), g("c"), g(null), g(null, "c")];
                }""")).hasToString("[ab, cb, nullb, nullc]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const get = (a: string | null = "a", b: string | null = "b") => "" + a + b;
                function f() {
                  const g: (...a: Array<string | null>) => string = get;
                  return [g(), g("c"), g(null), g(null, "c")];
                }""")).hasToString("[ab, cb, nullb, nullc]");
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
    public void testNarrowCallbackParameters(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function twice(n: int): int {
                  return n * 2;
                }
                function f() {
                  const l: Array<double> = [1.5, 2.5];
                  return l.map(twice);
                }""",
                "The callback parameter of type int cannot accept Double");
        assertNotCompilable(jdkVersion, """
                function f() {
                  const l: Array<double> = [1.5, 2.5];
                  let sum: double = 0;
                  l.forEach((n: int) => {
                    sum += n;
                  });
                  return sum;
                }""",
                "The callback parameter of type int cannot accept Double");
        assertNotCompilable(jdkVersion, """
                function f() {
                  const h: (n: double) => double = (n: int) => n * 2;
                  return h(1.5);
                }""",
                "The callback parameter of type int cannot accept double");
        assertNotCompilable(jdkVersion, """
                function twice(n: int): int {
                  return n * 2;
                }
                function f() {
                  const l: Array<String> = ["a"];
                  return l.map(twice);
                }""",
                "The callback parameter of type int cannot accept String");
        assertNotCompilable(jdkVersion, """
                function f() {
                  const twice = (n: int) => n * 2;
                  const values: Array<double> = [1.5];
                  return values.map(twice);
                }""", "The callback parameter of type int cannot accept Double");
        assertNotCompilable(jdkVersion, """
                function f() {
                  const twice: (...a: Array<double>) => int = (n: int) => n * 2;
                  return twice(1.5);
                }""", "The callback parameter of type int cannot accept double");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNestedFunctionDiagnostic(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                function f() {
                  function square(x: number) {
                    return x * x;
                  }
                  return square(3);
                }""",
                "Functions inside of functions are not supported. Use an arrow function");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNonNullFunctionExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return (() => 5)!();
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  return (function () {
                    return 5;
                  })!();
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNullableArgumentsThroughAny(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const x: any = (a: string | null = "d", b: number = 1) => (a ?? "N") + b;
                  const g = x as (a?: string | null, b?: number) => any;
                  return [g(), g(null)];
                }""")).hasToString("[d1, N1]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNullableFunctionResults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const ok = true as boolean;
                  const h = ok ? (x: int) => "a" : (x: int) => null;
                  return h(1)?.toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const hs = [(x: int) => "a", (x: int) => null];
                  return hs[0](1)?.toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const ok = true as boolean;
                  const h = ok ? (x: int) => { return "a"; } : (x: int) => { return null; };
                  return h(1)?.toUpperCase();
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumericParameterDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(n = 2) { return n / 2; }
                function f() { return half(5); }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box { constructor(public n = 2) {} }
                function f() { return new Box(5).n / 2; }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(n = 2.0) { return n / 2; }
                function f() { return half(5); }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(n: number = 2) { return n / 2; }
                function f() { return half(5); }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const half: (n?: number) => number = (n = 2) => n / 2;
                  return half(5);
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Calc { run(x: number, y?: number): number; }
                class Div implements Calc {
                  run(x: number, y = 2) { return x / y; }
                }
                function f() {
                  const c: Calc = new Div();
                  return c.run(6.25, 2.5);
                }""")).isEqualTo(2.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOmissionBeyondFirstWord(JdkVersion jdkVersion) throws Exception {
        for (int count = 31; count <= 33; ++count) {
            var parameters = IntStream.range(0, count).mapToObj(i -> "a" + i + ": int, ").collect(Collectors.joining());
            Assertions.assertThat(run(jdkVersion, "$", """
                    function fn(%sx: string | null = "a") {
                      return x;
                    }
                    function f() {
                      let g = fn;
                      return g(%s);
                    }""".formatted(parameters, "0, ".repeat(count)))).isEqualTo("a");
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOmittedArgumentsAndNull(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  m(x?: string | null): string;
                }
                class C {
                  m(x: string | null = "a") {
                    return x ?? "null";
                  }
                }
                function f() {
                  let c: I = new C();
                  return c.m(null);
                }""")).isEqualTo("null");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null = "a") {
                  return x ?? "null";
                }
                function f() {
                  let h: (x?: string | null) => string = g;
                  return h();
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null = "a") {
                  return x ?? "null";
                }
                function f() {
                  let h: (x?: string | null) => string = g;
                  return h(undefined);
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number = 5, y: string = "d") {
                  return x + y;
                }
                function f() {
                  const h = g;
                  let k: (x?: number, y?: string) => string = g;
                  let o: { x?: number } = {};
                  return [h(), h(1), h(undefined, "z"), h(o.x), k(), k(2), k(undefined, "q")].join();
                }""")).isEqualTo("5d,1d,5z,5d,5d,2d,5q");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null = "a", y: number | null = 3) {
                  return (x ?? "null") + (y ?? "nn");
                }
                function f() {
                  const h = g;
                  let k: (x?: string | null, y?: number | null) => string = g;
                  return [
                    g(),
                    g(null),
                    g(null, null),
                    g(undefined, null),
                    h(),
                    h(null),
                    h(undefined, null),
                    h(null, undefined),
                    k(),
                    k(null),
                    k("x", null),
                  ].join();
                }""")).isEqualTo("a3,null3,nullnn,ann,a3,null3,ann,null3,a3,null3,xnn");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let h = (x: string | null = "a") => x ?? "null";
                  let k: (x?: string | null) => string = h;
                  let l: Array<(x?: string | null) => string> = [h];
                  return [h(), h(null), h(undefined), h("z"), k(), k(null), l[0](), l[0](null)].join();
                }""")).isEqualTo("a,null,a,z,a,null,a,null");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int = 5, ...xs: number[]) {
                  return x + xs.length;
                }
                class A {
                  static m(a: string, b: number = 2) {
                    return a + b;
                  }
                }
                function f() {
                  let h = g;
                  let k = A.m;
                  return [h(), h(1), h(undefined, 1, 2), h(2, 1), k("x"), k("y", 7)].join();
                }""")).isEqualTo("5,1,7,3,x2,y7");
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
    public void testOptionalOverloadByConstantKey(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Parser {
                  parse(value: int): int;
                  parse(value: String): String;
                  parse(value: any): any {
                    return value;
                  }
                }
                function f() {
                  const parser = new Parser();
                  return parser["parse"]?.(1) + 1;
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalParametersForwardedToRest(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  g(b?: any): any;
                }
                class C implements I {
                  g(...b: Array<any>) {
                    return b.length;
                  }
                }
                function f() {
                  const i: I = new C();
                  return [i.g(), i.g(1)];
                }""")).hasToString("[0, 1]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadArgumentShapes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Square = { side: double };
                type Rectangle = { width: double; height: double };
                function area(shape: Square): double;
                function area(shape: Rectangle): String;
                function area(shape: any): any {
                  return shape.side !== undefined ? shape.side * shape.side : "r" + shape.width * shape.height;
                }
                function f() {
                  const r: Rectangle = { width: 2, height: 3 };
                  return area(r);
                }""")).isEqualTo("r6");
        Assertions.assertThat(run(jdkVersion, "$", """
                function format(value: int | boolean): int;
                function format(value: String): String;
                function format(value: any): any {
                  return typeof value === "string" ? value.trim() : 1;
                }
                function f() {
                  return [format(true), format(" a ")];
                }""")).hasToString("[1, a]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function first(list: Array<int>): int;
                function first(list: Array<String>): String;
                function first(list: any): any {
                  return list[0];
                }
                function f() {
                  return [first([1, 2]) + 1, first(["a"]).toUpperCase()];
                }""")).hasToString("[2, A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Change = { type: "add"; count: int } | { type: "name"; text: String };
                function read(event: { type: "add"; count: int }): int;
                function read(event: { type: "name"; text: String }): String;
                function read(event: any): any {
                  return event.type === "add" ? event.count : event.text;
                }
                function f() {
                  return [read({ type: "add", count: 1 }) + 1, read({ type: "name", text: "a" }).toUpperCase()];
                }""")).hasToString("[2, A]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function parse(value: int): int;
                function parse(value: String): String;
                function parse(value: any): any {
                  return value;
                }
                function f() {
                  const data: any = JSON.parse('{"value":"a"}');
                  return `${parse(data.value)}`;
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                function size(value: null): String;
                function size(value: String): int;
                function size(value: any): any {
                  return value === null ? "none" : (value as String).length;
                }
                function f() {
                  return [size(null).length, size("abc") + 1];
                }""")).hasToString("[4, 4]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function tag(x: object): int;
                function tag(x: String): String;
                function tag(x: any): any { return typeof x === "string" ? x : 1; }
                function f() { return tag("a").toUpperCase(); }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function tag(x: String): int;
                function tag(x: null): String;
                function tag(x: any): any { return x == null ? "a" : 1; }
                function f() { return tag(null).toUpperCase(); }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadArgumentTypesBeforeErasure(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Square = { side: int };
                function area(shape: Square): int;
                function area(shape: String): String;
                function area(shape: any): any {
                  return typeof shape === "string" ? shape : shape.side * shape.side;
                }
                function f() {
                  return area("circle").toUpperCase();
                }""")).isEqualTo("CIRCLE");
        Assertions.assertThat(run(jdkVersion, "$", """
                function show(value: int | String): int;
                function show(value: boolean): String;
                function show(value: any): any {
                  return typeof value === "boolean" ? "b" : 1;
                }
                function test(value: int | String): int {
                  return show(value) + 1;
                }
                function f() {
                  return [test(1), test("a")];
                }""")).hasToString("[2, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Circle = { kind: "circle"; radius: int };
                type Box = { kind: "box"; width: int };
                function measure(value: String): String;
                function measure(value: Circle | Box): int;
                function measure(value: any): any {
                  return typeof value === "string" ? value : value.kind === "circle" ? value.radius : value.width;
                }
                function size(shape: Circle | Box): int {
                  return measure(shape) + 1;
                }
                function f() {
                  return [size({ kind: "circle", radius: 1 }), size({ kind: "box", width: 2 })];
                }""")).hasToString("[2, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Name = String | null;
                function show(value: int): int;
                function show(value: Name): String;
                function show(value: any): any {
                  return value === null ? "none" : value;
                }
                function f() {
                  return show(null).toUpperCase();
                }""")).isEqualTo("NONE");
        Assertions.assertThat(run(jdkVersion, "$", """
                function join(list: Array<String>): String;
                function join(list: Array<int>): int;
                function join(list: any): any {
                  return typeof list[0] === "string" ? "text" : list.length;
                }
                function f() {
                  const sizes = [1, 2];
                  return join(sizes) + 1;
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function first(map: Record<String, String>): String;
                function first(map: Record<String, int>): int;
                function first(map: any): any {
                  return map["a"];
                }
                function f() {
                  const sizes: Record<String, int> = { a: 5 };
                  return first(sizes) + 1;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function read(value: int): int;
                function read(value: String): String;
                function read(value: any): any {
                  return value;
                }
                function same<T>(value: T): T {
                  return value;
                }
                function f() {
                  const json: any = JSON.parse('{"name":"a"}');
                  return read(same(json.name));
                }""")).isEqualTo("a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadResultsAtCallSites(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function parse(value: int): int;
                function parse(value: String): String;
                function parse(value: any): any {
                  return value;
                }
                function f() {
                  return parse?.("a").toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(value: int): double;
                function half(value: String): String;
                function half(value: any): any {
                  return typeof value === "string" ? value : (value as int) / 2.0;
                }
                function f() {
                  return half?.(5) * 2;
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class TextReader {
                  read(value: int): int;
                  read(value: String): String;
                  read(value: any): any {
                    return value;
                  }
                }
                class Upper extends TextReader {
                  text(): String {
                    return super.read("a").toUpperCase();
                  }
                }
                function f() {
                  return new Upper().text();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function sql(parts: TemplateStringsArray, value: int): int;
                function sql(parts: TemplateStringsArray, value: String): String;
                function sql(parts: TemplateStringsArray, value: any): any {
                  return value;
                }
                function f() {
                  return sql`name = ${"a"}`.toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                const log: Array<Object> = [];
                function send(message: int): any;
                function send(message: String): any;
                function send(message: any): void {
                  log.push(message);
                }
                function f() {
                  send(5);
                  send("a");
                  return log;
                }""")).hasToString("[5, a]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithCallbackAndUnknownResults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function on(callback: (id: int) => int): int;
                function on(callback: (text: String) => String): String;
                function on(callback: (value: any) => any): any {
                  return callback("b");
                }
                function f() {
                  return on((text: String) => text.toUpperCase());
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Cell {
                  value: any;
                }
                function read(cell: { value: int }): int;
                function read(cell: { value: String }): String;
                function read(cell: any): any {
                  return cell.value;
                }
                function f() {
                  const cell: Cell = { value: "b" };
                  return read(cell);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function call(callback: () => int): int;
                function call(callback: () => String): String;
                function call(callback: () => any): any {
                  return callback();
                }
                function f() {
                  const value: any = "b";
                  return call(() => value);
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithDisjointOptionalMembers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v?: int }): int;
                function g(x: { w: string }): string;
                function g(x: any): any {
                  return "w" in x ? "b" : 1;
                }
                function f() {
                  return g({ w: "v" }).toUpperCase();
                }""")).isEqualTo("B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithInferredCallbackResults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: () => int): int;
                function g(x: () => string): string;
                function g(x: () => any): any {
                  return x();
                }
                function f() {
                  return g((): string => "b");
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: () => int): int;
                function g(x: () => string): string;
                function g(x: () => any): any {
                  return x();
                }
                function f() {
                  return g(() => "b").toUpperCase();
                }""")).isEqualTo("B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithInheritedArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T> {
                  constructor(public value: T) {}
                }
                class S extends B<string> {}
                function g(x: B<int>): int;
                function g(x: B<string>): string;
                function g(x: any): any {
                  return x.value;
                }
                function f() {
                  return g(new S("b"));
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T> {
                  constructor(public value: T) {}
                }
                class S extends B<string> {}
                function g(x: B<int>): int;
                function g(x: B<string>): string;
                function g(x: any): any {
                  return x.value;
                }
                function f() {
                  return g(new S("b")).toUpperCase();
                }""")).isEqualTo("B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithNestedInterfaceTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                }
                interface Order {
                  total: int;
                }
                function first(users: Array<User>): String;
                function first(orders: Array<Order>): int;
                function first(list: any): any {
                  return list[0].name ?? list[0].total;
                }
                function f() {
                  const orders: Array<Order> = [{ total: 5 }];
                  return first(orders) + 1;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                }
                interface Order {
                  total: int;
                }
                function read(source: { value: User }): String;
                function read(source: { value: Order }): int;
                function read(source: any): any {
                  return source.value.name ?? source.value.total;
                }
                function f() {
                  const source: { value: Order } = { value: { total: 5 } };
                  return read(source) + 1;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Point {
                  x: int;
                }
                function show(point: Point): int;
                function show(values: Record<string, int>): String;
                function show(value: any): any {
                  return "values";
                }
                function f() {
                  const values: Record<string, int> = { x: 1 };
                  return show(values).toUpperCase();
                }""")).isEqualTo("VALUES");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Box<T = String> {
                  size = 1;
                }
                class Bag<T = String> {
                  count = 2;
                }
                function read(text: String): String;
                function read(value: Box | Bag): int;
                function read(value: any): any {
                  return typeof value === "string" ? value : 5;
                }
                function f() {
                  const box: Box | Bag = new Box();
                  return read(box) + 1;
                }""")).isEqualTo(6);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithNestedUnknowns(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v: int }): int;
                function g(x: { v: string }): string;
                function g(x: any): any {
                  return x.v;
                }
                function f() {
                  const b: { v: any } = { v: "b" };
                  return g(b);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: Array<int>): int;
                function g(x: Array<string>): string;
                function g(x: any): any {
                  return x[0];
                }
                function f() {
                  const b: Array<any> = ["b"];
                  return g(b);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: Record<string, int>): int;
                function g(x: Record<string, string>): string;
                function g(x: any): any {
                  return x.a;
                }
                function f() {
                  const b: Record<string, any> = { a: "b" };
                  return g(b);
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithNullableStrings(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string): int;
                function g(x: string | null): int | string;
                function g(x: any): any {
                  return x === null ? "b" : 1;
                }
                function use(x: string | null) {
                  return g(x);
                }
                function f() {
                  return use(null);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string): int;
                function g(x: string | null): int | string;
                function g(x: any): any {
                  return x === null ? "b" : 1;
                }
                function f() {
                  const a: string | null = null;
                  return g(a);
                }""")).isEqualTo("b");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithOptionalMembersAndNullableNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Size {
                  width: int;
                  height?: int;
                }
                interface Line {
                  width: int;
                }
                function draw(size: Size): int;
                function draw(line: Line): String;
                function draw(value: any): any {
                  return "line";
                }
                function f() {
                  const line: Line = { width: 1 };
                  return draw(line).toUpperCase();
                }""")).isEqualTo("LINE");
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(value: double): double;
                function half(value: int | null): String;
                function half(value: any): any {
                  return "none";
                }
                function f() {
                  const list: Array<int | null> = [null];
                  return half(list[0]).toUpperCase();
                }""")).isEqualTo("NONE");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithRecordKeys(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: Record<number, string>): int;
                function g(x: Record<string, string>): string;
                function g(x: any): any {
                  return "k" in x ? "b" : 1;
                }
                function f() {
                  const b: Record<string, string> = { k: "b" };
                  return g(b);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: Record<number, string>): int;
                function g(x: Record<string, string>): string;
                function g(x: any): any {
                  return "k" in x ? "b" : 1;
                }
                function f() {
                  const b: Record<string, string> = { k: "b" };
                  return g(b).toUpperCase();
                }""")).isEqualTo("B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithStructuralRestElements(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(...x: Array<{ a: int }>): int;
                function g(...x: Array<{ b: string }>): string;
                function g(...x: Array<any>): any {
                  return x[0].b ?? 1;
                }
                function f() {
                  return g({ b: "k" });
                }""")).isEqualTo("k");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(...x: Array<{ a: int }>): int;
                function g(...x: Array<{ b: string }>): string;
                function g(...x: Array<any>): any {
                  return x[0].b ?? 1;
                }
                function f() {
                  return g({ b: "k" }, { b: "l" });
                }""")).isEqualTo("k");
        assertNotCompilable(jdkVersion, """
                function g(...x: Array<{ a: int }>): int;
                function g(...x: Array<{ b: string }>): string;
                function g(...x: Array<any>): any {
                  return x[0].b ?? 1;
                }
                function f() {
                  return g({ z: true });
                }""",
                "No overload of g accepts these arguments");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithTupleLengths(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: [int, int]): int;
                function g(x: Array<int>): int | string;
                function g(x: any): any {
                  return x.length === 2 ? 1 : "b";
                }
                function f() {
                  const b: Array<int> = [1, 2, 3];
                  return g(b);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: [int, int]): int;
                function g(x: Array<int>): int | string;
                function g(x: any): any {
                  return x.length === 2 ? 1 : "b";
                }
                function f() {
                  const b: Array<int> = [1, 2, 3];
                  const result = g(b);
                  return typeof result === "string" ? result.toUpperCase() : "other";
                }""")).isEqualTo("B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOverloadsWithTypedDiscriminants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { kind: "a" }): int;
                function g(x: { kind: "b" }): string;
                function g(x: any): any {
                  return x.kind === "a" ? 1 : "b";
                }
                function f() {
                  const b: { kind: "b" } = { kind: "b" };
                  return g(b);
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { kind: "a" }): int;
                function g(x: { kind: "b" }): string;
                function g(x: any): any {
                  return x.kind === "a" ? 1 : "b";
                }
                function f() {
                  const b: { kind: "b" } = { kind: "b" };
                  return g(b).toUpperCase();
                }""")).isEqualTo("B");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testParameterQueriesInArrows(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const join = (first: String, second: typeof first) => first + second.toUpperCase();
                function f() {
                  return join("a", "b");
                }""")).isEqualTo("aB");
        Assertions.assertThat(run(jdkVersion, "$", """
                const read = (options: { size: int; name: String }, key: keyof typeof options): any => options[key];
                function f() {
                  return [read({ size: 1, name: "q" }, "name"), read({ size: 1, name: "q" }, "size")];
                }""")).isEqualTo(List.of("q", 1));
        Assertions.assertThat(run(jdkVersion, "$", """
                class Merge {
                  readonly run = (left: Array<String>, right: typeof left): int => left.length + right.length;
                }
                function f() {
                  return new Merge().run(["a"], ["b", "c"]);
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                const join: (a: String, b: String) => String = (a, b: typeof a) => a.toUpperCase() + b.toUpperCase();
                function f() { return join("a", "b"); }""")).isEqualTo("AB");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testParameterQueriesInSignatures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string, y: typeof x = x) {
                  return y.toUpperCase();
                }
                function f() {
                  return g("a");
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  constructor(public x: string, public y: typeof x = x) {}
                }
                function f() {
                  return new A("a").y.toUpperCase();
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: { v: string }, y: typeof x.v = x.v) {
                  return y.toUpperCase();
                }
                function f() {
                  return g({ v: "a" });
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string, y: typeof x) {
                  return y.toUpperCase();
                }
                function f() {
                  return g("a", "b");
                }""")).isEqualTo("B");
        Assertions.assertThat(run(jdkVersion, "$", """
                let x: string = "z";
                function g(x: int, y: typeof x = x) {
                  return y + 1;
                }
                function f() {
                  return g(2);
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPartialReferencesWithSeveralDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function label(name: String = "x", size: int = 1): String {
                  return name + size;
                }
                function f() {
                  const show: (name?: String) => String = label;
                  return [show(), show("y"), label()];
                }""")).isEqualTo(List.of("x1", "y1", "x1"));
        Assertions.assertThat(run(jdkVersion, "$", """
                function sum(first: int = 5, second: int = 1): int {
                  return first + second;
                }
                function apply(add: (value?: int) => int): Array<int> {
                  return [add(), add(2)];
                }
                function f() {
                  return apply(sum);
                }""")).isEqualTo(List.of(6, 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                function area({ width }: { width: int } = { width: 2 }, height: int = 3): int {
                  return width * height;
                }
                function f() {
                  const measure: (size?: { width: int }) => int = area;
                  return [measure(), measure({ width: 4 })];
                }""")).isEqualTo(List.of(6, 12));
        Assertions.assertThat(run(jdkVersion, "$", """
                class Text {
                  static pad(text: String = "-", count: int = 2): String {
                    let result = "";
                    for (let i = 0; i < count; i++) result += text;
                    return result;
                  }
                }
                function f() {
                  const line: (text?: String) => String = Text.pad;
                  return [line(), line("=")];
                }""")).isEqualTo(List.of("--", "=="));
        Assertions.assertThat(run(jdkVersion, "$", """
                function label(name: String | null = "x", n: int = 2): String { return name + n; }
                function f() {
                  const show: (name?: String | null) => String = label;
                  return [show(), show(null)];
                }""")).isEqualTo(List.of("x2", "null2"));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPatternDefaultType(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function half({ size = 1.5 } = {}) {
                  return size / 2;
                }
                function f() {
                  return [half(), half({ size: 5 })];
                }""")).hasToString("[0.75, 2.5]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReceiverBeforeArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int): int;
                }
                class C {
                  get m(): (x: int) => int {
                    n = n * 10 + 1;
                    return (x: int) => x;
                  }
                }
                let n = 0;
                function arg() {
                  n = n * 10 + 2;
                  return 5;
                }
                function f() {
                  let p: P = new C();
                  let y = p.m(arg());
                  return n;
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x: int): int;
                }
                function f() {
                  let o: any = { m: (x: int) => 1 };
                  let p: P = o;
                  let arg = () => {
                    o.m = (x: int) => 2;
                    return 5;
                  };
                  return p.m(arg());
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x = 1;
                  m(x: int) {
                    return x;
                  }
                  get() {
                    return this;
                  }
                }
                function f() {
                  let i = 0;
                  let o: C | null = null;
                  try {
                    o.m(i++);
                  } catch (e) {}
                  return i;
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                class C {
                  x = 1;
                  m(x: int) {
                    return x;
                  }
                  get() {
                    return this;
                  }
                }
                function f() {
                  let i = 0;
                  let o: C | null = null;
                  try {
                    o["m"]?.(i++);
                  } catch (e) {}
                  return i;
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(x: int): int;
                }
                function f() {
                  let i = 0;
                  let p: P = {};
                  try {
                    let y = p["m"]?.(i++);
                    return i;
                  } catch (e) {
                    return 100 + i;
                  }
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(x: int): int;
                }
                class C implements P {}
                function f() {
                  let i = 0;
                  let p: P = new C();
                  try {
                    let y = p["m"]?.(i++);
                    return i;
                  } catch (e) {
                    return 100 + i;
                  }
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(x: int): int;
                }
                function f() {
                  let i = 0;
                  let keys = ["m"];
                  let p: P = {};
                  p[keys[i++]]?.(i++);
                  p = null;
                  p?.[keys[i++]]?.(i++);
                  return i;
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m?(x: int): int;
                }
                function f() {
                  let i = 0;
                  let keys = ["m"];
                  let p: P = { m(x: int) { return x + 1; } };
                  let y = p[keys[i++]]?.(4);
                  return 10 * i + y;
                }""")).isEqualTo(15);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P { m?(x?: string | null): string; }
                function f() {
                  let key = "m";
                  let p: P = { m(x: string | null = "d") { return x; } };
                  return p[key]?.(undefined);
                }""")).isEqualTo("d");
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
    public void testRequiredParametersOfFunctionReferences(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number = 5) {
                  return x;
                }
                function f() {
                  const h = g;
                  return h();
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number = 5) {
                  return x;
                }
                function f() {
                  const h = g;
                  let o: { x?: number } = {};
                  return h(o.x);
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  static m(x: number = 5) {
                    return x;
                  }
                }
                function f() {
                  const h = A.m;
                  return h();
                }""")).isEqualTo(5.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: int = 5, ...xs: number[]) {
                  return x + xs.length;
                }
                function f() {
                  let h = g;
                  return h(undefined, 1, 2);
                }""")).isEqualTo(7);
        assertNotCompilable(jdkVersion, """
                function g(x: string) {
                  return x.toUpperCase();
                }
                function f() {
                  const h = g;
                  return h();
                }""", "Expected at least 1 arguments but got 0");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Fn = (a: number, b?: number) => number;
                function ap(g: Fn) {
                  return g(1) + g(1, 2);
                }
                function f() {
                  return ap((a, b) => a + (b ?? 10)) + ap((a, b = 100) => a + b) + ap((a) => a);
                }""")).isEqualTo(120.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const add = (a: number, b = a * 2) => a + b;
                  const g: (a: number, b?: number) => number = add;
                  let u: any = undefined;
                  return [add(1), add(1, 1), g(2), g(2, undefined), add(3, u)].join();
                }""")).isEqualTo("3,2,6,6,9");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRestFunctionsInRecords(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Operation = (...values: double[]) => double;
                const OPERATIONS: Record<String, Operation> = { neg: (a) => -a, mul: (a, b) => a * b };
                function f() {
                  return [OPERATIONS.neg(2), OPERATIONS["mul"](2.5, 4)];
                }""")).hasToString("[-2.0, 10.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Format = (...parts: String[]) => String;
                type Style = { title: Format };
                function f() {
                  const style: Style = { title: (first, second) => first + " - " + second };
                  return style.title("a", "b");
                }""")).isEqualTo("a - b");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Operation = (...values: double[]) => double;
                const area = { mul: (a: double, b: double) => a * b };
                function f() {
                  const operations: Record<String, Operation> = area;
                  return operations.mul(2.5, 4);
                }""")).isEqualTo(10.0D);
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
    public void testReturnVoidExpressionInCallback(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                let total = 0;
                function add(value: int): void {
                  total += value;
                }
                function f() {
                  [1, 2].forEach((value) => {
                    return add(value);
                  });
                  return total;
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Sum {
                  private total = 0;
                  add(value: int): void {
                    this.total += value;
                  }
                  addAll(values: Array<int>): int {
                    values.forEach((value) => {
                      if (value < 0) return;
                      return this.add(value);
                    });
                    return this.total;
                  }
                }
                function f() {
                  return new Sum().addAll([1, -5, 2]);
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                let text = "";
                function log(value: String): void {
                  text += value;
                }
                function f() {
                  ["a", "b"].forEach(function (value) {
                    return log(value);
                  });
                  return text;
                }""")).isEqualTo("ab");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testShorterSignaturesForFunctionValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const greet = (name: String = "you"): String => "hi " + name;
                function run(action: () => String): String {
                  return action();
                }
                function f() {
                  return run(greet);
                }""")).isEqualTo("hi you");
        Assertions.assertThat(run(jdkVersion, "$", """
                const lines: Array<String> = [];
                const log = (text: String, level: int = 1): void => {
                  lines.push(level + ":" + text);
                };
                function f() {
                  const write: (text: String) => void = log;
                  write("a");
                  return lines;
                }""")).isEqualTo(List.of("1:a"));
        Assertions.assertThat(run(jdkVersion, "$", """
                type Button = { onClick: () => String };
                const save = (name?: String): String => "saved " + (name ?? "all");
                function f() {
                  const button: Button = { onClick: save };
                  return button.onClick();
                }""")).isEqualTo("saved all");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Timer {
                  private readonly tick = (count: int = 3): int => count * 2;
                  start(run: (tick: () => int) => int): int {
                    return run(this.tick);
                  }
                }
                function f() {
                  return new Timer().start((tick) => tick() + 1);
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                function greet(name: String = "you") { return name; }
                function f() {
                  const reference = greet;
                  const call: () => String = reference;
                  return call();
                }""")).isEqualTo("you");
        assertNotCompilable(jdkVersion, """
                function f() {
                  const required = (name: String) => name;
                  const call: () => String = required;
                  return call();
                }""",
                "Type function cannot be converted to function");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSimpleOverloadsWithObjectArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Query = { name: String };
                function find(id: int): int;
                function find(query: Query): String;
                function find(value: any): any {
                  return typeof value === "number" ? value + 1 : "found " + value.name;
                }
                function search(query: Query): String {
                  return find(query).toUpperCase();
                }
                function f() {
                  return [search({ name: "a" }), find(1) + 1];
                }""")).isEqualTo(List.of("FOUND A", 3));
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { url: String };
                class Client {
                  send(url: String): int;
                  send(options: Options): String;
                  send(value: any): any {
                    return typeof value === "string" ? 1 : "to " + value.url;
                  }
                }
                function f() {
                  const options: Options = { url: "x" };
                  return new Client().send(options).length;
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Query = { name: String };
                function find(id: int): int;
                function find(query: Query): String;
                function find(value: any): any {
                  return typeof value === "number" ? value + 1 : "found " + value.name;
                }
                function f() {
                  const query: Query = { name: "a" };
                  return "result: " + find(query);
                }""")).isEqualTo("result: found a");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Limit = { max: int };
                function wait(time: int | null): int;
                function wait(limit: Limit): String;
                function wait(value: any): any {
                  return value === null || typeof value === "number" ? 0 : "max " + value.max;
                }
                function f() {
                  const limit: Limit = { max: 3 };
                  return wait(limit).toUpperCase();
                }""")).isEqualTo("MAX 3");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Config = { size: int };
                function build(create: () => int): int;
                function build(config: Config): String;
                function build(value: any): any {
                  return typeof value === "function" ? 1 : "size " + value.size;
                }
                function f() {
                  const config: Config = { size: 2 };
                  return build(config).toUpperCase();
                }""")).isEqualTo("SIZE 2");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Level {
                  Low,
                  High,
                }
                type Rule = { level: Level };
                function check(level: Level): int;
                function check(rule: Rule): String;
                function check(value: any): any {
                  return typeof value === "number" ? 1 : "rule " + value.level;
                }
                function f() {
                  const rule: Rule = { level: Level.High };
                  return check(rule).toUpperCase();
                }""")).isEqualTo("RULE 1");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSingleMissingRestElement(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function count(...xs: Array<any>) {
                  return xs.length;
                }
                function f() {
                  return count(null);
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function join(...xs: Array<string | undefined>) {
                  return xs.map((x) => x ?? "-").join();
                }
                function f() {
                  return join(undefined);
                }""")).isEqualTo("-");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const count = (...xs: Array<any>) => xs.length;
                  return [count(null), count(null, null)];
                }""")).hasToString("[1, 2]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSpecializedFunctionDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function id<T, U = T>(x: U): U {
                  return x;
                }
                function f() {
                  return id<number>(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function id<T, U = T>(x: U): U {
                  return x;
                }
                function f() {
                  let g = id<number>;
                  return g(5) / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function id<T, U = T>(x: U): U {
                  return x;
                }
                function f() {
                  return id<number>?.(5) / 2;
                }""")).isEqualTo(2.5D);
        assertNotCompilable(jdkVersion, """
                function id<T, U>(x: U): U {
                  return x;
                }
                function f() {
                  return id<number>(5) / 2;
                }""");
        assertNotCompilable(jdkVersion, """
                function id<T>(v: T) {
                  return v;
                }
                function f() {
                  return id<number, string>(5) / 2;
                }""");
        assertNotCompilable(jdkVersion, """
                function id(x: number) {
                  return x;
                }
                function f() {
                  return id<int>(5) / 2;
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSplitRestParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Sum = (...a: Array<int>) => int;
                const h: Sum = (first, ...rest) => first * 10 + rest.length;
                function f() {
                  return [h(1, 2, 3), h(4)];
                }""")).hasToString("[12, 40]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Format = (text: String, ...args: Array<int>) => String;
                const h: Format = (text, first, ...rest) => `${text}${first}/${rest.length}`;
                function f() {
                  return h("a", 1, 2, 3);
                }""")).isEqualTo("a1/2");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStructuralCallbackParameters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                  age: int;
                }
                function f() {
                  const users = [{ name: "a", age: 30 }, { name: "b", age: 20 }];
                  return users.filter((user: User) => user.age > 25).map((user: User) => user.name);
                }""")).hasToString("[a]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: String;
                  age: int;
                }
                function show(user: User): String {
                  return user.name + user.age;
                }
                function f() {
                  const users = [{ name: "a", age: 30 }, { name: "b", age: 20 }];
                  return users.map(show);
                }""")).hasToString("[a30, b20]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Item {
                  id: int;
                  note?: String;
                }
                function each<T>(list: Array<T>, action: (item: T) => void): void {
                  for (const item of list) action(item);
                }
                function f() {
                  const ids: Array<int> = [];
                  each([{ id: 1 }, { id: 2 }], (item: Item) => {
                    ids.push(item.id);
                  });
                  return ids;
                }""")).hasToString("[1, 2]");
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
    public void testTypeParametersWithRecursiveBounds(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Eq<T> {
                  eq(o: T): boolean
                }
                class P implements Eq<P> {
                  constructor(public x: number) {}
                  eq(o: P): boolean {
                    return this.x === o.x
                  }
                }
                function has<T extends Eq<T>>(l: Array<T>, y: T): boolean {
                  return l.some(x => x.eq(y))
                }
                export function f(): boolean {
                  return has([new P(1)], new P(1))
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Ord<T> {
                  cmp(o: T): number
                }
                class V implements Ord<V> {
                  constructor(public n: number) {}
                  cmp(o: V): number {
                    return this.n-o.n
                  }
                }
                function max<T extends Ord<T>>(l: Array<T>): T {
                  let m = l[0];
                  for (const x of l)if (x.cmp(m)>0)m = x;
                  return m
                }
                export function f(): number {
                  return max([new V(1), new V(3), new V(2)]).n
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Cmp<T> {
                  cmp(o: T): number
                }
                abstract class Ent<T extends Ent<T>> implements Cmp<T> {
                  constructor(public n: number) {}
                  cmp(o: T): number {
                    return this.n-o.n
                  }
                  abstract self(): T
                }
                class E extends Ent<E> {
                  self(): E {
                    return this
                  }
                  hi(): string {
                    return "e"+this.n
                  }
                }
                function srt<T extends Cmp<T>>(l: Array<T>): Array<T> {
                  return l.sort((a, b) => a.cmp(b))
                }
                export function f(): Object {
                  return srt([new E(3), new E(1), new E(2)]).map(e => e.self().hi()).join()
                }""")).isEqualTo("e1,e2,e3");
        Assertions.assertThat(run(jdkVersion, "$", """
                class B<T extends B<T>> {
                  p: Array<string> = [];
                  add(s: string): T {
                    this.p.push(s);
                    return this as any as T
                  }
                }
                class H extends B<H> {
                  h(): H {
                    this.p.push("h");
                    return this
                  }
                }
                export function f(): Object {
                  return new H().add("a").h().add("b").p.join()
                }""")).isEqualTo("a,h,b");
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
    public void testUndefinedNullableDefaults(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null = "d") {
                  return x;
                }
                function f() {
                  let z: string | undefined = undefined;
                  return g(z);
                }""")).isEqualTo("d");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let fn = (x: string | null = "d") => x;
                  let z: string | undefined = undefined;
                  return fn(z);
                }""")).isEqualTo("d");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: string | null): string;
                }
                class C implements P {
                  m(x: string | null = "a"): string {
                    return x === null ? "N" : x;
                  }
                }
                function f() {
                  let p: P = new C();
                  let x: string | undefined = undefined;
                  return p.m(x);
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(x?: string | null): string;
                }
                class C {
                  m(x: string | null = "a"): string {
                    return x === null ? "N" : x;
                  }
                }
                function f() {
                  let p: P = new C();
                  let x: string | undefined = undefined;
                  return p.m(x);
                }""")).isEqualTo("a");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string = "d") {
                  return x;
                }
                function f() {
                  let i = 0;
                  let y = g(void i++);
                  return i + ":" + y;
                }""")).isEqualTo("1:d");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let fn = (x: string | null = "d") => x;
                  let i = 0;
                  let y = fn(void i++);
                  return i + ":" + y;
                }""")).isEqualTo("1:d");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null = "d") {
                  return x;
                }
                function h(): string | undefined {
                  return undefined;
                }
                function f() {
                  let x: string | undefined | null = null;
                  return g(h()) + (g(x) === null ? "N" : "D");
                }""")).isEqualTo("dN");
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

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testWideningToBoxedNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function scale(value: double, factor?: double): double {
                  return value * (factor ?? 1);
                }
                function f() {
                  const list = ["a", "b"];
                  return scale(1.5, list.length);
                }""")).isEqualTo(3.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Account {
                  constructor(readonly limit: double | null) {}
                  get half(): double {
                    return (this.limit ?? 0) / 2;
                  }
                }
                function f() {
                  const limit: int = 5;
                  return new Account(limit).half;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Options = { ratio?: double };
                function f() {
                  const width: int = 5;
                  const options: Options = { ratio: width };
                  return options.ratio! / 2;
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Meter {
                  add(value: double | null): double;
                }
                function f() {
                  const meter: Meter = { add: (value) => (value ?? 0) / 2 };
                  const count: int = 5;
                  return meter.add(count);
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function wait(ms: long | null): long {
                  return ms === null ? 0 : ms + 1;
                }
                function f() {
                  const seconds: int = 2;
                  return wait(seconds * 1000);
                }""")).isEqualTo(2001L);
        Assertions.assertThat(run(jdkVersion, "$", """
                function half(value: double | null): double {
                  return value === null ? 0 : value / 2;
                }
                function f() {
                  let sum = 0.0;
                  for (let i = 0; i < 4; i++) sum += half(i);
                  return sum;
                }""")).isEqualTo(3.0D);
    }
}
