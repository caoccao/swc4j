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
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstRegex;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates the calls of the JavaScript methods of strings.
 */
public final class CallExpressionForStringProcessor extends BaseApiCallProcessor {
    private static final String STRING_REPLACER = "Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/StringReplacer;";
    private static final String STRING_API_UTILS =
            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_STRING_API_UTILS;

    /**
     * Constructs a new CallExpressionForStringProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForStringProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private void checkNoRegularExpression(ApiCall call) throws Swc4jByteCodeCompilerException {
        for (Swc4jAstExprOrSpread arg : call.args()) {
            if (!LiteralUtils.isContextual(arg.getExpr()) && ConstantJavaType.LJAVA_UTIL_REGEX_PATTERN.equals(
                    compiler.getTypeResolver().inferTypeFromExpr(arg.getExpr()))) {
                throw getException(arg, "Regular expressions are not supported in " + call.methodName() + "()");
            }
        }
    }

    @Override
    void generateCall(CodeBuilder code, ClassWriter classWriter, ApiCall call) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        List<Swc4jAstExprOrSpread> args = call.args();
        String methodName = call.methodName();
        int usedCount = 0;
        switch (methodName) {
            case ConstantJavaMethod.METHOD_CHAR_AT -> {
                if (args.isEmpty()) {
                    code.pop();
                    code.ldc(cp.addString(""));
                } else {
                    generateIntArgument(code, classWriter, args, 0, 0);
                    invokeHelper(code, classWriter, methodName, "I", ConstantJavaType.LJAVA_LANG_STRING);
                    usedCount = 1;
                }
            }
            case ConstantJavaMethod.METHOD_CHAR_CODE_AT -> {
                generateIntArgument(code, classWriter, args, 0, -1);
                invokeHelper(code, classWriter, methodName, "I", ConstantJavaType.ABBR_INTEGER);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_CODE_POINT_AT -> {
                generateIntArgument(code, classWriter, args, 0, 0);
                invokeHelper(code, classWriter, methodName, "I", ConstantJavaType.LJAVA_LANG_INTEGER);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_CONCAT -> {
                for (; usedCount < args.size(); usedCount++) {
                    generateStringArgument(code, classWriter, args, usedCount, null);
                    invokeString(code, classWriter, methodName,
                            ConstantJavaDescriptor.LJAVA_LANG_STRING__LJAVA_LANG_STRING);
                }
            }
            case ConstantJavaMethod.METHOD_ENDS_WITH, ConstantJavaMethod.METHOD_INCLUDES,
                    ConstantJavaMethod.METHOD_STARTS_WITH -> {
                checkNoRegularExpression(call);
                usedCount = generateSearch(code, classWriter, call,
                        ConstantJavaMethod.METHOD_ENDS_WITH.equals(methodName) ? Integer.MAX_VALUE : 0,
                        ConstantJavaType.ABBR_BOOLEAN, 0);
            }
            case ConstantJavaMethod.METHOD_INDEX_OF, ConstantJavaMethod.METHOD_LAST_INDEX_OF -> {
                checkNoRegularExpression(call);
                usedCount = generateSearch(code, classWriter, call,
                        ConstantJavaMethod.METHOD_LAST_INDEX_OF.equals(methodName) ? Integer.MAX_VALUE : 0,
                        ConstantJavaType.ABBR_INTEGER, -1);
            }
            case ConstantJavaMethod.METHOD_MATCH, ConstantJavaMethod.METHOD_MATCH_ALL,
                    ConstantJavaMethod.METHOD_SEARCH, ConstantJavaMethod.METHOD_TEST -> {
                if (args.isEmpty()) {
                    code.pop();
                    switch (methodName) {
                        case ConstantJavaMethod.METHOD_MATCH -> code.aconst_null();
                        case ConstantJavaMethod.METHOD_MATCH_ALL -> {
                            code.newInstance(cp.addClass(ConstantJavaType.JAVA_UTIL_ARRAYLIST));
                            code.dup();
                            code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYLIST,
                                    ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
                        }
                        case ConstantJavaMethod.METHOD_SEARCH -> code.iconst(-1);
                        default -> code.iconst(0);
                    }
                } else {
                    generatePatternMethod(code, classWriter, call);
                    usedCount = 1;
                }
            }
            case ConstantJavaMethod.METHOD_PAD_END, ConstantJavaMethod.METHOD_PAD_START -> {
                if (!args.isEmpty()) {
                    generateIntArgument(code, classWriter, args, 0, 0);
                    generateStringArgument(code, classWriter, args, 1, " ");
                    invokeHelper(code, classWriter, methodName, "I" + ConstantJavaType.LJAVA_LANG_STRING,
                            ConstantJavaType.LJAVA_LANG_STRING);
                    usedCount = 2;
                }
            }
            case ConstantJavaMethod.METHOD_REPEAT -> {
                generateIntArgument(code, classWriter, args, 0, 0);
                invokeHelper(code, classWriter, methodName, "I", ConstantJavaType.LJAVA_LANG_STRING);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_REPLACE, ConstantJavaMethod.METHOD_REPLACE_ALL -> {
                checkNoRegularExpression(call);
                if (args.size() >= 2) {
                    generateStringArgument(code, classWriter, args, 0, null);
                    boolean isFunction = isFunction(args.get(1).getExpr());
                    if (isFunction) {
                        GenericTypeInfo.ElementType stringType =
                                new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null);
                        compiler.getMemory().getCallbackTypes().put(AstUtils.stripParentheses(args.get(1).getExpr()),
                                GenericTypeInfo.ofFunction(List.of(stringType,
                                        new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_INTEGER, null),
                                        stringType), GenericTypeInfo.ElementType.OBJECT));
                        generateFunctionArgument(code, classWriter, args, 1, STRING_REPLACER);
                    } else {
                        generateStringArgument(code, classWriter, args, 1, null);
                    }
                    invokeHelper(code, classWriter, methodName, ConstantJavaType.LJAVA_LANG_STRING
                                    + (isFunction ? STRING_REPLACER : ConstantJavaType.LJAVA_LANG_STRING),
                            ConstantJavaType.LJAVA_LANG_STRING);
                    usedCount = 2;
                }
            }
            case ConstantJavaMethod.METHOD_SLICE, ConstantJavaMethod.METHOD_SUBSTRING -> {
                if (!args.isEmpty()) {
                    generateIntArgument(code, classWriter, args, 0, 0);
                    if (args.size() > 1) {
                        generateIntArgument(code, classWriter, args, 1, Integer.MAX_VALUE);
                    }
                    invokeHelper(code, classWriter, methodName, args.size() > 1 ? "II" : "I",
                            ConstantJavaType.LJAVA_LANG_STRING);
                    usedCount = 2;
                }
            }
            case ConstantJavaMethod.METHOD_SPLIT -> {
                checkNoRegularExpression(call);
                generateSeparator(code, classWriter, args);
                // Without a limit, the result has all parts
                generatePosition(code, classWriter, args, -1);
                invokeHelper(code, classWriter, methodName, ConstantJavaType.LJAVA_LANG_STRING + "D",
                        ConstantJavaType.LJAVA_UTIL_ARRAYLIST);
                usedCount = 2;
            }
            case ConstantJavaMethod.METHOD_SUBSTR -> {
                if (!args.isEmpty()) {
                    generateIntArgument(code, classWriter, args, 0, 0);
                    generateIntArgument(code, classWriter, args, 1, Integer.MAX_VALUE);
                    invokeHelper(code, classWriter, methodName, "II", ConstantJavaType.LJAVA_LANG_STRING);
                    usedCount = 2;
                }
            }
            case ConstantJavaMethod.METHOD_TO_LOWER_CASE, ConstantJavaMethod.METHOD_TO_UPPER_CASE -> invokeString(
                    code, classWriter, methodName, ConstantJavaDescriptor.__LJAVA_LANG_STRING);
            case ConstantJavaMethod.METHOD_TRIM -> invokeHelper(
                    code, classWriter, methodName, "", ConstantJavaType.LJAVA_LANG_STRING);
            case ConstantJavaMethod.METHOD_TRIM_END, ConstantJavaMethod.METHOD_TRIM_RIGHT -> invokeHelper(
                    code, classWriter, ConstantJavaMethod.METHOD_TRIM_END, "", ConstantJavaType.LJAVA_LANG_STRING);
            case ConstantJavaMethod.METHOD_TRIM_START, ConstantJavaMethod.METHOD_TRIM_LEFT -> invokeHelper(
                    code, classWriter, ConstantJavaMethod.METHOD_TRIM_START, "", ConstantJavaType.LJAVA_LANG_STRING);
            default -> throw getException(call.ast(), "Method '" + methodName + "()' not supported on String");
        }
        discardArguments(code, classWriter, args, usedCount);
    }

    /**
     * Generate a method that searches a regular expression or a string, which is converted to an expression.
     */
    private void generatePatternMethod(CodeBuilder code, ClassWriter classWriter, ApiCall call)
            throws Swc4jByteCodeCompilerException {
        String methodName = call.methodName();
        ISwc4jAstExpr expr = call.args().get(0).getExpr();
        String type = ConstantJavaType.LJAVA_LANG_STRING;
        if (ConstantJavaType.LJAVA_UTIL_REGEX_PATTERN.equals(compiler.getTypeResolver().inferTypeFromExpr(expr))) {
            type = ConstantJavaType.LJAVA_UTIL_REGEX_PATTERN;
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, type);
            if (ConstantJavaMethod.METHOD_MATCH.equals(methodName)) {
                // The flag g changes the result, but a Java pattern does not have it
                code.iconst(isGlobal(expr) ? 1 : 0);
                type += ConstantJavaType.ABBR_BOOLEAN;
            }
        } else {
            generateStringArgument(code, classWriter, call.args(), 0, null);
        }
        invokeHelper(code, classWriter, methodName, type, getReturnType(call.receiverType(), methodName));
    }

    private void generatePosition(CodeBuilder code, ClassWriter writer, List<Swc4jAstExprOrSpread> args, int fallback)
            throws Swc4jByteCodeCompilerException {
        if (isMissing(args, 1)) {
            CodeGeneratorUtils.loadInt(code, writer, fallback);
            code.i2d();
        } else {
            ISwc4jAstExpr expr = args.get(1).getExpr();
            String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
            if (TypeConversionUtils.isPrimitiveType(type)) {
                compiler.getExpressionProcessor().generateValue(code, writer, expr, ConstantJavaType.ABBR_DOUBLE);
            } else {
                compiler.getExpressionProcessor().generateValue(code, writer, expr, ConstantJavaType.LJAVA_LANG_OBJECT);
                CodeGeneratorUtils.loadInt(code, writer, fallback);
                code.invokestatic(writer.getConstantPool().addMethodRef(
                        "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils", "toDouble", "(Ljava/lang/Object;I)D"));
            }
        }
    }

    /**
     * Generate a search with an optional position.
     *
     * @return the number of arguments that the search uses
     */
    private int generateSearch(
            CodeBuilder code,
            ClassWriter classWriter,
            ApiCall call,
            int defaultPosition,
            String returnType,
            int absentResult) throws Swc4jByteCodeCompilerException {
        if (call.args().isEmpty()) {
            code.pop();
            code.iconst(absentResult);
            return 0;
        }
        generateStringArgument(code, classWriter, call.args(), 0, null);
        if (ConstantJavaMethod.METHOD_LAST_INDEX_OF.equals(call.methodName())) {
            generatePosition(code, classWriter, call.args(), defaultPosition);
            invokeHelper(code, classWriter, call.methodName(), ConstantJavaType.LJAVA_LANG_STRING + "D", returnType);
        } else {
            generateIntArgument(code, classWriter, call.args(), 1, defaultPosition);
            invokeHelper(code, classWriter, call.methodName(), ConstantJavaType.LJAVA_LANG_STRING + "I", returnType);
        }
        return 2;
    }

    /**
     * Generate the separator of split(), which is null if it is missing or undefined.
     */
    private void generateSeparator(CodeBuilder code, ClassWriter classWriter, List<Swc4jAstExprOrSpread> args)
            throws Swc4jByteCodeCompilerException {
        if (isMissing(args, 0)) {
            code.aconst_null();
            return;
        }
        ISwc4jAstExpr expr = args.get(0).getExpr();
        String type = isFunction(expr) ? null : compiler.getTypeResolver().inferTypeFromExpr(expr);
        if (type == null || !isNullable(expr, type)) {
            generateStringArgument(code, classWriter, args, 0, null);
            return;
        }
        compiler.getExpressionProcessor().generateValue(code, classWriter, expr, ConstantJavaType.LJAVA_LANG_OBJECT);
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                STRING_API_UTILS, "toSeparator", "(Ljava/lang/Object;)Ljava/lang/String;"));
    }

    @Override
    String getReturnType(String receiverType, String methodName) {
        return switch (methodName) {
            case ConstantJavaMethod.METHOD_CHAR_AT, ConstantJavaMethod.METHOD_CONCAT,
                    ConstantJavaMethod.METHOD_PAD_END, ConstantJavaMethod.METHOD_PAD_START,
                    ConstantJavaMethod.METHOD_REPEAT, ConstantJavaMethod.METHOD_REPLACE,
                    ConstantJavaMethod.METHOD_REPLACE_ALL, ConstantJavaMethod.METHOD_SLICE,
                    ConstantJavaMethod.METHOD_SUBSTR, ConstantJavaMethod.METHOD_SUBSTRING,
                    ConstantJavaMethod.METHOD_TO_LOWER_CASE, ConstantJavaMethod.METHOD_TO_UPPER_CASE,
                    ConstantJavaMethod.METHOD_TRIM, ConstantJavaMethod.METHOD_TRIM_END,
                    ConstantJavaMethod.METHOD_TRIM_LEFT, ConstantJavaMethod.METHOD_TRIM_RIGHT,
                    ConstantJavaMethod.METHOD_TRIM_START -> ConstantJavaType.LJAVA_LANG_STRING;
            case ConstantJavaMethod.METHOD_CHAR_CODE_AT, ConstantJavaMethod.METHOD_INDEX_OF,
                    ConstantJavaMethod.METHOD_LAST_INDEX_OF, ConstantJavaMethod.METHOD_SEARCH ->
                    ConstantJavaType.ABBR_INTEGER;
            case ConstantJavaMethod.METHOD_CODE_POINT_AT -> ConstantJavaType.LJAVA_LANG_INTEGER;
            case ConstantJavaMethod.METHOD_ENDS_WITH, ConstantJavaMethod.METHOD_INCLUDES,
                    ConstantJavaMethod.METHOD_STARTS_WITH, ConstantJavaMethod.METHOD_TEST ->
                    ConstantJavaType.ABBR_BOOLEAN;
            case ConstantJavaMethod.METHOD_MATCH, ConstantJavaMethod.METHOD_MATCH_ALL,
                    ConstantJavaMethod.METHOD_SPLIT -> ConstantJavaType.LJAVA_UTIL_ARRAYLIST;
            default -> null;
        };
    }

    @Override
    GenericTypeInfo inferTypeInfo(ApiCall call) {
        GenericTypeInfo stringListInfo =
                GenericTypeInfo.ofArray(new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null));
        return switch (call.methodName()) {
            case ConstantJavaMethod.METHOD_MATCH, ConstantJavaMethod.METHOD_SPLIT -> stringListInfo;
            case ConstantJavaMethod.METHOD_MATCH_ALL -> GenericTypeInfo.ofArray(
                    new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_LIST, stringListInfo));
            default -> null;
        };
    }

    private void invokeHelper(
            CodeBuilder code, ClassWriter classWriter, String methodName, String paramTypes, String returnType) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(STRING_API_UTILS, methodName,
                "(" + ConstantJavaType.LJAVA_LANG_STRING + paramTypes + ")" + returnType));
    }

    private void invokeString(CodeBuilder code, ClassWriter classWriter, String methodName, String descriptor) {
        code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                ConstantJavaType.JAVA_LANG_STRING, methodName, descriptor));
    }

    /**
     * Check if a regular expression has the flag g.
     *
     * @param expr the regular expression
     * @return true for a literal with the flag and for a constant that is initialized by such a literal
     */
    private boolean isGlobal(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstIdent ident) {
            ISwc4jAstExpr constantExpr = compiler.getMemory().getCompilationContext()
                    .getVariableDetails(ident.getSym()).constantExpr();
            return constantExpr != null && isGlobal(constantExpr);
        }
        return innerExpr instanceof Swc4jAstRegex regex && regex.getFlags().contains("g");
    }
}
