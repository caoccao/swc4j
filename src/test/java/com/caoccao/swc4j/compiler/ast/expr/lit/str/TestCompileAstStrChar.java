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

package com.caoccao.swc4j.compiler.ast.expr.lit.str;

import com.caoccao.swc4j.compiler.BaseTestCompileSuite;
import com.caoccao.swc4j.compiler.JdkVersion;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

import static org.assertj.core.api.Assertions.assertThat;


/**
 * Tests for string-to-char conversion.
 * Phase 4: char Conversion (10 tests)
 */
public class TestCompileAstStrChar extends BaseTestCompileSuite {

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharConstAssignment(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      const c: char = 'X'
                      return c
                    }
                  }
                }""");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo('X');
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharDigit(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return '5'
                    }
                  }
                }""");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo('5');
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharEmptyString(JdkVersion jdkVersion) {
        Assertions.assertThatThrownBy(() -> getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return ''
                    }
                  }
                }"""))
                .isInstanceOf(Swc4jByteCodeCompilerException.class)
                .hasMessageContaining("exactly one UTF-16 unit");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharLowercase(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return 'z'
                    }
                  }
                }""");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo('z');
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharMultiCharacterString(JdkVersion jdkVersion) {
        Assertions.assertThatThrownBy(() -> getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return 'ABC'
                    }
                  }
                }"""))
                .isInstanceOf(Swc4jByteCodeCompilerException.class)
                .hasMessageContaining("exactly one UTF-16 unit");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharSingleCharacter(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return 'A'
                    }
                  }
                }""");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo('A');
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharSpace(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return ' '
                    }
                  }
                }""");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo(' ');
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testCharSpecial(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return '@'
                    }
                  }
                }""");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo('@');
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReturnCharWithAnnotationOnConst(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test() {
                      const a: char = 'a'
                      return a
                    }
                  }
                }""");
        Class<?> classA = runner.getClass("com.A");
        assertThat(classA.getName()).isEqualTo("com.A");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo('a');
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReturnCharWithAnnotationOnFunction(JdkVersion jdkVersion) throws Exception {
        var runner = getCompiler(jdkVersion).compile("""
                namespace com {
                  export class A {
                    test(): char {
                      return 'a'
                    }
                  }
                }""");
        assertThat((char) runner.createInstanceRunner("com.A").invoke("test")).isEqualTo('a');
    }
}
