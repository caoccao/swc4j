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
