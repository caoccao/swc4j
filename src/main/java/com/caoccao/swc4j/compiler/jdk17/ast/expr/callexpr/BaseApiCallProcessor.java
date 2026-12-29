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

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates the calls of the JavaScript methods that arrays, lists and strings have. The receiver is on the stack,
 * so the same code serves plain calls and optional chains.
 */
abstract class BaseApiCallProcessor {
    /**
     * The compiler.
     */
    protected final ByteCodeCompiler compiler;

    /**
     * Constructs a new BaseApiCallProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    protected BaseApiCallProcessor(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Evaluate the arguments that a method does not use.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param args        the arguments
     * @param startIndex  the index of the first unused argument
     * @throws Swc4jByteCodeCompilerException if an argument cannot be generated
     */
    protected void discardArguments(
            CodeBuilder code, ClassWriter classWriter, List<Swc4jAstExprOrSpread> args, int startIndex)
            throws Swc4jByteCodeCompilerException {
        for (int i = startIndex; i < args.size(); i++) {
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, args.get(i).getExpr());
        }
    }

    /**
     * Generate a call, whose receiver is on the stack.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param call        the target and the arguments of the call
     * @throws Swc4jByteCodeCompilerException if the method or an argument is not supported
     */
    abstract void generateCall(CodeBuilder code, ClassWriter classWriter, ApiCall call)
            throws Swc4jByteCodeCompilerException;

    /**
     * Generate an int argument.
     *
     * @param code         the code builder
     * @param classWriter  the class writer
     * @param args         the arguments
     * @param index        the index of the argument
     * @param defaultValue the value if the argument is absent
     * @throws Swc4jByteCodeCompilerException if the argument is not a number
     */
    protected void generateIntArgument(
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstExprOrSpread> args,
            int index,
            int defaultValue) throws Swc4jByteCodeCompilerException {
        if (index < args.size()) {
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, args.get(index).getExpr(), ConstantJavaType.ABBR_INTEGER);
        } else {
            CodeGeneratorUtils.loadInt(code, classWriter, defaultValue);
        }
    }

    /**
     * Generate a string argument. A value of another type is converted to a string.
     *
     * @param code         the code builder
     * @param classWriter  the class writer
     * @param args         the arguments
     * @param index        the index of the argument
     * @param defaultValue the value if the argument is absent
     * @throws Swc4jByteCodeCompilerException if the argument cannot be generated
     */
    protected void generateStringArgument(
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstExprOrSpread> args,
            int index,
            String defaultValue) throws Swc4jByteCodeCompilerException {
        if (index < args.size()) {
            String type = compiler.getExpressionProcessor().generateValue(
                    code, classWriter, args.get(index).getExpr(), null);
            if (!ConstantJavaType.LJAVA_LANG_STRING.equals(type) && !CodeBuilder.TYPE_NULL.equals(type)) {
                StringApiUtils.convertToString(code, classWriter, type);
            }
        } else {
            code.ldc(classWriter.getConstantPool().addString(defaultValue));
        }
    }

    /**
     * Get the exception for a call that is not supported.
     *
     * @param ast     the call
     * @param message the message
     * @return the exception
     */
    protected Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the type of the result of a method.
     *
     * @param receiverType the type of the receiver
     * @param methodName   the name of the method
     * @return the descriptor, or null if the method is not supported
     */
    abstract String getReturnType(String receiverType, String methodName);

    /**
     * The target and the arguments of a call.
     *
     * @param ast          the call
     * @param receiver     the expression of the receiver, whose value is on the stack
     * @param receiverType the type of the receiver
     * @param methodName   the name of the method
     * @param args         the arguments
     */
    record ApiCall(
            ISwc4jAst ast,
            ISwc4jAstExpr receiver,
            String receiverType,
            String methodName,
            List<Swc4jAstExprOrSpread> args) {
    }
}
