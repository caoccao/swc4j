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
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates the calls of the JavaScript methods of Java arrays.
 */
public final class CallExpressionForArrayProcessor extends BaseApiCallProcessor {
    private static final String ARRAY_API_UTILS =
            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_API_UTILS;

    /**
     * Constructs a new CallExpressionForArrayProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForArrayProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static String getArrayTypeName(String arrayDescriptor) {
        if (arrayDescriptor == null || !arrayDescriptor.startsWith(ConstantJavaType.ARRAY_PREFIX)) {
            return "unknown array type";
        }

        int dimensions = 0;
        int index = 0;
        while (index < arrayDescriptor.length() && arrayDescriptor.charAt(index) == ConstantJavaType.CHAR_ARRAY) {
            dimensions++;
            index++;
        }

        String brackets = "[]".repeat(dimensions);

        if (index >= arrayDescriptor.length()) {
            return "array" + brackets;
        }

        char typeChar = arrayDescriptor.charAt(index);
        String elementType = switch (typeChar) {
            case ConstantJavaType.CHAR_BOOLEAN -> ConstantJavaType.PRIMITIVE_BOOLEAN;
            case ConstantJavaType.CHAR_BYTE -> ConstantJavaType.PRIMITIVE_BYTE;
            case ConstantJavaType.CHAR_CHARACTER -> ConstantJavaType.PRIMITIVE_CHAR;
            case ConstantJavaType.CHAR_SHORT -> ConstantJavaType.PRIMITIVE_SHORT;
            case ConstantJavaType.CHAR_INTEGER -> ConstantJavaType.PRIMITIVE_INT;
            case ConstantJavaType.CHAR_LONG -> ConstantJavaType.PRIMITIVE_LONG;
            case ConstantJavaType.CHAR_FLOAT -> ConstantJavaType.PRIMITIVE_FLOAT;
            case ConstantJavaType.CHAR_DOUBLE -> ConstantJavaType.PRIMITIVE_DOUBLE;
            case ConstantJavaType.CHAR_REFERENCE -> {
                // Reference type - extract class name
                int semicolonIndex = arrayDescriptor.indexOf(';', index);
                if (semicolonIndex > index) {
                    String className = arrayDescriptor.substring(index + 1, semicolonIndex);
                    // Get simple class name (after last /)
                    int lastSlash = className.lastIndexOf('/');
                    yield lastSlash >= 0 ? className.substring(lastSlash + 1) : className;
                }
                yield "Object";
            }
            default -> "unknown";
        };

        return elementType + brackets;
    }

    private static boolean isSupportedElementType(String elementType) {
        if (elementType == null) {
            return false;
        }
        if (!TypeConversionUtils.isPrimitiveType(elementType)) {
            // Reference element types are handled through the Object[] overloads
            return true;
        }
        return ConstantJavaType.ABBR_INTEGER.equals(elementType)
                || ConstantJavaType.ABBR_DOUBLE.equals(elementType)
                || ConstantJavaType.ABBR_BOOLEAN.equals(elementType);
    }

    @Override
    void generateCall(CodeBuilder code, ClassWriter classWriter, ApiCall call) throws Swc4jByteCodeCompilerException {
        String methodName = call.methodName();
        String elementType = TypeConversionUtils.getArrayElementType(call.receiverType());
        String arrayTypeName = getArrayTypeName(call.receiverType());
        if (!isSupportedElementType(elementType)) {
            throw getException(call.ast(), "Method '" + methodName + "()' is not supported on arrays of " + arrayTypeName
                    + ". The array methods are implemented for int, double, boolean and "
                    + "reference element types; convert the array or use a List instead.");
        }
        List<Swc4jAstExprOrSpread> args = call.args();
        // The methods for references take arrays of objects
        String valueType = TypeConversionUtils.isPrimitiveType(elementType)
                ? elementType : ConstantJavaType.LJAVA_LANG_OBJECT;
        String arrayType = ConstantJavaType.ARRAY_PREFIX + valueType;
        int usedCount = 0;
        switch (methodName) {
            case ConstantJavaMethod.METHOD_FILL -> {
                if (!args.isEmpty()) {
                    // The value needs to fit into the array
                    compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(0).getExpr(), elementType);
                    generateIntArgument(code, classWriter, args, 1, 0);
                    generateIntArgument(code, classWriter, args, 2, Integer.MAX_VALUE);
                    invokeHelper(code, classWriter, methodName, arrayType + valueType + "II", arrayType);
                    usedCount = 3;
                }
            }
            case ConstantJavaMethod.METHOD_INCLUDES, ConstantJavaMethod.METHOD_INDEX_OF,
                    ConstantJavaMethod.METHOD_LAST_INDEX_OF -> {
                boolean isIncludes = ConstantJavaMethod.METHOD_INCLUDES.equals(methodName);
                if (args.isEmpty()) {
                    code.pop();
                    code.iconst(isIncludes ? 0 : -1);
                } else {
                    compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(0).getExpr(), valueType);
                    generateIntArgument(code, classWriter, args, 1,
                            ConstantJavaMethod.METHOD_LAST_INDEX_OF.equals(methodName) ? Integer.MAX_VALUE : 0);
                    invokeHelper(code, classWriter, methodName, arrayType + valueType + "I",
                            isIncludes ? ConstantJavaType.ABBR_BOOLEAN : ConstantJavaType.ABBR_INTEGER);
                    usedCount = 2;
                }
            }
            case ConstantJavaMethod.METHOD_JOIN -> {
                generateStringArgument(code, classWriter, args, 0, ",");
                invokeHelper(code, classWriter, methodName, arrayType + ConstantJavaType.LJAVA_LANG_STRING,
                        ConstantJavaType.LJAVA_LANG_STRING);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_REVERSE, ConstantJavaMethod.METHOD_TO_REVERSED ->
                    invokeHelper(code, classWriter, methodName, arrayType, arrayType);
            case ConstantJavaMethod.METHOD_SORT, ConstantJavaMethod.METHOD_TO_SORTED -> {
                if (args.isEmpty() && !ConstantJavaType.ABBR_BOOLEAN.equals(elementType)) {
                    invokeHelper(code, classWriter, methodName, arrayType, arrayType);
                } else {
                    // The function decides the order for all element types
                    generateFunctionArgument(code, classWriter, args, 0, COMPARISON);
                    invokeHelper(code, classWriter, methodName + "Elements",
                            ConstantJavaType.LJAVA_LANG_OBJECT + COMPARISON, ConstantJavaType.LJAVA_LANG_OBJECT);
                    usedCount = 1;
                }
            }
            case ConstantJavaMethod.METHOD_TO_STRING ->
                    invokeHelper(code, classWriter, methodName, arrayType, ConstantJavaType.LJAVA_LANG_STRING);
            default -> throw getException(call.ast(), "Method '" + methodName + "()' is not supported on Java arrays ("
                    + arrayTypeName + "). Java arrays only support: .length property and index access arr[i].");
        }
        discardArguments(code, classWriter, args, usedCount);
    }

    @Override
    String getReturnType(String receiverType, String methodName) {
        return switch (methodName) {
            case ConstantJavaMethod.METHOD_FILL, ConstantJavaMethod.METHOD_REVERSE, ConstantJavaMethod.METHOD_SORT,
                    ConstantJavaMethod.METHOD_TO_REVERSED, ConstantJavaMethod.METHOD_TO_SORTED -> receiverType;
            case ConstantJavaMethod.METHOD_INCLUDES -> ConstantJavaType.ABBR_BOOLEAN;
            case ConstantJavaMethod.METHOD_INDEX_OF, ConstantJavaMethod.METHOD_LAST_INDEX_OF ->
                    ConstantJavaType.ABBR_INTEGER;
            case ConstantJavaMethod.METHOD_JOIN, ConstantJavaMethod.METHOD_TO_STRING ->
                    ConstantJavaType.LJAVA_LANG_STRING;
            default -> null;
        };
    }

    private void invokeHelper(
            CodeBuilder code, ClassWriter classWriter, String methodName, String paramTypes, String returnType) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                ARRAY_API_UTILS, methodName, "(" + paramTypes + ")" + returnType));
    }
}
