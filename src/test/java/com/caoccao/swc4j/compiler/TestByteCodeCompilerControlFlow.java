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
 * Tests for jumps, try statements and resources in compiled programs.
 */
public class TestByteCodeCompilerControlFlow extends BaseTestCompilePrograms {

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testAssertedCallInOptionalChain(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(x: int): int {
                    return x;
                  }
                }
                function f() {
                  const a = new A();
                  return a?.m!(1);
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  m(x: int): int;
                  m(x: string): string;
                  m(x: any): any {
                    return x;
                  }
                }
                function f() {
                  const a: A | null = null;
                  return a?.m!("x") ?? "skipped";
                }""")).isEqualTo("skipped");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  m(x: int): int;
                }
                function f() {
                  const a: A = { m: (x) => x };
                  return a?.m!(1);
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBigIntCaseOnObject(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: Object): String {
                  switch (x) {
                    case 1n:
                      return "bigint";
                    case 1:
                      return "int";
                    default:
                      return "other";
                  }
                }
                function f() {
                  return [g(1n), g(1), g("1")];
                }""")).hasToString("[bigint, int, other]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBigIntSwitch(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function name(n: bigint) {
                  switch (n) {
                    case 1n:
                      return "one";
                    case 2n:
                      return "two";
                    default:
                      return "many";
                  }
                }
                function f() {
                  return [name(1n), name(2n), name(3n)];
                }""")).hasToString("[one, two, many]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function match(x: bigint) {
                  switch (x) {
                    case -1n: return 1;
                    case 1n: return 2;
                    case 4294967266n: return 3;
                    default: return 4;
                  }
                }
                function f() { return [match(-1n), match(1n), match(4294967266n)]; }""")).hasToString("[1, 2, 3]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testBreakConditionsWithLocalVariables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { BufferedReader, StringReader } from "java.io";
                function f() {
                  const reader = new BufferedReader(new StringReader("a\\nb\\nend\\nc"));
                  const lines: Array<String> = [];
                  for (;;) {
                    const line = reader.readLine();
                    if (line === null || line.equals("end")) break;
                    lines.push(line);
                  }
                  return lines;
                }""")).hasToString("[a, b]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function isPrime(n: int): boolean {
                  for (let i = 2; i * i <= n; i++) if (n % i === 0) return false;
                  return n > 1;
                }
                function f() {
                  let found = 0;
                  for (let i = 90; i < 200; i++) {
                    if (isPrime(i)) {
                      found = i;
                      break;
                    }
                  }
                  return found;
                }""")).isEqualTo(97);
        Assertions.assertThat(run(jdkVersion, "$", """
                function find(list: Array<int>, x: int): int {
                  let low = 0;
                  let high = list.length - 1;
                  let result = -1;
                  while (low <= high) {
                    const middle = (low + high) >> 1;
                    if (list[middle] === x) {
                      result = middle;
                      break;
                    }
                    if (list[middle] < x) low = middle + 1;
                    else high = middle - 1;
                  }
                  return result;
                }
                function f() {
                  return [find([1, 3, 5, 7], 5), find([1, 3], 2)];
                }""")).hasToString("[2, -1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const seen: Record<String, boolean> = {};
                  let n = 7;
                  let steps = 0;
                  while (true) {
                    const key = `${n}`;
                    if (seen[key]) break;
                    seen[key] = true;
                    n = n % 2 === 0 ? n / 2 : n * 3 + 1;
                    steps++;
                  }
                  return steps;
                }""")).isEqualTo(17);
        Assertions.assertThat(run(jdkVersion, "$", """
                type Step = { kind: "go"; by: int } | { kind: "stop" };
                function f() {
                  const steps: Array<Step> = [{ kind: "go", by: 2 }, { kind: "go", by: 3 }, { kind: "stop" }, {
                    kind: "go",
                    by: 9,
                  }];
                  let sum = 0;
                  let i = 0;
                  do {
                    const step = steps[i++];
                    if (step.kind === "stop") break;
                    sum += step.by;
                  } while (i < steps.length);
                  return sum;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                class WordScanner {
                  private pos: int = 0;
                  constructor(private readonly text: String) {}
                  private isEnd(c: String): boolean {
                    return c === ";";
                  }
                  word(): String {
                    let word = "";
                    while (this.pos < this.text.length) {
                      const c = this.text.charAt(this.pos++);
                      if (this.isEnd(c)) break;
                      word += c;
                    }
                    return word;
                  }
                }
                function f() {
                  const s = new WordScanner("ab;cd");
                  return [s.word(), s.word()];
                }""")).hasToString("[ab, cd]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const found: Array<String> = [];
                  search: {
                    const key = "b";
                    const names: Record<String, int> = { a: 1 };
                    if (names[key] === 1) break search;
                    found.push("missing " + key);
                  }
                  return found;
                }""")).hasToString("[missing b]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCatchTypes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  try {
                    throw new Error("x")
                  } catch (e: unknown) {
                    return 1
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  try {
                    throw new Error("x")
                  } catch (e: any) {
                    return 1
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  try {
                    throw new Error("x")
                  } catch ({message}: any) {
                    return message
                  }
                }""")).isEqualTo("x");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  try {
                    throw new Error("x")
                  } catch (e: String) {
                    return 1
                  }
                  return 2
                }""");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  try {
                    throw new Error("m")
                  } catch ({message}) {
                    return message
                  }
                }""")).isEqualTo("m");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  try {
                    throw new Error("m")
                  } catch (e: unknown) {
                    return e.message
                  }
                }""")).isEqualTo("m");
        Assertions.assertThat(run(jdkVersion, "$", """
                import {RuntimeException} from "java.lang";
                export function f(): String {
                  try {
                    throw new RuntimeException("r")
                  } catch (e: RuntimeException) {
                    return e.getMessage()
                  }
                }""")).isEqualTo("r");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  try {
                    throw new Error()
                  } catch ({message = "d", cause = "c"}) {
                    return message + cause
                  }
                }""")).isEqualTo("c");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCleanupOfExitedScopes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    while (true) {
                      break;
                    }
                    x = x+1;
                  } finally {
                    x = x+10;
                  }
                  return x
                }""")).isEqualTo(11);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    for (let i: int = 0;i<2;i++) {
                      continue;
                    }
                    x = x+1;
                  } finally {
                    x = x+10;
                  }
                  return x
                }""")).isEqualTo(11);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    switch (1) {
                      case 1: break;
                    }
                    x = x+1;
                  } finally {
                    x = x+10;
                  }
                  return x
                }""")).isEqualTo(11);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class Res implements AutoCloseable {
                    static x: int = 0;
                    close(): void {
                      Res.x = Res.x+1;
                    }
                  }
                  export class Test {
                    g(): int {
                      using r: Res = new Res();
                      while (true) {
                        break;
                      }
                      return 4;
                    }
                    f(): int {
                      this.g();
                      return Res.x;
                    }
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCleanupOrder(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    try {
                      return 2;
                    } finally {
                      x++;
                    }
                  } finally {
                    return x;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class Res implements AutoCloseable {
                    static x: int = 0;
                    constructor(public v: int) {}
                    close(): void {
                      Res.x = Res.x*10+this.v;
                    }
                  }
                  export class Test {
                    g(): int {
                      using r: Res = new Res(1);
                      using s: Res = new Res(2);
                      return 4;
                    }
                    f(): int {
                      this.g();
                      return Res.x;
                    }
                  }
                }""")).isEqualTo(21);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testComputedSwitchConstants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const NONE: String | null = null;
                function show(value: String | null): String {
                  switch (value) {
                    case NONE:
                      return "none";
                    case "a":
                      return "first";
                  }
                  return "other";
                }
                function f() {
                  return [show(null), show("a"), show("b")];
                }""")).hasToString("[none, first, other]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const LIMIT: bigint = 5n;
                function show(value: bigint): String {
                  switch (value) {
                    case LIMIT:
                      return "max";
                    case -LIMIT:
                      return "min";
                    case LIMIT + 1n:
                      return "over";
                  }
                  return "-";
                }
                function f() {
                  return [show(5n), show(-5n), show(6n)];
                }""")).hasToString("[max, min, over]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const DEBUG = true;
                function show(value: boolean): String {
                  switch (value) {
                    case DEBUG:
                      return "same";
                    case !DEBUG:
                      return "other";
                  }
                }
                function f() {
                  return [show(true), show(false)];
                }""")).hasToString("[same, other]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantCaseLabels(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const MAX: int = 5;
                function g(x: int): String {
                  switch (x) {
                    case MAX:
                      return "max";
                    default:
                      return "other";
                  }
                }
                function f() {
                  return [g(5), g(6)];
                }""")).hasToString("[max, other]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Status {
                  static readonly OPEN: String = "open";
                  static readonly DONE: String = "done";
                }
                function g(s: String): int {
                  switch (s) {
                    case Status.OPEN:
                      return 1;
                    case Status.DONE:
                      return 2;
                    default:
                      return 0;
                  }
                }
                function f() {
                  return [g("open"), g("done"), g("x")];
                }""")).hasToString("[1, 2, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const MAX = 5n;
                function g(x: bigint): String {
                  switch (x) {
                    case MAX:
                      return "max";
                    default:
                      return "other";
                  }
                }
                function f() {
                  return [g(5n), g(6n)];
                }""")).hasToString("[max, other]");
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Integer } from "java.lang";
                function g(x: int): String {
                  switch (x) {
                    case Integer.MAX_VALUE:
                      return "max";
                    default:
                      return "other";
                  }
                }
                function f() {
                  return g(2147483647);
                }""")).isEqualTo("max");
        Assertions.assertThat(run(jdkVersion, "$", """
                const LIMIT = { MIN: 1, MAX: 5 } as const;
                function g(x: int): String {
                  switch (x) {
                    case LIMIT.MAX:
                      return "max";
                    case LIMIT.MIN:
                      return "min";
                    default:
                      return "other";
                  }
                }
                function f() {
                  return [g(5), g(1)];
                }""")).hasToString("[max, min]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const limits = { min: 2 } as const;
                  switch (2) {
                    case limits.min: return 4;
                    default: return 1;
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { XMLConstants } from "javax.xml";
                function f() {
                  switch ("") {
                    case XMLConstants.DEFAULT_NS_PREFIX: return 1;
                    default: return 0;
                  }
                }""")).isEqualTo(1);
        assertNotCompilable(jdkVersion, """
                import { File } from "java.io";
                function f() {
                  switch ("/") {
                    case File.separator: return 1;
                    default: return 2;
                  }
                }""", "Switch case value must be a constant String");
        assertNotCompilable(jdkVersion, """
                function f() {
                  let x: int = 2;
                  switch (2) {
                    case x: return 1;
                    default: return 0;
                  }
                }""", "Switch case value must be a constant int");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantExpressionsInSwitchLabels(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const LOW: int = 1;
                const HIGH: int = LOW + 1;
                function name(level: int): String {
                  switch (level) {
                    case LOW:
                      return "low";
                    case HIGH:
                      return "high";
                    default:
                      return "?";
                  }
                }
                function f() {
                  return [name(1), name(2), name(3)];
                }""")).hasToString("[low, high, ?]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Role {
                  static readonly PREFIX: String = "role.";
                  static readonly ADMIN: String = Role.PREFIX + "admin";
                  static readonly USER: String = `${Role.PREFIX}user`;
                }
                function level(role: String): int {
                  switch (role) {
                    case Role.ADMIN:
                      return 2;
                    case Role.USER:
                      return 1;
                    default:
                      return 0;
                  }
                }
                function f() {
                  return [level("role.admin"), level("role.user"), level("x")];
                }""")).hasToString("[2, 1, 0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Color {
                  Red = 1,
                  Green = 2,
                }
                const DEFAULT: Color = Color.Red;
                function name(color: Color): String {
                  switch (color) {
                    case DEFAULT:
                      return "default";
                    default:
                      return "other";
                  }
                }
                function f() {
                  return [name(Color.Red), name(Color.Green)];
                }""")).hasToString("[default, other]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const LIMIT: int = 5;
                function side(value: int): String {
                  switch (value) {
                    case LIMIT:
                      return "right";
                    case -LIMIT:
                      return "left";
                    default:
                      return "middle";
                  }
                }
                function f() {
                  return [side(5), side(-5), side(0)];
                }""")).hasToString("[right, left, middle]");
        Assertions.assertThat(run(jdkVersion, "$", """
                const CODES = { http: { ok: 200, missing: 404 } } as const;
                function text(code: int): String {
                  switch (code) {
                    case CODES.http.ok:
                      return "ok";
                    case CODES.http.missing:
                      return "missing";
                    default:
                      return "?";
                  }
                }
                function f() {
                  return [text(200), text(404)];
                }""")).hasToString("[ok, missing]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantObjectLabelsInDeclarationScope(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const LIMIT = 10;
                const LEVELS = { high: LIMIT } as const;
                function check(value: int): String {
                  const LIMIT = 99;
                  switch (value) {
                    case LEVELS.high:
                      return "high";
                    default:
                      return "other " + LIMIT;
                  }
                }
                function f() {
                  return [check(10), check(99)];
                }""")).isEqualTo(java.util.List.of("high", "other 99"));
        Assertions.assertThat(run(jdkVersion, "$", """
                const PREFIX = "user";
                const KEYS = { name: `${PREFIX}.name` } as const;
                function read(key: String, PREFIX: String): String {
                  switch (key) {
                    case KEYS.name:
                      return "found";
                    default:
                      return PREFIX;
                  }
                }
                function f() {
                  return [read("user.name", "x"), read("x.name", "x")];
                }""")).isEqualTo(java.util.List.of("found", "x"));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCopiesOfFinallyBlocks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Array<any> = [];
                  for (let i = 0;i<3;i++) {
                    try {
                      if (i == 1)continue;
                      if (i == 2)break;
                      r.push("n"+i)
                    } finally {
                      const h = () => {
                        r.push("f"+i)
                      };
                      h();
                      const g = function(k) {
                        r.push("g"+k+i)
                      };
                      g(7)
                    }
                  }
                  return r
                }""")).hasToString("[n0, f0, g70, f1, g71, f2, g72]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  m(): number;
                  v: number
                }
                export function f(): Object {
                  const r: Array<any> = [];
                  for (let i = 0;i<3;i++) {
                    try {
                      if (i == 1)continue;
                      if (i == 2)break;
                      r.push("n"+i)
                    } finally {
                      const p: P = {v: i, m() {
                        return this.v*2
                      }
                      };
                      r.push(p.m());
                      p.v = 9;
                      r.push(p.m())
                    }
                  }
                  return r
                }""")).hasToString("[n0, 0.0, 18.0, 2.0, 18.0, 4.0, 18.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Array<any> = [];
                  let n = 0;
                  try {
                    try {
                      throw new Error("a")
                    } finally {
                      const inc = () => {
                        n++;
                        return n
                      };
                      r.push(inc());
                      try {
                        r.push(inc())
                      } finally {
                        const d = (k: number): number => k<1?0: 1+d(k-1);
                        r.push(d(4));
                        r.push(inc())
                      }
                    }
                  } catch (e) {
                    r.push(e.message)
                  }
                  return r
                }""")).hasToString("[1, 2, 4.0, 3, a]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEmptyTryBlocks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  try {} catch (e) {
                    x = 2;
                  }
                  return x
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  try {} finally {
                    x++;
                  }
                  return x
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testExhaustiveSwitches(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A, B
                }
                function g(e: E): int {
                  switch (e) {
                    case E.A: return 2;
                    case E.B: return 3
                  }
                }
                export function f(): int {
                  return g(E.B)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                type S = "a"|"b";
                function g(s: S): string {
                  switch (s) {
                    case "a": return "a";
                    case "b": return "b"
                  }
                }
                export function f(): string {
                  return g("b")
                }""")).isEqualTo("b");
        Assertions.assertThat(run(jdkVersion, "$", """
                function fail(m: string): never {
                  throw new Error(m)
                }
                function g(x: int): int {
                  if (x>0) {
                    return x
                  }
                  fail("no")
                }
                export function f(): string {
                  try {
                    g(0)
                  } catch (e) {
                    return e.message
                  }
                  return ""
                }""")).isEqualTo("no");
        Assertions.assertThat(run(jdkVersion, "$", """
                function fail(m: string): never {
                  throw new Error(m)
                }
                export function f(): string {
                  const g = (x: int): int => {
                    if (x>0) {
                      return x
                    }
                    fail("no")
                  };
                  try {
                    return ""+g(0)
                  } catch (e) {
                    return e.message
                  }
                }""")).isEqualTo("no");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A, B, C
                }
                function n(e: E): string {
                  switch (e) {
                    case E.A: return "a";
                    case E.B: return "b";
                    case E.C: return "c"
                  }
                }
                export function f(): Object {
                  return [n(E.A), n(E.B), n(E.C)]
                }""")).hasToString("[a, b, c]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFloatRoundingInConstantLabels(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const START: float = 16777217;
                function f() {
                  switch (START | 0) {
                    case START | 0:
                      return "same";
                    default:
                      return "different";
                  }
                }""")).isEqualTo("same");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGuardsAtLoopAndTryExits(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Nested = string | Array<Nested>;
                function text(x: Nested) {
                  while (typeof x !== "string") x = x[0];
                  return x.toUpperCase();
                }
                function f() {
                  return text([["a"]]);
                }""")).isEqualTo("A");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number) {
                  while (true) {
                    if (typeof x === "number") break;
                    x = x.length;
                  }
                  return x / 2;
                }
                function f() {
                  return g("abc");
                }""")).isEqualTo(1.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                class Node1 {
                  parent: Node1 | null = null;
                }
                class Root extends Node1 {
                  title = "z";
                }
                function title(n: Node1): string {
                  while (!(n instanceof Root)) {
                    if (!n.parent) return "none";
                    n = n.parent;
                  }
                  return n.title.toUpperCase();
                }
                function f() {
                  const n = new Node1();
                  n.parent = new Root();
                  return title(n);
                }""")).isEqualTo("Z");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | Array<string>) {
                  try {
                    if (typeof x !== "string") return x.length;
                  } finally {
                  }
                  return x.toUpperCase();
                }
                function f() {
                  return g("a");
                }""")).isEqualTo("A");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInstanceOfError(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  let m = "";
                  try {
                    const a: string = null;
                    a.trim()
                  } catch (e) {
                    if (e instanceof Error) {
                      m = "x"
                    } else {
                      m = "other"
                    }
                  }
                  return m
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  let m = "";
                  try {
                    const a: Array<int> = [1];
                    const b: int = 0;
                    m = ""+(1/b)
                  } catch (e) {
                    if (e instanceof Error) {
                      m = "x"
                    } else {
                      m = "other"
                    }
                  }
                  return m
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  try {
                    return "a".repeat(-1)
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("RangeError");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  try {
                    return JSON.parse("{")+""
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("SyntaxError");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  try {
                    return [].reduce((a, b) => a)+""
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("TypeError");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  try {
                    const o: any = null;
                    return o.x
                  } catch (e) {
                    return e instanceof TypeError
                  }
                }""")).isEqualTo(true);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testIterables(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Iterable } from "java.lang";
                function g(m: Iterable): int {
                  let n: int = 0;
                  for (const v of m) {
                    n += v as int
                  }
                  return n
                }
                export function f(): int {
                  return g([3])
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { HashMap } from "java.util";
                export function f(): int {
                  const m = new HashMap();
                  m.put("a", 3);
                  let n: int = 0;
                  for (const v of m.values()) {
                    n += v as int
                  }
                  return n
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { ArrayDeque } from "java.util";
                export function f(): int {
                  const m = new ArrayDeque();
                  m.add(3);
                  let n: int = 0;
                  for (const v of m) {
                    n += v as int
                  }
                  return n
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Iterable } from "java.lang";
                import { Iterator } from "java.util";
                class L implements Iterable {
                  iterator(): Iterator {
                    return [1, 2].iterator()
                  }
                }
                export function f(): int {
                  let n: int = 0;
                  for (const v of new L()) {
                    n += v as int
                  }
                  return n
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testJavaExceptionsAsErrors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                import { Integer } from "java.lang";
                function parse(s: String): String {
                  try {
                    return `${Integer.parseInt(s)}`;
                  } catch (e) {
                    return "failed: " + (e as Error).message;
                  }
                }
                function f() {
                  return parse("x");
                }""")).isEqualTo("failed: For input string: \"x\"");
        Assertions.assertThat(run(jdkVersion, "$", """
                import { IOException } from "java.io";
                function log(e: Error): String {
                  return e.message;
                }
                function f() {
                  try {
                    throw new IOException("disk");
                  } catch (e) {
                    if (e instanceof Error) return log(e);
                    return "?";
                  }
                }""")).isEqualTo("disk");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Result = { ok: boolean; error?: Error };
                function read(s: String | null): Result {
                  try {
                    return { ok: s!.length > 0 };
                  } catch (e) {
                    return { ok: false, error: e as Error };
                  }
                }
                function f() {
                  return read(null).error!.name;
                }""")).isEqualTo("TypeError");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testJumpsThroughFinallyBlocks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  outer: for (let i: int = 0;i<3;i++) {
                    try {
                      for (let j: int = 0;j<3;j++) {
                        try {
                          if (j == 1)continue outer;
                          if (i == 2)break outer;
                          x = x+1;
                        } finally {
                          x = x+10;
                        }
                      }
                    } finally {
                      x = x+0;
                    }
                  }
                  return x+51
                }""")).isEqualTo(103);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    try {
                      try {
                        throw new Error("a")
                      } finally {
                        x = x*10+1
                      }
                    } finally {
                      x = x*10+2
                    }
                  } catch (e) {
                    x = x*10+3
                  } finally {
                    x = x*10+4
                  }
                  return x
                }""")).isEqualTo(1234);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  while (true) {
                    try {
                      i++;
                      if (i<7)continue;
                      return i
                    } finally {
                      if (i == 100)i = 0
                    }
                  }
                }""")).isEqualTo(7);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  do {
                    try {
                      i++;
                      if (i == 5)break
                    } finally {
                      i = i+0
                    }
                  } while (i<10);
                  return i
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  for (const c of "abc") {
                    try {
                      switch (c) {
                        case "b": continue;
                        default: x++
                      }
                    } finally {}
                  }
                  return x+1
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    x = 1;
                  } catch (e) {
                    x = 2
                  } finally {
                    x = x+41
                  }
                  return x
                }""")).isEqualTo(42);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  try {
                    return x
                  } finally {
                    x = 5;
                    return 20
                  }
                }""")).isEqualTo(20);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): long {
                  let x: long = 5;
                  try {
                    return x
                  } finally {
                    x = 9
                  }
                }""")).isEqualTo(5L);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): double {
                  let x: double = 2.5;
                  try {
                    try {
                      return x
                    } finally {
                      x = 1
                    }
                  } finally {
                    x = 3
                  }
                }""")).isEqualTo(2.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let f: int = 0;
                  for (let i: int = 0;i<2;i++) {
                    try {
                      f = f+1;
                      try {
                        if (i == 0)continue;
                        f = f+2
                      } finally {
                        f = f+1
                      }
                    } catch (e) {
                      f = 100
                    } finally {
                      f = f+1
                    }
                  }
                  return f
                }""")).isEqualTo(8);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    throw new Error("a")
                  } catch (e) {
                    try {
                      x = 1;
                      throw new Error("b")
                    } catch (e2) {
                      x = x+1
                    } finally {
                      x = x+10
                    }
                  }
                  return x
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let s: String = "";
                  try {
                    s += "a";
                    try {
                      s += "b"
                    } finally {
                      s += "c"
                    }
                  } catch (e) {
                    s += "x"
                  } finally {
                    s += "f"
                  }
                  return s
                }""")).isEqualTo("abcf");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLabels(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  lab: {
                    let x: int = 5;
                    if (x>3)break lab;
                    return 1
                  }
                  return 6
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let s: int = 0;
                  a: for (let i: int = 0;i<5;i++) {
                    b: for (let j: int = 0;j<5;j++) {
                      if (j == i)continue a;
                      s++
                    }
                  }
                  return s
                }""")).isEqualTo(10);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLoopsAndSwitches(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 3;
                  switch (x) {
                    case 1: return 1;
                    case 3: {
                      let y: int = x;
                      return y
                    }
                    default: throw new Error("x")
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  try {
                    let a: int[] = [1];
                    return a[3]
                  } catch (e) {
                    return -1
                  }
                }""")).isEqualTo(-1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  for (;;) {
                    i++;
                    if (i>2)break
                  }
                  return i
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  while (true) {
                    return 9
                  }
                }""")).isEqualTo(9);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  switch (x) {
                    case 0: return 1;
                    default: return 2
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  for (let i: int = 0;i<10;i++) {
                    if (i%2 == 0)continue;
                    if (i>7)break;
                    n++
                  }
                  return n
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  if (true) {
                    return 2
                  } else {
                    return x
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  if (false) {
                    return 2
                  }
                  return 1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let s: int = 0;
                  for (let i: int = 0, j: int = 5;i<5;i++, j--) {
                    s += j
                  }
                  return s
                }""")).isEqualTo(15);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  let j: int = (i++, i++, i+1);
                  return j
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let r: int = 0;
                  for (let i: int = 0;i<3;i++)for (let j: int = 0;j<2;j++)r++;
                  return r
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 100;
                  while (--i>99);
                  return i
                }""")).isEqualTo(99);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMemberNarrowingAfterAliasChanges(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: any = { v: "a" };
                  if (typeof x.v === "string") {
                    let alias = x;
                    ({ v: alias.v } = { v: 5 });
                    return typeof x.v + ":" + (x.v + 1);
                  }
                  return 0;
                }""")).isEqualTo("number:6");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: any = { v: "a" };
                  if (typeof x.v === "string") {
                    let alias = x;
                    [alias.v] = [5];
                    return typeof x.v + ":" + (x.v + 1);
                  }
                  return 0;
                }""")).isEqualTo("number:6");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: any = { v: "a" };
                  let y = x;
                  const ok = typeof x.v === "string";
                  y.v = 5;
                  if (ok) return x.v + 1;
                  return 0;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: any = { v: "a" };
                  const ok = typeof x.v === "string";
                  let y = x;
                  let change = () => {
                    y.v = 5;
                  };
                  change();
                  if (ok) return x.v + 1;
                  return 0;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: string | int = "a";
                  let mutate = () => {
                    x = 5;
                  };
                  if (typeof x === "string") {
                    mutate();
                    return x && 2;
                  }
                  return 0;
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: string | int = "a";
                  let mutate = () => {
                    x = 5;
                  };
                  if (typeof x === "string") {
                    mutate();
                    return x || 3;
                  }
                  return 0;
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: string | int = "a";
                  let mutate = () => {
                    x = 5;
                  };
                  if (typeof x === "string") {
                    mutate();
                    return x && x + 1;
                  }
                  return 0;
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: string | int = "a";
                  let change = () => {
                    x = 5;
                  };
                  if (typeof x === "string") {
                    change();
                    switch (x) {
                      case "a":
                        return 5;
                      default:
                        return 0;
                    }
                  }
                  return 0;
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f(): any {
                  let x: string | int = "a";
                  let change = () => {
                    x = 5;
                  };
                  if (typeof x === "string") {
                    change();
                    switch (x) {
                      case 5:
                        return 5;
                      default:
                        return 0;
                    }
                  }
                  return 0;
                }""")).isEqualTo(5);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMissingReturns(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let x: int = 0;
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let x: int = 0;
                  if (x>0)return 5;
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  while (true) {
                    break
                  }
                }""");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  let x: int = 0;
                  switch (x) {
                    case 0: return 1
                  }
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMultipleLabels(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  a: b: for (let i: int = 0;i<3;i++) {
                    n++;
                    continue a
                  }
                  return n
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  a: for (;;) {
                    switch (n) {
                      case 3: break a;
                      default: n++;
                      continue a
                    }
                  }
                  return n
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  x: y: {
                    break x
                  }
                  return 2
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: int = 0;
                  a: b: for (let i: int = 0;i<3;i++) {
                    for (let j: int = 0;j<9;j++) {
                      n++;
                      if (j == 1)continue a
                    }
                  }
                  return n
                }""")).isEqualTo(6);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testOptionalMutatingCalls(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  const list: Array<String | int> = ["a", 2];
                  if (typeof list[0] === "string") {
                    list?.shift();
                    return list[0];
                  }
                  return 0;
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testResources(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class R implements AutoCloseable {
                    static s: int = 0;
                    constructor(public v: int) {}
                    close(): void {
                      R.s = R.s*10+this.v;
                    }
                  }
                  export class Test {
                    f(): int {
                      {
                        using a: R = new R(1);
                        using b: R = new R(2);
                        {
                          using c: R = new R(3);
                        }
                      }
                      return R.s;
                    }
                  }
                }""")).isEqualTo(321);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class R implements AutoCloseable {
                    static s: int = 0;
                    close(): void {
                      R.s = R.s+1;
                    }
                  }
                  export class Test {
                    f(): int {
                      let k: int = 0;
                      for (let i: int = 0;i<3;i++) {
                        using a: R = new R();
                        if (i == 1)continue;
                        k = k+1
                      }
                      for (const i of [1, 2, 3]) {
                        using b: R = new R();
                        if (i == 2)break;
                        k++
                      }
                      return R.s+k+4;
                    }
                  }
                }""")).isEqualTo(12);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class R implements AutoCloseable {
                    static s: int = 0;
                    close(): void {
                      R.s = R.s+1;
                    }
                  }
                  export class Test {
                    g(b: boolean): int {
                      using a: R = new R();
                      if (b) {
                        return 1
                      } else {
                        return 2
                      }
                    }
                    f(): int {
                      let x: int = this.g(true)+this.g(false);
                      return R.s*4+x;
                    }
                  }
                }""")).isEqualTo(11);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class R implements AutoCloseable {
                    close(): void {
                      throw new Error("close");
                    }
                  }
                  export class Test {
                    f(): String {
                      try {
                        using a: R = new R();
                      } catch (e: Error) {
                        return e.getMessage()
                      }
                      return "none"
                    }
                  }
                }""")).isEqualTo("close");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class R implements AutoCloseable {
                    static s: int = 0;
                    close(): void {
                      R.s++;
                    }
                  }
                  export class Test {
                    f(): int {
                      using n: R = null;
                      try {
                        using a: R = new R();
                        return 3
                      } finally {
                        R.s = R.s+1
                      }
                    }
                  }
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testResourcesInConstructorsAndArrowFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class Res implements AutoCloseable {
                    static x: int = 0;
                    close(): void {
                      Res.x = Res.x+1;
                    }
                  }
                  export class Test {
                    constructor() {
                      using r: Res = new Res();
                    }
                    f(): int {
                      return Res.x;
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                import { IntSupplier } from 'java.util.function';
                namespace n {
                  export class Res implements AutoCloseable {
                    static x: int = 0;
                    close(): void {
                      Res.x = Res.x+1;
                    }
                  }
                  export class Test {
                    f(): int {
                      const a: IntSupplier = (): int => {
                        using r: Res = new Res();
                        return 0;
                      };
                      a();
                      return Res.x;
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class Res implements AutoCloseable {
                    static x: int = 0;
                    close(): void {
                      Res.x = Res.x+1;
                    }
                  }
                  export class Test {
                    static {
                      using r: Res = new Res();
                    }
                    f(): int {
                      return Res.x;
                    }
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testShadowedGuardAtBlockExit(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(v: Object): Object {
                  while (true) {
                    const v: Object = "x";
                    if (typeof v === "string") break;
                  }
                  return v;
                }
                function f() {
                  return [g(5), g("a")];
                }""")).hasToString("[5, a]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(v: String | int): Object {
                  for (let v: String | int = 1 as any; typeof v === "number"; v = "a") {}
                  return typeof v === "number" ? v + 1 : v;
                }
                function f() {
                  return [g(5), g("x")];
                }""")).hasToString("[6, x]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(v: String | double): double {
                  try {
                    const v: String | double = "x" as any;
                    if (typeof v !== "string") return 0;
                  } finally {
                  }
                  return typeof v === "number" ? v / 2 : v.length;
                }
                function f() {
                  return [g(5), g("abc")];
                }""")).hasToString("[2.5, 3.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchBitwiseAndBigIntExpressions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const N = 2.0;
                function f() {
                  const x = N << 1;
                  switch (x) {
                    case N << 1:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const N = 2.0;
                function f() {
                  const x = N & 3;
                  switch (x) {
                    case N & 3:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const A: number = 4294967295.0;
                function f() {
                  switch (4294967295.0) {
                    case A >>> 0:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const N = 2n;
                function f() {
                  const x = N << 1n;
                  switch (x) {
                    case N << 1n:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const N = 2n;
                function f() {
                  const x = +N;
                  switch (x) {
                    case +N:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const N = 2n;
                function f() {
                  const x = N + 1;
                  switch (x) {
                    case N + 1:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const N = 0;
                function f() {
                  const x = !N;
                  switch (x) {
                    case !N:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchConstantScopes(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const X = 1;
                const Y = X + 1;
                function f() {
                  const X = 2;
                  switch (Y) {
                    case Y:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const X = 1;
                class A {
                  static readonly Y = X + 1;
                }
                function f() {
                  const X = 2;
                  switch (A.Y) {
                    case A.Y:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                const X = 1;
                function f() {
                  const Y = X + 1;
                  {
                    const X = 2;
                    switch (Y) {
                      case Y:
                        return 1;
                      default:
                        return 0;
                    }
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                namespace A {
                  const X = 3;
                  export const Y = X + 1;
                }
                const X = 1;
                function f() {
                  switch (A.Y) {
                    case A.Y:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchExactLongText(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const X: long = 9007199254740993;
                const Y = "" + X;
                function f() {
                  switch (Y) {
                    case Y:
                      return "yes";
                    default:
                      return Y;
                  }
                }""")).isEqualTo("yes");
        Assertions.assertThat(run(jdkVersion, "$", """
                const X: long = 9007199254740993;
                const Y = `${X}`;
                function f() {
                  switch (Y) {
                    case Y:
                      return "yes";
                    default:
                      return Y;
                  }
                }""")).isEqualTo("yes");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchFloatRounding(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const Y: float = 16777216 as float;
                const Z = Y + 1;
                function f() {
                  switch (Z - Y) {
                    case Z - Y:
                      return "yes";
                    default:
                      return "" + (Z - Y);
                  }
                }""")).isEqualTo("yes");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchLabels(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = -2147483648;
                  switch (x) {
                    case -2147483648: return 2;
                    case 1: return 4;
                    default: return 3;
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 1;
                  switch (x) {
                    case 1.5: return 2;
                    default: return 3;
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 2147483647;
                  switch (x) {
                    case 2147483648: return 2;
                    default: return 3;
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let n: String = null;
                  switch (n) {
                    case "a": return 1;
                    default: return 2;
                  }
                }""")).isEqualTo(2);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchLabelsWithConstants(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: boolean) {
                  const yes = true;
                  switch (x) {
                    case yes:
                      return 1;
                    case false:
                      return 2;
                  }
                }
                function f() {
                  return g(true);
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 1,
                  B = 2
                }
                function g(x: E) {
                  const k = E.A;
                  switch (x) {
                    case k:
                      return 3;
                    default:
                      return 4;
                  }
                }
                function f() {
                  return g(E.A);
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null) {
                  switch (x) {
                    case "a":
                      return 1;
                    case undefined:
                      return 4;
                    default:
                      return 0;
                  }
                }
                function f() {
                  return g(undefined);
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchLongComplements(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const N: long = 4294967296;
                function f() {
                  const x = ~N;
                  switch (x) {
                    case ~N:
                      return "yes";
                    default:
                      return "" + x;
                  }
                }""")).isEqualTo("yes");
        Assertions.assertThat(run(jdkVersion, "$", """
                const A: long = 4294967296;
                const B = ~A;
                function f() {
                  switch (B) {
                    case B:
                      return 1;
                    default:
                      return 0;
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchNumericCasts(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                const X = 1.9 as int;
                function f() {
                  switch (X) {
                    case X:
                      return "yes";
                    default:
                      return "" + X;
                  }
                }""")).isEqualTo("yes");
        Assertions.assertThat(run(jdkVersion, "$", """
                const X = 257 as byte;
                function f() {
                  switch (X) {
                    case X:
                      return "yes";
                    default:
                      return "" + X;
                  }
                }""")).isEqualTo("yes");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchOnEnumAndConstantValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = 2,
                }
                function f() {
                  let a: E = E.A;
                  switch (a) {
                    case 2:
                      return true;
                    default:
                      return false;
                  }
                }""")).isEqualTo(true);
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A = "abc",
                  B = "",
                }
                function f() {
                  let s = "";
                  switch (E.A) {
                    case "abc":
                      s += "y";
                      break;
                    default:
                      s += "n";
                  }
                  return s;
                }""")).isEqualTo("y");
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: any = null;
                  const c = null;
                  switch (x) {
                    case c:
                      return 1;
                    default:
                      return 2;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: any = undefined;
                  const c = undefined;
                  switch (x) {
                    case c:
                      return 1;
                    default:
                      return 2;
                  }
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "$", """
                function f() {
                  let x: char = "A";
                  const c = "A";
                  switch (x) {
                    case c:
                      return 1;
                    default:
                      return 2;
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchesWithMixedLiterals(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: "a" | 1) {
                  switch (x) {
                    case "a":
                      return 1;
                    case 1:
                      return 2;
                  }
                }
                function f() {
                  return g(1);
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: "a" | 1 | true | null) {
                  const one = 1;
                  switch (x) {
                    case "a":
                      return "A";
                    case one:
                      return "ONE";
                    case true:
                      return "T";
                    default:
                      return "D";
                  }
                }
                function f() {
                  return g("a") + g(1) + g(true) + g(null);
                }""")).isEqualTo("AONETD");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: any) {
                  switch (x) {
                    case 1:
                      return "one";
                    case "1":
                      return "text";
                    case true:
                      return "true";
                    case null:
                      return "null";
                    case 1.5:
                      return "frac";
                    default:
                      return "other";
                  }
                }
                function f() {
                  return [g(1), g("1"), g(true), g(null), g(1.5), g([1]), g(2)].join();
                }""")).isEqualTo("one,text,true,null,frac,other,other");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testSwitchesWithNull(JdkVersion jdkVersion) throws Exception {
        assertNotCompilable(jdkVersion, """
                function g(x: boolean | null): int {
                  switch (x) {
                    case true:
                      return 1;
                    case false:
                      return 2;
                  }
                }
                function f() {
                  return g(null);
                }""", "Function 'g' has to return a value on every path, but its end can be reached");
        assertNotCompilable(jdkVersion, """
                function g(x: "a" | "b" | null): int {
                  switch (x) {
                    case "a":
                      return 1;
                    case "b":
                      return 2;
                  }
                }
                function f() {
                  return g(null);
                }""", "Function 'g' has to return a value on every path, but its end can be reached");
        assertNotCompilable(jdkVersion, """
                enum E {
                  A = 2,
                  B = 3
                }
                function g(x: E | null): int {
                  switch (x) {
                    case E.A:
                      return 1;
                    case E.B:
                      return 2;
                  }
                }
                function f() {
                  return g(null);
                }""", "Function 'g' has to return a value on every path, but its end can be reached");
        assertNotCompilable(jdkVersion, """
                function g(x: string | number | null) {
                  switch (typeof x) {
                    case "string":
                      return x.toUpperCase();
                    case "number":
                      return "" + x / 2;
                  }
                }
                function f() {
                  return g(null);
                }""", "Function 'g' has to return a value on every path, but its end can be reached");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A,
                  B,
                }
                function g(x: E | null): string {
                  switch (x) {
                    case E.A:
                      return "a";
                    case E.B:
                      return "b";
                    case null:
                      return "n";
                  }
                }
                function f() {
                  return g(E.A) + g(E.B) + g(null);
                }""")).isEqualTo("abn");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum E {
                  A,
                  B,
                }
                function g(x: E | null): string {
                  if (x === null) return "n";
                  switch (x) {
                    case E.A:
                      return "a";
                    case E.B:
                      return "b";
                  }
                }
                function h(x?: E): string {
                  if (!x) return "u";
                  switch (x) {
                    case E.A:
                      return "a";
                    case E.B:
                      return "b";
                  }
                }
                function f() {
                  return g(E.A) + g(null) + h() + h(E.B);
                }""")).isEqualTo("anub");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: boolean | undefined): string {
                  x = x ?? false;
                  switch (x) {
                    case true:
                      return "t";
                    case false:
                      return "f";
                  }
                }
                function f() {
                  return g(true) + g(undefined);
                }""")).isEqualTo("tf");
        Assertions.assertThat(run(jdkVersion, "$", """
                type K = "a" | "b" | null;
                function g(x: K): number {
                  if (x == null) return 0;
                  switch (x) {
                    case "a":
                      return 1;
                    case "b":
                      return 2;
                  }
                }
                function f() {
                  return [g("a"), g("b"), g(null)].join();
                }""")).isEqualTo("1,2,0");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | number | null) {
                  switch (typeof x) {
                    case "string":
                      return "s";
                    case "number":
                      return "n";
                    case "object":
                      return "o";
                  }
                }
                function f() {
                  return g("") + g(1) + g(null);
                }""")).isEqualTo("sno");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTerminalStatementsInTryBlocks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    if (x>0) {
                      return 1
                    } else {
                      return 3
                    }
                  } catch (e) {
                    return 2
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 2;
                  try {
                    if (i == 2)return 2;
                    else return 1;
                  } finally {
                    i++;
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    try {
                      return 1;
                    } finally {
                      x++;
                      throw new Error("bad");
                    }
                  } catch (e) {
                    return x;
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testThrowingFinallyBlocks(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let x: int = 0;
                  try {
                    try {
                      return 1;
                    } catch (e) {
                      x += 10;
                    } finally {
                      x++;
                      throw new Error("bad");
                    }
                  } catch (e) {
                    return x;
                  }
                  return -1
                }""")).isEqualTo(1);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class Res implements AutoCloseable {
                    static x: int = 0;
                    close(): void {
                      Res.x = Res.x+1;
                      throw new Error("close");
                    }
                  }
                  export class Test {
                    g(): int {
                      using r: Res = new Res();
                      return 4;
                    }
                    f(): int {
                      try {
                        this.g();
                      } catch (e) {}
                      return Res.x;
                    }
                  }
                }""")).isEqualTo(1);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUsingInSwitchClauses(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                import { AutoCloseable } from "java.lang";
                class R implements AutoCloseable {
                  static s: String = "";
                  use(): void {
                    R.s += "use "
                  }
                  close(): void {
                    R.s += "close"
                  }
                }
                export function f(): String {
                  switch (1) {
                    case 1: using r: R = new R();
                    r.use()
                  }
                  return R.s
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVariablesOfSwitchesWithoutMatch(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null) {
                  switch (x) {
                    case "a":
                      return 1;
                    default:
                      let v = 4;
                      const h = () => ++v;
                      return h();
                  }
                }
                function f() {
                  return g(null);
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string | null) {
                  switch (x) {
                    case "a":
                      return 1;
                    case null:
                      let v = 4;
                      const h = () => ++v;
                      return h();
                    default:
                      return 3;
                  }
                }
                function f() {
                  return g(null);
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: string) {
                  switch (x) {
                    case "a":
                      return 1;
                    default:
                      let v = 4;
                      const h = () => ++v;
                      return h();
                  }
                }
                function f() {
                  return g("b");
                }""")).isEqualTo(5);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(x: number | null) {
                  switch (x) {
                    case 1:
                      let a = 1;
                      const h = () => a + 1;
                      return h();
                    default:
                      let b = 5;
                      const k = () => b + 1;
                      return k();
                  }
                }
                function f() {
                  return [g(1), g(2), g(null)].join();
                }""")).isEqualTo("2,6,6");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testVoidExits(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): void {
                  let x: int = 0;
                  if (x>0)return;
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): void {
                  let x: int = 0;
                  while (x>0) {
                    return;
                  }
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): void {
                  let x: int = 0;
                  try {
                    x++;
                  } catch (e) {
                    return;
                  }
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): void {
                  let x: int = 0;
                  try {
                    x++;
                  } finally {
                    x++;
                  }
                }""")).isNull();
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                import { AutoCloseable } from "java.lang";
                namespace n {
                  export class Res implements AutoCloseable {
                    static x: int = 0;
                    close(): void {
                      Res.x = Res.x+1;
                    }
                  }
                  export class Test {
                    g(): void {
                      using r: Res = new Res();
                      Res.x = 2;
                    }
                    f(): int {
                      this.g();
                      return Res.x;
                    }
                  }
                }""")).isEqualTo(3);
    }
}
