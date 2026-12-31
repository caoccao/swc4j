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

import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;

/**
 * Base for the tests that run the function or the method f of a program.
 */
public abstract class BaseTestCompilePrograms extends BaseTestCompileSuite {
    protected void assertNotCompilable(JdkVersion jdkVersion, String code) {
        Assertions.assertThatThrownBy(() -> compile(jdkVersion, code, false))
                .as(code).isInstanceOf(Swc4jByteCodeCompilerException.class);
    }

    /**
     * Check that a program is reported as wrong.
     *
     * @param jdkVersion the JDK version
     * @param code       the program
     * @param message    a part of the message
     */
    protected void assertNotCompilable(JdkVersion jdkVersion, String code, String message) {
        Assertions.assertThatThrownBy(() -> compile(jdkVersion, code, false))
                .as(code).isInstanceOf(Swc4jByteCodeCompilerException.class).hasMessageContaining(message);
    }

    /**
     * Compile a program and load all of its classes, so that the JVM verifies them.
     *
     * @param jdkVersion the JDK version
     * @param code       the program
     * @param debug      true to add line numbers and local variables to the class files, false to compile the program
     *                   twice with the same compiler
     * @return the runner
     * @throws Exception if the program cannot be compiled or a class is invalid
     */
    protected ByteCodeRunner compile(JdkVersion jdkVersion, String code, boolean debug) throws Exception {
        ByteCodeCompiler byteCodeCompiler = ByteCodeCompiler.of(
                ByteCodeCompilerOptions.builder().jdkVersion(jdkVersion).debug(debug).build());
        if (!debug) {
            // A compiler that is used again must create the same program
            byteCodeCompiler.compile(code);
        }
        ByteCodeRunner byteCodeRunner = byteCodeCompiler.compile(code);
        for (String name : byteCodeCompiler.getMemory().getByteCodeMap().keySet()) {
            byteCodeRunner.getClass(name).getDeclaredMethods();
        }
        return byteCodeRunner;
    }

    /**
     * Run the function or the method f of a program with debug information, and without it by a compiler that is used
     * again.
     *
     * @param jdkVersion the JDK version
     * @param className  the class of f, or $ for a function without a namespace
     * @param code       the program
     * @return the result
     * @throws Exception if the program cannot be compiled or throws an exception
     */
    protected Object run(JdkVersion jdkVersion, String className, String code) throws Exception {
        Object result = run(compile(jdkVersion, code, true), className);
        Assertions.assertThat(run(compile(jdkVersion, code, false), className)).as(code).isEqualTo(result);
        return result;
    }

    private Object run(ByteCodeRunner byteCodeRunner, String className) throws Exception {
        Class<?> clazz = byteCodeRunner.getClass(className);
        Method method = clazz.getDeclaredMethod("f");
        method.setAccessible(true);
        Object instance = Modifier.isStatic(method.getModifiers()) ? null : clazz.getDeclaredConstructor().newInstance();
        try {
            return method.invoke(instance);
        } catch (InvocationTargetException e) {
            throw e.getCause() instanceof Exception exception ? exception : e;
        }
    }
}
