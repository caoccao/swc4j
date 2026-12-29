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

import java.util.Collections;
import java.util.stream.Collectors;
import java.util.stream.IntStream;

/**
 * Tests for the class files: frames, initializers and limits in compiled programs.
 */
public class TestByteCodeCompilerClassFile extends BaseTestCompilePrograms {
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
