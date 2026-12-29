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
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates methods that pass their parameters to another method with different types: bridge methods, adapters
 * between functional interfaces and references to functions.
 */
public final class ForwardingUtils {
    private ForwardingUtils() {
    }

    /**
     * Load the parameters of the current method as the arguments of another method. Additional parameters are
     * ignored.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param paramTypes  the parameter types of the current method
     * @param target      the method to call
     * @throws Swc4jByteCodeCompilerException if a parameter cannot be converted
     */
    public static void generateArguments(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            List<String> paramTypes,
            MethodInfo target) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        int[] slots = paramTypes.stream().mapToInt(localVariableTable::allocateTemporary).toArray();
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(target.descriptor());
        int fixedCount = getFixedCount(compiler, paramTypes, target);
        for (int i = 0; i < fixedCount; i++) {
            CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
            ValueConversionUtils.convert(compiler, code, classWriter, ast, paramTypes.get(i), targetTypes.get(i));
        }
        if (fixedCount < targetTypes.size()) {
            String elementType = TypeConversionUtils.getArrayElementType(targetTypes.get(fixedCount));
            CodeGeneratorUtils.loadInt(code, classWriter, paramTypes.size() - fixedCount);
            CodeGeneratorUtils.newArray(code, classWriter, elementType);
            for (int i = fixedCount; i < paramTypes.size(); i++) {
                code.dup();
                CodeGeneratorUtils.loadInt(code, classWriter, i - fixedCount);
                CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
                ValueConversionUtils.convert(compiler, code, classWriter, ast, paramTypes.get(i), elementType);
                CodeGeneratorUtils.storeArrayElement(code, elementType);
            }
        }
    }

    /**
     * Return the result of another method.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param resultType  the return type of the method that was called
     * @param returnType  the return type of the current method
     * @throws Swc4jByteCodeCompilerException if the result cannot be converted
     */
    public static void generateReturn(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String resultType,
            String returnType) throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.ABBR_VOID.equals(returnType)) {
            code.discardTo(0);
        } else if (ConstantJavaType.ABBR_VOID.equals(resultType)) {
            // A function without a result returns undefined
            code.aconst_null();
        } else {
            ValueConversionUtils.convert(compiler, code, classWriter, ast, resultType, returnType);
        }
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(returnType));
    }

    /**
     * Get the number of arguments that are not packed into the array of a rest parameter.
     */
    private static int getFixedCount(ByteCodeCompiler compiler, List<String> paramTypes, MethodInfo target) {
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(target.descriptor());
        int lastIndex = targetTypes.size() - 1;
        boolean isArrayPassed = !target.isVarArgs() || paramTypes.size() == targetTypes.size()
                && TypeConversionUtils.isArrayDescriptor(paramTypes.get(lastIndex))
                && ClassHierarchyUtils.isAssignable(compiler, paramTypes.get(lastIndex), targetTypes.get(lastIndex));
        return isArrayPassed ? targetTypes.size() : lastIndex;
    }

    /**
     * Check if a method can pass its parameters to another method and return its result.
     *
     * @param compiler   the compiler
     * @param paramTypes the parameter types of the method
     * @param returnType the return type of the method
     * @param target     the other method
     * @return true if all types can be converted
     */
    public static boolean isForwardable(
            ByteCodeCompiler compiler, List<String> paramTypes, String returnType, MethodInfo target) {
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(target.descriptor());
        int fixedCount = getFixedCount(compiler, paramTypes, target);
        if (paramTypes.size() < fixedCount) {
            return false;
        }
        int count = fixedCount < targetTypes.size() ? paramTypes.size() : fixedCount;
        for (int i = 0; i < count; i++) {
            String targetType = i < fixedCount ? targetTypes.get(i)
                    : TypeConversionUtils.getArrayElementType(targetTypes.get(fixedCount));
            if (!compiler.getMemberResolver().isConvertible(paramTypes.get(i), targetType)) {
                return false;
            }
        }
        if (ConstantJavaType.ABBR_VOID.equals(returnType)) {
            return true;
        }
        return ConstantJavaType.ABBR_VOID.equals(target.returnType())
                ? !TypeConversionUtils.isPrimitiveType(returnType)
                : compiler.getMemberResolver().isConvertible(target.returnType(), returnType);
    }
}
