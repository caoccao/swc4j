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

import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArrowExprUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.Collections;
import java.util.List;

/**
 * Generates the calls of the JavaScript methods of lists, which array literals compile to.
 */
public final class CallExpressionForArrayListProcessor extends BaseApiCallProcessor {
    private static final String ARRAY_LIST = ConstantJavaType.LJAVA_UTIL_ARRAYLIST;
    private static final String ARRAY_LIST_API_UTILS =
            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS;
    private static final String OBJECT = ConstantJavaType.LJAVA_LANG_OBJECT;
    private static final String OBJECT_ARRAY = ConstantJavaType.ARRAY_LJAVA_LANG_OBJECT;

    /**
     * Constructs a new CallExpressionForArrayListProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForArrayListProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static boolean isWideNumericPrimitive(String type) {
        return ConstantJavaType.ABBR_INTEGER.equals(type) || ConstantJavaType.ABBR_LONG.equals(type)
                || ConstantJavaType.ABBR_DOUBLE.equals(type);
    }

    private static String selectBinaryOperatorInterfaceDescriptor(String primitiveType) {
        if (primitiveType == null) {
            return ConstantJavaType.LJAVA_UTIL_FUNCTION_BI_FUNCTION;
        }
        return switch (primitiveType) {
            case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.LJAVA_UTIL_FUNCTION_INT_BINARY_OPERATOR;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaType.LJAVA_UTIL_FUNCTION_LONG_BINARY_OPERATOR;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.LJAVA_UTIL_FUNCTION_DOUBLE_BINARY_OPERATOR;
            default -> ConstantJavaType.LJAVA_UTIL_FUNCTION_BI_FUNCTION;
        };
    }

    private static String selectConsumerInterfaceDescriptor(String primitiveType) {
        if (primitiveType == null) {
            return ConstantJavaType.LJAVA_UTIL_FUNCTION_CONSUMER;
        }
        return switch (primitiveType) {
            case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.LJAVA_UTIL_FUNCTION_INT_CONSUMER;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaType.LJAVA_UTIL_FUNCTION_LONG_CONSUMER;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.LJAVA_UTIL_FUNCTION_DOUBLE_CONSUMER;
            default -> ConstantJavaType.LJAVA_UTIL_FUNCTION_CONSUMER;
        };
    }

    private static String selectFunctionInterfaceDescriptor(String primitiveType) {
        if (primitiveType == null) {
            return ConstantJavaType.LJAVA_UTIL_FUNCTION_FUNCTION;
        }
        return switch (primitiveType) {
            case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.LJAVA_UTIL_FUNCTION_INT_FUNCTION;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaType.LJAVA_UTIL_FUNCTION_LONG_FUNCTION;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.LJAVA_UTIL_FUNCTION_DOUBLE_FUNCTION;
            default -> ConstantJavaType.LJAVA_UTIL_FUNCTION_FUNCTION;
        };
    }

    private static String selectPredicateInterfaceDescriptor(String primitiveType) {
        if (primitiveType == null) {
            return ConstantJavaType.LJAVA_UTIL_FUNCTION_PREDICATE;
        }
        return switch (primitiveType) {
            case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.LJAVA_UTIL_FUNCTION_INT_PREDICATE;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaType.LJAVA_UTIL_FUNCTION_LONG_PREDICATE;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.LJAVA_UTIL_FUNCTION_DOUBLE_PREDICATE;
            default -> ConstantJavaType.LJAVA_UTIL_FUNCTION_PREDICATE;
        };
    }

    private static String selectUnaryOperatorInterfaceDescriptor(String primitiveType) {
        return switch (primitiveType) {
            case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.LJAVA_UTIL_FUNCTION_INT_UNARY_OPERATOR;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaType.LJAVA_UTIL_FUNCTION_LONG_UNARY_OPERATOR;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.LJAVA_UTIL_FUNCTION_DOUBLE_UNARY_OPERATOR;
            default -> ConstantJavaType.LJAVA_UTIL_FUNCTION_FUNCTION;
        };
    }

    private void checkArguments(ApiCall call, int count, String message) throws Swc4jByteCodeCompilerException {
        if (call.args().size() < count) {
            throw getException(call.ast(), call.methodName() + "() " + message);
        }
    }

    @Override
    void generateCall(CodeBuilder code, ClassWriter classWriter, ApiCall call) throws Swc4jByteCodeCompilerException {
        List<Swc4jAstExprOrSpread> args = call.args();
        String methodName = call.methodName();
        String returnType = getReturnType(call.receiverType(), methodName);
        int usedCount = 0;
        switch (methodName) {
            case ConstantJavaMethod.METHOD_CONCAT, ConstantJavaMethod.METHOD_PUSH, ConstantJavaMethod.METHOD_UNSHIFT -> {
                // All arguments are evaluated before the list changes
                CodeGeneratorUtils.generateVarargsArray(compiler, code, classWriter, CallUtils.getExprs(args), 0, OBJECT);
                invokeHelper(code, classWriter, methodName, OBJECT_ARRAY, returnType);
                usedCount = args.size();
            }
            case ConstantJavaMethod.METHOD_COPY_WITHIN -> {
                checkArguments(call, 2, "requires at least two arguments (target, start)");
                generateIntArgument(code, classWriter, args, 0, 0);
                generateIntArgument(code, classWriter, args, 1, 0);
                if (args.size() > 2) {
                    generateIntArgument(code, classWriter, args, 2, 0);
                }
                invokeHelper(code, classWriter, methodName, args.size() > 2 ? "III" : "II", returnType);
                usedCount = 3;
            }
            case ConstantJavaMethod.METHOD_ENTRIES, ConstantJavaMethod.METHOD_KEYS, ConstantJavaMethod.METHOD_VALUES -> {
                if (!args.isEmpty()) {
                    throw getException(call.ast(), methodName + "() does not accept arguments");
                }
                invokeHelper(code, classWriter, methodName, "", returnType);
            }
            case ConstantJavaMethod.METHOD_EVERY, ConstantJavaMethod.METHOD_FILTER, ConstantJavaMethod.METHOD_FIND,
                    ConstantJavaMethod.METHOD_FIND_INDEX, ConstantJavaMethod.METHOD_SOME -> {
                checkArguments(call, 1, "requires a callback");
                generateCallback(code, classWriter, call,
                        selectPredicateInterfaceDescriptor(resolvePrimitiveElementType(call)), returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_FILL -> {
                checkArguments(call, 1, "requires at least one argument (value)");
                generateObjectArgument(code, classWriter, args, 0);
                for (int i = 1; i < Math.min(args.size(), 3); i++) {
                    generateIntArgument(code, classWriter, args, i, 0);
                }
                invokeHelper(code, classWriter, methodName,
                        OBJECT + "I".repeat(Math.min(args.size(), 3) - 1), returnType);
                usedCount = 3;
            }
            case ConstantJavaMethod.METHOD_FLAT -> {
                generateIntArgument(code, classWriter, args, 0, 1);
                invokeHelper(code, classWriter, methodName, "I", returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_FLAT_MAP, ConstantJavaMethod.METHOD_MAP -> {
                checkArguments(call, 1, "requires a callback");
                generateCallback(code, classWriter, call, resolveMapInterfaceDescriptor(call), returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_FOR_EACH -> {
                checkArguments(call, 1, "requires a callback");
                generateCallback(code, classWriter, call,
                        selectConsumerInterfaceDescriptor(resolvePrimitiveElementType(call)), returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_INCLUDES, ConstantJavaMethod.METHOD_INDEX_OF,
                    ConstantJavaMethod.METHOD_LAST_INDEX_OF -> {
                if (args.isEmpty()) {
                    code.pop();
                    code.iconst(ConstantJavaMethod.METHOD_INCLUDES.equals(methodName) ? 0 : -1);
                } else {
                    generateObjectArgument(code, classWriter, args, 0);
                    generateIntArgument(code, classWriter, args, 1,
                            ConstantJavaMethod.METHOD_LAST_INDEX_OF.equals(methodName) ? Integer.MAX_VALUE : 0);
                    invokeHelper(code, classWriter, methodName, OBJECT + "I", returnType);
                    usedCount = 2;
                }
            }
            case ConstantJavaMethod.METHOD_JOIN -> {
                generateStringArgument(code, classWriter, args, 0, ",");
                invokeListHelper(code, classWriter, methodName, ConstantJavaType.LJAVA_LANG_STRING, returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_POP, ConstantJavaMethod.METHOD_SHIFT ->
                    invokeHelper(code, classWriter, methodName, "", returnType);
            case ConstantJavaMethod.METHOD_REDUCE, ConstantJavaMethod.METHOD_REDUCE_RIGHT -> {
                generateReduce(code, classWriter, call, returnType);
                usedCount = 2;
            }
            case ConstantJavaMethod.METHOD_REVERSE -> {
                code.dup();
                code.invokestatic(classWriter.getConstantPool().addMethodRef(ConstantJavaType.JAVA_UTIL_COLLECTIONS,
                        ConstantJavaMethod.METHOD_REVERSE, ConstantJavaDescriptor.LJAVA_UTIL_LIST__V));
            }
            case ConstantJavaMethod.METHOD_SLICE -> {
                generateIntArgument(code, classWriter, args, 0, 0);
                generateIntArgument(code, classWriter, args, 1, Integer.MAX_VALUE);
                invokeHelper(code, classWriter, methodName, "II", returnType);
                usedCount = 2;
            }
            case ConstantJavaMethod.METHOD_SORT, ConstantJavaMethod.METHOD_TO_SORTED -> {
                if (args.isEmpty()) {
                    code.aconst_null();
                } else {
                    compiler.getExpressionProcessor().generateValue(
                            code, classWriter, args.get(0).getExpr(), ConstantJavaType.LJAVA_UTIL_FUNCTION_BI_FUNCTION);
                    usedCount = 1;
                }
                invokeHelper(code, classWriter, methodName, ConstantJavaType.LJAVA_UTIL_FUNCTION_BI_FUNCTION, returnType);
            }
            case ConstantJavaMethod.METHOD_SPLICE, ConstantJavaMethod.METHOD_TO_SPLICED -> {
                generateIntArgument(code, classWriter, args, 0, 0);
                // With a start only, everything after it is removed
                generateIntArgument(code, classWriter, args, 1, args.isEmpty() ? 0 : Integer.MAX_VALUE);
                CodeGeneratorUtils.generateVarargsArray(
                        compiler, code, classWriter, CallUtils.getExprs(args), Math.min(args.size(), 2), OBJECT);
                invokeHelper(code, classWriter, methodName, "II" + OBJECT_ARRAY, returnType);
                usedCount = args.size();
            }
            case ConstantJavaMethod.METHOD_TO_LOCALE_STRING -> invokeListHelper(
                    code, classWriter, ConstantJavaMethod.METHOD_ARRAY_TO_LOCALE_STRING, "", returnType);
            case ConstantJavaMethod.METHOD_TO_REVERSED -> invokeHelper(code, classWriter, methodName, "", returnType);
            case ConstantJavaMethod.METHOD_TO_STRING -> invokeListHelper(
                    code, classWriter, ConstantJavaMethod.METHOD_ARRAY_TO_STRING, "", returnType);
            case ConstantJavaMethod.METHOD_WITH -> {
                checkArguments(call, 2, "requires two arguments (index, value)");
                generateIntArgument(code, classWriter, args, 0, 0);
                generateObjectArgument(code, classWriter, args, 1);
                invokeHelper(code, classWriter, methodName, "I" + OBJECT, returnType);
                usedCount = 2;
            }
            default -> throw getException(call.ast(), "Method '" + methodName + "()' not supported on ArrayList");
        }
        discardArguments(code, classWriter, args, usedCount);
    }

    private void generateCallback(
            CodeBuilder code,
            ClassWriter classWriter,
            ApiCall call,
            String interfaceDescriptor,
            String returnType) throws Swc4jByteCodeCompilerException {
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, call.args().get(0).getExpr(), interfaceDescriptor);
        invokeHelper(code, classWriter, call.methodName(), interfaceDescriptor, returnType);
    }

    private void generateObjectArgument(
            CodeBuilder code, ClassWriter classWriter, List<Swc4jAstExprOrSpread> args, int index)
            throws Swc4jByteCodeCompilerException {
        compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(index).getExpr(), OBJECT);
    }

    private void generateReduce(CodeBuilder code, ClassWriter classWriter, ApiCall call, String returnType)
            throws Swc4jByteCodeCompilerException {
        checkArguments(call, 1, "requires a callback");
        List<Swc4jAstExprOrSpread> args = call.args();
        String initType = args.size() > 1 ? compiler.getTypeResolver().inferTypeFromExpr(args.get(1).getExpr()) : null;
        String primitiveType = resolveReductionPrimitiveType(call, initType);
        String interfaceDescriptor = selectBinaryOperatorInterfaceDescriptor(primitiveType);
        compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(0).getExpr(), interfaceDescriptor);
        String initDescriptor = "";
        if (args.size() > 1) {
            initDescriptor = primitiveType == null ? OBJECT : primitiveType;
            compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(1).getExpr(), initDescriptor);
        }
        invokeHelper(code, classWriter, call.methodName(), interfaceDescriptor + initDescriptor, returnType);
    }

    @Override
    String getReturnType(String receiverType, String methodName) {
        return switch (methodName) {
            case ConstantJavaMethod.METHOD_CONCAT, ConstantJavaMethod.METHOD_COPY_WITHIN,
                    ConstantJavaMethod.METHOD_ENTRIES, ConstantJavaMethod.METHOD_FILL, ConstantJavaMethod.METHOD_FILTER,
                    ConstantJavaMethod.METHOD_FLAT, ConstantJavaMethod.METHOD_FLAT_MAP, ConstantJavaMethod.METHOD_KEYS,
                    ConstantJavaMethod.METHOD_MAP, ConstantJavaMethod.METHOD_REVERSE, ConstantJavaMethod.METHOD_SLICE,
                    ConstantJavaMethod.METHOD_SORT, ConstantJavaMethod.METHOD_SPLICE,
                    ConstantJavaMethod.METHOD_TO_REVERSED, ConstantJavaMethod.METHOD_TO_SORTED,
                    ConstantJavaMethod.METHOD_TO_SPLICED, ConstantJavaMethod.METHOD_VALUES,
                    ConstantJavaMethod.METHOD_WITH -> ARRAY_LIST;
            case ConstantJavaMethod.METHOD_EVERY, ConstantJavaMethod.METHOD_INCLUDES, ConstantJavaMethod.METHOD_SOME ->
                    ConstantJavaType.ABBR_BOOLEAN;
            case ConstantJavaMethod.METHOD_FIND, ConstantJavaMethod.METHOD_POP, ConstantJavaMethod.METHOD_REDUCE,
                    ConstantJavaMethod.METHOD_REDUCE_RIGHT, ConstantJavaMethod.METHOD_SHIFT -> OBJECT;
            case ConstantJavaMethod.METHOD_FIND_INDEX, ConstantJavaMethod.METHOD_INDEX_OF,
                    ConstantJavaMethod.METHOD_LAST_INDEX_OF, ConstantJavaMethod.METHOD_PUSH,
                    ConstantJavaMethod.METHOD_UNSHIFT -> ConstantJavaType.ABBR_INTEGER;
            case ConstantJavaMethod.METHOD_FOR_EACH -> ConstantJavaType.ABBR_VOID;
            case ConstantJavaMethod.METHOD_JOIN, ConstantJavaMethod.METHOD_TO_LOCALE_STRING,
                    ConstantJavaMethod.METHOD_TO_STRING -> ConstantJavaType.LJAVA_LANG_STRING;
            default -> null;
        };
    }

    private void invokeHelper(
            CodeBuilder code, ClassWriter classWriter, String methodName, String paramTypes, String returnType) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                ARRAY_LIST_API_UTILS, methodName, "(" + ARRAY_LIST + paramTypes + ")" + returnType));
    }

    private void invokeListHelper(
            CodeBuilder code, ClassWriter classWriter, String methodName, String paramTypes, String returnType) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(ARRAY_LIST_API_UTILS, methodName,
                "(" + ConstantJavaType.LJAVA_UTIL_LIST + paramTypes + ")" + returnType));
    }

    private String resolveMapInterfaceDescriptor(ApiCall call) throws Swc4jByteCodeCompilerException {
        String primitiveType = resolvePrimitiveElementType(call);
        if (primitiveType == null) {
            return ConstantJavaType.LJAVA_UTIL_FUNCTION_FUNCTION;
        }
        if (AstUtils.stripParentheses(call.args().get(0).getExpr()) instanceof Swc4jAstArrowExpr arrowExpr) {
            String returnType = TypeConversionUtils.getReturnDescriptor(ArrowExprUtils.analyzeReturnType(
                    compiler, arrowExpr, Collections.nCopies(arrowExpr.getParams().size(), primitiveType)));
            if (primitiveType.equals(TypeConversionUtils.getPrimitiveType(returnType))) {
                return selectUnaryOperatorInterfaceDescriptor(primitiveType);
            }
        }
        return selectFunctionInterfaceDescriptor(primitiveType);
    }

    private String resolvePrimitiveElementType(ApiCall call) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr receiver = AstUtils.stripParentheses(call.receiver());
        String elementType = null;
        if (receiver instanceof Swc4jAstArrayLit arrayLit) {
            elementType = compiler.getTypeResolver().inferArrayElementType(arrayLit);
        } else if (receiver instanceof Swc4jAstIdent ident) {
            elementType = compiler.getMemory().getCompilationContext().getArrayElementTypes().get(ident.getSym());
        }
        // An element of a wrapper type can be null
        return isWideNumericPrimitive(elementType) ? elementType : null;
    }

    private String resolveReductionPrimitiveType(ApiCall call, String initType) throws Swc4jByteCodeCompilerException {
        String elementType = resolvePrimitiveElementType(call);
        String initPrimitive = initType == null ? null : TypeConversionUtils.getPrimitiveType(initType);
        if (!isWideNumericPrimitive(initPrimitive)) {
            return elementType;
        }
        return elementType == null ? initPrimitive : TypeResolver.getWidenedType(elementType, initPrimitive);
    }
}
