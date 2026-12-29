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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Loads the value of this: the receiver of a method, the captured receiver in an arrow function, or the class
 * itself in a static method.
 */
public final class ThisUtils {
    private ThisUtils() {
    }

    /**
     * Get the type of this.
     *
     * @param compiler the compiler
     * @return the descriptor
     */
    public static String getThisType(ByteCodeCompiler compiler) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String internalName = context.getLexicalClassInternalName();
        if (internalName == null) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        return context.isStaticContext() ? ConstantJavaType.LJAVA_LANG_CLASS : "L" + internalName + ";";
    }

    /**
     * Pushes the value of this.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @throws Swc4jByteCodeCompilerException if this is used before the constructor calls super()
     */
    public static void loadThis(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        CapturedVariable capturedThis = context.getCapturedVariable("this");
        if (context.isStaticContext() && context.getLexicalClassInternalName() != null) {
            code.ldc(classWriter.getConstantPool().addClass(context.getLexicalClassInternalName()));
        } else if (capturedThis != null) {
            VariableUtils.loadCapturedField(compiler, code, classWriter, capturedThis);
        } else {
            if (code.getThisState() != CodeBuilder.ThisState.INITIALIZED) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                        "A constructor has to call super() before it uses this");
            }
            code.aload(0);
        }
    }
}
