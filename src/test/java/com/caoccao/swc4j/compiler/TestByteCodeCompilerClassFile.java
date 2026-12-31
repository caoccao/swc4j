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

import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import java.io.PrintWriter;
import java.io.StringWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Duration;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.spi.ToolProvider;
import java.util.stream.Collectors;
import java.util.stream.IntStream;

/**
 * Tests for the class files: frames, initializers and limits in compiled programs.
 */
public class TestByteCodeCompilerClassFile extends BaseTestCompilePrograms {
    private static String repeat(String prefix, String middle, String suffix, int count) {
        return prefix.repeat(count) + middle + suffix.repeat(count);
    }

    /**
     * Compile a program whose costs must not grow exponentially.
     */
    private void compileInTime(JdkVersion jdkVersion, String program) {
        org.junit.jupiter.api.Assertions.assertTimeoutPreemptively(
                Duration.ofSeconds(10), () -> compile(jdkVersion, program, false));
    }

    /**
     * Get the table of the local variables of a method from the disassembler.
     */
    private List<String[]> getLocalVariables(JdkVersion jdkVersion, String code, String className, String methodName)
            throws Exception {
        ByteCodeCompiler byteCodeCompiler = ByteCodeCompiler.of(
                ByteCodeCompilerOptions.builder().jdkVersion(jdkVersion).debug(true).build());
        byteCodeCompiler.compile(code);
        Path path = Files.createTempFile("swc4j", ".class");
        StringWriter output = new StringWriter();
        try {
            Files.write(path, byteCodeCompiler.getMemory().getByteCodeMap().get(className));
            ToolProvider.findFirst("javap").orElseThrow()
                    .run(new PrintWriter(output), new PrintWriter(output), "-l", path.toString());
        } finally {
            Files.delete(path);
        }
        String method = output.toString().split(" " + methodName + "\\(")[1];
        return method.substring(method.indexOf("Signature") + 9).split("\n\\s*\n|\n}")[0].strip().lines()
                .map(line -> line.strip().split("\\s+")).toList();
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testArrayTypeBounds(JdkVersion jdkVersion) throws Exception {
        var type = compile(jdkVersion, """
                interface A<T> {}
                interface B<T extends string[]> extends A<T> {}""", false).getClass("B");
        Assertions.assertThat(type.getTypeParameters()[0].getBounds()).hasSize(1);
        Assertions.assertThat(type.getTypeParameters()[0].getBounds()[0].getTypeName()).isEqualTo("java.lang.String[]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testClassesOfParentClassLoader(JdkVersion jdkVersion) throws Exception {
        ClassLoader parentClassLoader = compile(jdkVersion, """
                namespace acme {
                  export class Item {
                    n: int = 1
                  }
                  export class Order {
                    total: int = 1
                  }
                  export function f(): int {
                    return new Order().total
                  }
                }""", false).getClass("acme.Order").getClassLoader();
        // The classes of the program have the same names as the ones of the application, but other members
        Map<String, Integer> programs = Map.of("""
                namespace acme {
                  export class Order {
                    total: int = 5
                    price(): int {
                      return this.total
                    }
                  }
                  export function f(): int {
                    return new Order().price()
                  }
                }""", 5, """
                namespace acme {
                  export class Order {
                    total: int = 6
                    price(): int {
                      return this.total
                    }
                  }
                  export class Big extends Order {
                  }
                  export function f(): int {
                    return new Big().price()
                  }
                }""", 6, """
                namespace acme {
                  export interface Item {
                    n: int
                  }
                  export class Pen implements Item {
                    n: int = 7
                  }
                  export function f(): int {
                    const i: Item = new Pen()
                    return i.n
                  }
                }""", 7);
        for (Map.Entry<String, Integer> entry : programs.entrySet()) {
            ByteCodeRunner byteCodeRunner = ByteCodeCompiler.of(ByteCodeCompilerOptions.builder()
                    .jdkVersion(jdkVersion).parentClassLoader(parentClassLoader).build()).compile(entry.getKey());
            Object result = byteCodeRunner.createStaticRunner("acme.$").invoke("f");
            Assertions.assertThat(result).as(entry.getKey()).isEqualTo(entry.getValue());
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCodeLength(JdkVersion jdkVersion) throws Exception {
        String template = "export function f(): int { let i: int = 0; %s return i }";
        // Every statement has 4 bytes, and a method cannot have more than 65,535
        Assertions.assertThat(run(jdkVersion, "$", template.formatted("i = i + 1;".repeat(16382)))).isEqualTo(16382);
        assertNotCompilable(jdkVersion, template.formatted("i = i + 1;".repeat(16383)));
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCommonSuperclasses(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Base {
                    n(): int {
                      return 4;
                    }
                  }
                  export class Child extends Base {}
                  export class Other extends Base {}
                  export class Test {
                    f(): int {
                      let b: Base = new Child();
                      if (false)b = new Other();
                      return b.n();
                    }
                  }
                }""")).isEqualTo(4);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Base {
                    n(): int {
                      return 4;
                    }
                  }
                  export class Child extends Base {}
                  export class Other extends Base {}
                  export class Test {
                    f(): int {
                      let b: Base = true?new Child(): new Other();
                      return b.n();
                    }
                  }
                }""")).isEqualTo(4);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testConstantPoolLimit(JdkVersion jdkVersion) {
        // Each number needs two of the 65,535 entries
        String code = IntStream.range(0, 40).mapToObj(i -> "export function f" + i + "(): double { let s: double = 0; "
                + IntStream.range(i * 900, (i + 1) * 900).mapToObj(j -> "s += " + j + ".5;").collect(Collectors.joining())
                + " return s }").collect(Collectors.joining("\n"));
        Assertions.assertThatThrownBy(() -> compile(jdkVersion, code, false))
                .isInstanceOf(Swc4jByteCodeCompilerException.class)
                .hasMessageContaining("The constant pool of class $ has 65536 entries, but the limit is 65535");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDebugVariables(JdkVersion jdkVersion) throws Exception {
        List<String[]> rows = getLocalVariables(jdkVersion, """
                export function f(a: int): int {
                  if (a > 0) {
                    let x: int = 1
                    a += x
                  } else {
                    let x: String = "s"
                    a += x.length
                  }
                  let y: int = 0
                  const g = (): void => { y = 5 }
                  g()
                  return a + y
                }""", "$", "f");
        // The columns are the start, the length, the slot, the name and the type
        Assertions.assertThat(rows.stream().map(row -> row[3] + ":" + row[4]).toList()).containsExactlyInAnyOrder(
                "x:I", "x:Ljava/lang/String;", "a:I", "g:Ljava/lang/Runnable;", "y$holder:[I");
        List<String[]> blockRows = rows.stream().filter(row -> "x".equals(row[3])).toList();
        Assertions.assertThat(Integer.parseInt(blockRows.get(0)[0]) + Integer.parseInt(blockRows.get(0)[1]))
                .isLessThanOrEqualTo(Integer.parseInt(blockRows.get(1)[0]));
        Assertions.assertThat(getLocalVariables(jdkVersion, """
                export class A {
                  x: int = 1
                  f(a: int): int {
                    return this.x + a
                  }
                }""", "A", "f").stream().map(row -> row[2] + row[3])).containsExactlyInAnyOrder("0this", "1a");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDeeplyNestedCode(JdkVersion jdkVersion) {
        StringBuilder tupleTypes = new StringBuilder("type T0 = int;\n");
        StringBuilder unionTypes = new StringBuilder("type T0 = int;\n");
        StringBuilder variables = new StringBuilder("let v0 = 0;\n");
        StringBuilder assignments = new StringBuilder();
        for (int i = 1; i <= 200; i++) {
            tupleTypes.append("type T%d = [T%d, T%d];\n".formatted(i, i - 1, i - 1));
            unionTypes.append("type T%d = T%d | T%d | String;\n".formatted(i, i - 1, i - 1));
            variables.append("let v%d = 0;\n".formatted(i));
            assignments.append("v%d = v%d;\n".formatted(i - 1, i));
        }
        String function = """
                export function f(): Object {
                  const a = [0];
                  let x = 0;
                  %s;
                  return x
                }""";
        List<String> programs = List.of(
                function.formatted(repeat("a[", "0", "]", 40) + " = 1"),
                function.formatted(repeat("a[", "0", "]", 40) + " += 1"),
                function.formatted(repeat("a[", "0", "]++", 40)),
                tupleTypes + function.formatted("const g = (t: T200): int => 1"),
                unionTypes + function.formatted("const g = (t: T200): int => 1"),
                function.formatted(variables + assignments.toString().repeat(2) + "v200 = 1.5; x = v0"),
                // A function needs one class for all copies of the blocks
                function.formatted(repeat("try { x = 1 } finally { const h = () => {", "x = 2", "}; h() }", 14)));
        for (String program : programs) {
            Assertions.assertThatCode(() -> compileInTime(jdkVersion, program)).as(program).doesNotThrowAnyException();
        }
        // Each level doubles the size of the code
        for (int depth : new int[]{16, 60}) {
            String program = function.formatted(repeat("try { x = 1 } finally {", "x = 2", "}", depth));
            Assertions.assertThatThrownBy(() -> compileInTime(jdkVersion, program))
                    .isInstanceOf(Swc4jByteCodeCompilerException.class)
                    .hasStackTraceContaining("each exit from a 'try' statement has a copy of the 'finally' block");
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testExpandedGenericParents(JdkVersion jdkVersion) throws Exception {
        var type = compile(jdkVersion, """
                interface A<T, U = T> {}
                interface B extends A<string>, A<string, string> {}""", false).getClass("B");
        Assertions.assertThat(type.getGenericInterfaces()).hasSize(1);
        Assertions.assertThat(type.getGenericInterfaces()[0].getTypeName()).isEqualTo("A<java.lang.String, java.lang.String>");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFramesOfConstructorsAndFieldInitializers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "A", """
                class A {
                  x: int = 1;
                  constructor() {
                    if (this.x>0) this.x = 2;
                  }
                  f(): int {
                    return this.x;
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "A", """
                class A {
                  x: int = true?2: 3;
                  f(): int {
                    return this.x;
                  }
                }""")).isEqualTo(2);
        Assertions.assertThat(run(jdkVersion, "A", """
                class A {
                  x: int = 1;
                  constructor() {
                    try {
                      throw new Error("b")
                    } catch (e) {
                      this.x = 3;
                    }
                  }
                  f(): int {
                    return this.x;
                  }
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testFramesOfDefaultArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(x: int = true?3: 2): int {
                  return x
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "A", """
                class A {
                  g(x: int = true?3: 2): int {
                    return x;
                  }
                  f(): int {
                    return this.g();
                  }
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Test {
                    #g(x: int = true?3: 2): int {
                      return x;
                    }
                    f(): int {
                      return this.#g();
                    }
                  }
                }""")).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericArrayComponents(JdkVersion jdkVersion) throws Exception {
        var type = compile(jdkVersion, """
                interface A<T> {}
                interface B<U> extends A<U[]> {}""", false).getClass("B");
        Assertions.assertThat(type.getGenericInterfaces()).hasSize(1);
        Assertions.assertThat(type.getGenericInterfaces()[0].getTypeName()).isEqualTo("A<U[]>");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericSignatures(JdkVersion jdkVersion) throws Exception {
        Map<String, Class<?>> bounds = Map.of(
                "T", Object.class, "T extends string", String.class, "T extends int", Integer.class,
                "T extends java.lang.Runnable", Runnable.class);
        for (Map.Entry<String, Class<?>> entry : bounds.entrySet()) {
            Class<?> clazz = compile(
                    jdkVersion, "export interface G<" + entry.getKey() + "> { g(): T }", false).getClass("G");
            Assertions.assertThat(clazz.getTypeParameters()[0].getBounds())
                    .as(entry.getKey()).containsExactly(entry.getValue());
        }
        ByteCodeRunner byteCodeRunner = compile(jdkVersion, """
                interface P {}
                export interface Q<A> { q(): A }
                export interface G<T extends P, U extends T> extends Q<T> { g(): U }""", false);
        Class<?> clazz = byteCodeRunner.getClass("G");
        Assertions.assertThat(clazz.getTypeParameters()[0].getBounds())
                .containsExactly(byteCodeRunner.getClass("P"));
        Assertions.assertThat(clazz.getTypeParameters()[1].getBounds())
                .containsExactly(clazz.getTypeParameters()[0]);
        Assertions.assertThat(clazz.getGenericInterfaces()[0]).hasToString("Q<T>");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testGenericSignaturesOfParents(JdkVersion jdkVersion) throws Exception {
        Map<String, String> parents = Map.of(
                "interface A<T> {} interface B<T> extends A<void> {}", "A<java.lang.Void>",
                "interface A<T, U = string> {} interface B<T> extends A<T> {}", "A<T, java.lang.String>",
                "interface A<T, U = Array<T>> {} interface B<T> extends A<T> {}", "A<T, java.util.List<T>>",
                "interface A<T> {} interface B<T> extends A<A<T>> {}", "A<A<T>>",
                "interface B<T> extends A<A<T>> {} interface A<T> {}", "A<A<T>>",
                "interface A<T> {} class C<T> {} interface B<T> extends A<C<T>> {}", "A<C>",
                "interface A<T> {} interface B extends A<string> {}", "A<java.lang.String>",
                "interface A<T> {} interface B extends A<int[]> {}", "A<int[]>");
        for (Map.Entry<String, String> entry : parents.entrySet()) {
            Class<?> clazz = compile(jdkVersion, entry.getKey(), false).getClass("B");
            Assertions.assertThat(clazz.getGenericInterfaces()[0]).as(entry.getKey()).hasToString(entry.getValue());
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterfaceCallsWithWideArguments(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface Action {
                    g(v: long): long;
                  }
                  export class Acc implements Action {
                    g(v: long): long {
                      return v;
                    }
                  }
                  export class Test {
                    f(): long {
                      let a: Action = new Acc();
                      let l: long = 3;
                      return a.g(l);
                    }
                  }
                }""")).isEqualTo(3L);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface Action {
                    g(v: double): double;
                  }
                  export class Acc implements Action {
                    g(v: double): double {
                      return v;
                    }
                  }
                  export class Test {
                    f(): Double {
                      let a: Action = new Acc();
                      let l: double = 3.5;
                      return a?.g(l);
                    }
                  }
                }""")).isEqualTo(3.5D);
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export interface Action {
                    g(v: double): double;
                  }
                  export class Acc implements Action {
                    g(v: double): double {
                      return v;
                    }
                  }
                  export class Test {
                    f(): double {
                      let a: Action = new Acc();
                      let l: double = 3.5;
                      return a.g(l);
                    }
                  }
                }""")).isEqualTo(3.5D);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLongJumps(JdkVersion jdkVersion) throws Exception {
        String longBody = "r = r + i;".repeat(9000);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  let r: int = 0;
                  if (r > 0) { %s }
                  while (i < 3) {
                    if (i > 5) continue;
                    i++;
                  }
                  return i;
                }""".formatted(longBody))).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  let i: int = 0;
                  let r: int = 0;
                  for (;;) {
                    try {
                      if (i == 5) { %s } else if (i > 1) break;
                    } finally {
                      i++;
                    }
                  }
                  return i;
                }""".formatted(longBody))).isEqualTo(3);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLoopsAtStartOfFunctions(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(n: int): int {
                  while (n>0) {
                    const half = n/2;
                    n--
                  }
                  return n
                }
                export function f(): int {
                  return g(3)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                function take(q: Array<string>): string {
                  while (q.length>1) {
                    const x = q.shift()!;
                    q.push(x+"");
                    if (x === "a")return q.join("")
                  }
                  return ""
                }
                export function f(): string {
                  return take(["a", "b"])
                }""")).isEqualTo("ba");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Queue {
                  jobs: Array<() => void> = [];
                  run(): void {
                    while (this.jobs.length>0) {
                      const job = this.jobs.shift()!;
                      job()
                    }
                  }
                }
                export function f(): int {
                  let n: int = 0;
                  const q = new Queue();
                  q.jobs.push(() => {
                    n += 1
                  });
                  q.jobs.push(() => {
                    n += 2
                  });
                  q.run();
                  return n
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                function sum(l: Array<int>, i: int): int {
                  for (;i<l.length;i++) {
                    const x: int = l[i];
                    l[0] = l[0]+x
                  }
                  return l[0]
                }
                export function f(): int {
                  return sum([1, 2, 3], 1)
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(n: int): int {
                  do {
                    const s = "a";
                    n--
                  } while (n>0);
                  return n
                }
                export function f(): int {
                  return g(3)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                const g = (n: int): int => {
                  while (n>0) {
                    const s = "a";
                    n--
                  }
                  return n
                };
                export function f(): int {
                  return g(3)
                }""")).isEqualTo(0);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(n: int): int {
                  while (true) {
                    for (const x of [1, 2]) {
                      n++;
                      if (n>2)return n
                    }
                  }
                }
                export function f(): int {
                  return g(0)
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                class T {
                  static n: int = 3;
                  static m: int = 0;
                  static add(): void {
                    while (T.n>0) {
                      const q: int = T.n;
                      T.n--;
                      T.m += q
                    }
                  }
                }
                export function f(): int {
                  T.add();
                  return T.m
                }""")).isEqualTo(6);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(q: Array<number>): number {
                  while (q.length>1) {
                    const a = q.shift()!, b = q.shift()!;
                    q.push(a+b)
                  }
                  return q[0]
                }
                export function f(): Object {
                  return g([1, 2, 3, 4.5])
                }""")).isEqualTo(10.5D);
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(n: number): string {
                  for (;;) {
                    const s = "x"+n;
                    try {
                      if (n>2)return s;
                      n++
                    } finally {
                      n++
                    }
                  }
                }
                export function f(): Object {
                  return g(0)
                }""")).isEqualTo("x4");
        Assertions.assertThat(run(jdkVersion, "$", """
                function g(s: string): string {
                  do {
                    const c = s[0];
                    if (c === " ")s = s.slice(1);
                    else return s
                  } while (true)
                }
                export function f(): Object {
                  return g("  ab")
                }""")).isEqualTo("ab");
        Assertions.assertThat(run(jdkVersion, "$", """
                function gcd(a: number, b: number): number {
                  while (b) {
                    const t = b;
                    b = a%b;
                    a = t
                  }
                  return a
                }
                export function f(): Object {
                  return [gcd(12, 18), gcd(7, 3)]
                }""")).hasToString("[6.0, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function bs(a: Array<number>, x: number): number {
                  let lo = 0, hi = a.length-1;
                  while (lo <= hi) {
                    const m = (lo+hi)>>1;
                    if (a[m] === x)return m;
                    if (a[m]<x)lo = m+1;
                    else hi = m-1
                  }
                  return -1
                }
                function bs2(a: Array<number>, x: number, lo: number, hi: number): number {
                  while (lo <= hi) {
                    const m = (lo+hi)>>>1;
                    if (a[m] === x)return m;
                    if (a[m]<x)lo = m+1;
                    else hi = m-1
                  }
                  return ~lo
                }
                export function f(): Object {
                  return [bs([1, 3, 5, 7], 5), bs([1], 2), bs2([1, 3, 5], 4, 0, 2), bs2([1, 3, 5], 3, 0, 2)]
                }""")).hasToString("[2.0, -1.0, -3.0, 1.0]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testManyVariables(JdkVersion jdkVersion) throws Exception {
        String declarations = IntStream.range(0, 300).mapToObj("let v%1$d: long = %1$d;"::formatted).collect(Collectors.joining());
        String additions = IntStream.range(0, 300).mapToObj("s += v%d;"::formatted).collect(Collectors.joining());
        Assertions.assertThat(run(jdkVersion, "$", "export function f(): long {" + declarations
                + "let s: long = 0;" + additions + "return s }")).isEqualTo(44850L);
        Assertions.assertThat(run(jdkVersion, "$", "export function f(): int {" + declarations
                + "let k: int = 299; k++; const g = (): int => ++k; return g() }")).isEqualTo(301);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMessagesWithSourceText(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                class A {
                  x: int = 1
                }
                export function f(): int {
                  const a = new A();
                  a[1] = 2;
                  return a.x
                }""");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testMessagesWithoutInternalNames(JdkVersion jdkVersion) {
        assertNotCompilable(jdkVersion, """
                import {AutoCloseable} from 'java.lang';
                let s = "";
                class R implements AutoCloseable {
                  close(): void {
                    s += "0"
                  }
                }
                export function f(): string {
                  for (using r of [new R()]) {}
                  return s
                }""", "A using declaration is not supported as a loop variable");
        assertNotCompilable(jdkVersion, """
                export function f(): int {
                  function g(x: int): int {
                    return x+1
                  }
                  return g(2)
                }""", "Functions inside of functions are not supported");
        assertNotCompilable(jdkVersion, """
                function g(x: number) {
                  return "i"
                }
                function g(x: double) {
                  return "d"
                }
                export function f(): Object {
                  return g(1)
                }""", "Failed to generate method 'g': Duplicate method g(double): String in class $");
        assertNotCompilable(jdkVersion, """
                class A {
                  g(x: number) {
                    return "i"
                  }
                  g(x: double) {
                    return "d"
                  }
                }
                export function f(): Object {
                  return new A().g(1)
                }""", "Failed to generate method 'g': Duplicate method g(double): String in class A");
        assertNotCompilable(jdkVersion, """
                class A {
                  constructor(x: number) {}
                  constructor(x: double) {}
                }
                export function f(): Object {
                  return new A(1)
                }""", "Failed to generate method '<init>': Duplicate method <init>(double): void in class A");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  return -"a"
                }""", "Unary - is not supported for type: String");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  return "a"()
                }""", "Call expression not yet supported: the type of the callee is String");
        assertNotCompilable(jdkVersion, """
                export function f(): Object {
                  const s = "a";
                  return s?.foo
                }""", "Cannot resolve member 'foo' on type String");
        assertNotCompilable(jdkVersion, """
                interface I {
                  name: string
                }
                class A implements I {}
                export function f(): Object {
                  return 1
                }""", "Class A is not abstract and does not implement getName(): String of I");
        assertNotCompilable(jdkVersion, """
                import {Comparator} from 'java.util';
                class A implements Comparator<int> {}
                export function f(): Object {
                  return 1
                }""", "Class A is not abstract and does not implement compare(Object, Object): int of java.util.Comparator");
        assertNotCompilable(jdkVersion, """
                class A {
                  g(x: int) {}
                }
                export function f(): Object {
                  return new A().g("a", [1], {}, null, undefined, (x) => x)
                }""", "Method not found: A.g with argument types [String, ArrayList, LinkedHashMap, null, undefined, function]");
        assertNotCompilable(jdkVersion, """
                class A {
                  constructor(x: int) {}
                }
                export function f(): Object {
                  return new A("a", [1], {})
                }""", "Constructor not found: A with argument types [String, ArrayList, LinkedHashMap]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testParameterSlots(JdkVersion jdkVersion) throws Exception {
        for (int count : new int[]{127, 128}) {
            String params = IntStream.range(0, count).mapToObj("v%d: long"::formatted).collect(Collectors.joining(", "));
            String args = String.join(", ", Collections.nCopies(count, "1"));
            // A long has 2 slots, and a method has 255 with the receiver
            String function = "export function g(" + params + "): int { return 7 } export function f(): int { return g(" + args + ") }";
            String method = "namespace n { export class Test { g(" + params + "): int { return 7 } f(): int { return this.g(" + args + ") } } }";
            if (count == 127) {
                Assertions.assertThat(run(jdkVersion, "$", function)).isEqualTo(7);
                Assertions.assertThat(run(jdkVersion, "n.Test", method)).isEqualTo(7);
            } else {
                assertNotCompilable(jdkVersion, function);
                assertNotCompilable(jdkVersion, method);
            }
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReusedCompiler(JdkVersion jdkVersion) throws Exception {
        List<String> programs = List.of("""
                class A {
                  s: string = "a";
                  n = this.s.length
                }
                export function f(): Object {
                  return new A().n+1
                }""", """
                class A {
                  k: int = 1;
                  g = (x: int) => x+this.k
                }
                export function f(): Object {
                  return new A().g(3)
                }""", """
                let sum = 0;
                export function f(): Object {
                  sum += 1.5;
                  return sum
                }""", """
                export function f(): Object {
                  const e = unknown;
                  return e
                }""");
        List<Object> results = Arrays.asList(2, 4, 1.5D, null);
        ByteCodeCompiler byteCodeCompiler = ByteCodeCompiler.of(
                ByteCodeCompilerOptions.builder().jdkVersion(jdkVersion).build());
        for (int i = 0; i < 3; i++) {
            for (int j = 0; j < programs.size(); j++) {
                String program = programs.get(j);
                if (results.get(j) == null) {
                    // An error does not change how the next program is compiled
                    Assertions.assertThatThrownBy(() -> byteCodeCompiler.compile(program))
                            .isInstanceOf(Swc4jByteCodeCompilerException.class)
                            .hasMessageContaining("Unresolved identifier: unknown");
                } else {
                    Assertions.assertThat(byteCodeCompiler.compile(program).getClass("$").getMethod("f").invoke(null))
                            .as(program).isEqualTo(results.get(j));
                }
            }
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testStackTraces(JdkVersion jdkVersion) throws Exception {
        // The first element of the stack trace has the line of the division
        Map<String, Integer> programs = Map.of("""
                export function f(): int {
                  let x: int = 0
                  const g = (): int =>
                    1 / x
                  return g()
                }""", 4, """
                export function f(): int {
                  let x: int = 0
                  for (let i: int = 0;
                    i < 3;
                    i = 1 / x) {
                    x += 0
                  }
                  return 1
                }""", 5, """
                export function f(): int {
                  let x: int = 0
                  for (let i: int = 0;
                    i < 1 / x;
                    i++) {
                    x += 0
                  }
                  return 1
                }""", 4, """
                class A {
                  x: int = 0
                  y: int =
                    1 / this.x
                }
                export function f(): int {
                  return new A().y
                }""", 4, """
                function g(a: int,
                  b: int = 1 / a): int {
                  return b
                }
                export function f(): int {
                  return g(0)
                }""", 2);
        for (Map.Entry<String, Integer> entry : programs.entrySet()) {
            Throwable throwable = Assertions.catchThrowable(() ->
                    compile(jdkVersion, entry.getKey(), true).getClass("$").getMethod("f").invoke(null)).getCause();
            Assertions.assertThat(throwable).as(entry.getKey()).isInstanceOf(ArithmeticException.class);
            Assertions.assertThat(throwable.getStackTrace()[0].getFileName()).isEqualTo("$.ts");
            Assertions.assertThat(throwable.getStackTrace()[0].getLineNumber())
                    .as(entry.getKey()).isEqualTo(entry.getValue());
        }
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testUninitializedObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): String {
                  let x: boolean = true;
                  return new String(x?"x": "y")
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "n.Test", """
                namespace n {
                  export class Acc {
                    constructor(public x: int) {}
                  }
                  export class Test {
                    f(): int {
                      let v: boolean = true;
                      let a: Acc = new Acc(v?2: 3);
                      return a.x;
                    }
                  }
                }""")).isEqualTo(2);
    }
}
