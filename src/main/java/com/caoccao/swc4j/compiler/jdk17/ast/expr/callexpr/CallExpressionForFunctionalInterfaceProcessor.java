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
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.memory.ScopedFunctionalInterfaceRegistry.SamMethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates the calls of functions that are values, such as arrow functions in variables.
 */
public final class CallExpressionForFunctionalInterfaceProcessor {
    private final ByteCodeCompiler compiler;

    /**
     * Constructs a new CallExpressionForFunctionalInterfaceProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForFunctionalInterfaceProcessor(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Generate a call of a function, which is on the stack.
     *
     * @param code                the code builder
     * @param classWriter         the class writer
     * @param ast                 the call
     * @param interfaceDescriptor the type of the function
     * @param args                the arguments
     * @throws Swc4jByteCodeCompilerException if the function does not take the arguments
     */
    public void generateCall(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String interfaceDescriptor,
            List<Swc4jAstExprOrSpread> args) throws Swc4jByteCodeCompilerException {
        String interfaceName = TypeConversionUtils.descriptorToInternalName(interfaceDescriptor);
        SamMethodInfo samInfo = compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(interfaceName);
        List<String> argTypes = CallUtils.inferArgumentTypes(compiler, args, "function calls");
        List<String> paramTypes = samInfo.paramTypes();
        int paramCount = paramTypes.size();
        String lastParamType = paramCount == 0 ? null : paramTypes.get(paramCount - 1);
        String restType = TypeConversionUtils.isArrayDescriptor(lastParamType) ? lastParamType : null;
        if (restType != null && args.size() == paramCount
                && isArray(args.get(paramCount - 1).getExpr(), argTypes.get(paramCount - 1), restType)) {
            restType = null; // The array is an argument of its own
        } else if (restType == null && paramCount == 1 && args.size() > 1
                && ConstantJavaType.LJAVA_LANG_OBJECT.equals(lastParamType)) {
            // A function that takes any object can take all arguments
            restType = ConstantJavaType.ARRAY_LJAVA_LANG_OBJECT;
        }
        if (restType == null && args.size() > paramCount) {
            throw getException(ast, "Expected " + paramCount + " arguments but got " + args.size());
        }
        int fixedCount = restType == null ? paramCount : paramCount - 1;
        for (int i = 0; i < fixedCount; i++) {
            String paramType = paramTypes.get(i);
            if (i < args.size()) {
                compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(i).getExpr(), paramType);
            } else if (restType != null) {
                throw getException(ast, "Expected at least " + fixedCount + " arguments but got " + args.size());
            } else if (TypeConversionUtils.isPrimitiveType(paramType)) {
                throw getException(ast, "Missing primitive argument at index " + i + " for " + interfaceName);
            } else {
                code.aconst_null();
            }
        }
        if (restType != null) {
            CodeGeneratorUtils.generateVarargsArray(compiler, code, classWriter, CallUtils.getExprs(args), Math.min(fixedCount, args.size()),
                    TypeConversionUtils.getArrayElementType(restType));
        }
        CallUtils.generateInterfaceCall(
                code, classWriter, interfaceName, samInfo.methodName(), samInfo.methodDescriptor());
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the type of the result of a function.
     *
     * @param type the type of the function
     * @return the descriptor, or null if the type is not the one of a function
     */
    public String getReturnType(String type) {
        return compiler.getMemory().getScopedFunctionalInterfaceRegistry().getReturnType(type);
    }

    private boolean isArray(ISwc4jAstExpr expr, String argType, String arrayType) {
        String elementType = TypeConversionUtils.getArrayElementType(arrayType);
        return arrayType.equals(argType) || CodeBuilder.TYPE_NULL.equals(argType)
                || AstUtils.stripParentheses(expr) instanceof Swc4jAstArrayLit
                && !TypeConversionUtils.isArrayDescriptor(elementType)
                && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(elementType);
    }
}
