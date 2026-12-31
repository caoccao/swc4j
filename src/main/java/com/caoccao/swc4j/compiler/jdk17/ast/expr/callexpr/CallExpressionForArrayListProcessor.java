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

import com.caoccao.swc4j.ast.clazz.Swc4jAstParam;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.FunctionTypeResolver;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MethodSignatureUtils;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.expr.lit.ArrayLiteralProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConstantUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.List;

/**
 * Generates the calls of the JavaScript methods of lists, which array literals compile to.
 */
public final class CallExpressionForArrayListProcessor extends BaseApiCallProcessor {
    private static final String ARRAY_CALLBACK = "Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/ArrayCallback;";
    private static final String ARRAY_LIST = ConstantJavaType.LJAVA_UTIL_ARRAYLIST;
    private static final String ARRAY_LIST_API_UTILS =
            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS;
    private static final String ARRAY_REDUCER = "Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/ArrayReducer;";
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

    /**
     * Check if a method changes the list.
     */
    private static boolean isChanging(String methodName) {
        return isReturningReceiver(methodName) || switch (methodName) {
            case ConstantJavaMethod.METHOD_POP, ConstantJavaMethod.METHOD_PUSH, ConstantJavaMethod.METHOD_SHIFT,
                 ConstantJavaMethod.METHOD_SPLICE, ConstantJavaMethod.METHOD_UNSHIFT -> true;
            default -> false;
        };
    }

    /**
     * Check if a method changes the list and returns it.
     */
    private static boolean isReturningReceiver(String methodName) {
        return switch (methodName) {
            case ConstantJavaMethod.METHOD_COPY_WITHIN, ConstantJavaMethod.METHOD_FILL,
                 ConstantJavaMethod.METHOD_REVERSE, ConstantJavaMethod.METHOD_SORT -> true;
            default -> false;
        };
    }

    /**
     * Check if a method returns a list with elements of the same type.
     *
     * @param methodName the name of the method
     * @return true if the declared element type is also valid for the result
     */
    static boolean isReturningSameElements(String methodName) {
        return isReturningReceiver(methodName) || switch (methodName) {
            case ConstantJavaMethod.METHOD_FILTER, ConstantJavaMethod.METHOD_SLICE, ConstantJavaMethod.METHOD_SPLICE,
                 ConstantJavaMethod.METHOD_TO_REVERSED, ConstantJavaMethod.METHOD_TO_SORTED,
                 ConstantJavaMethod.METHOD_TO_SPLICED, ConstantJavaMethod.METHOD_WITH -> true;
            default -> false;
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
        GenericTypeInfo listTypeInfo = compiler.getTypeResolver().inferGenericTypeInfo(call.receiver());
        if (isChanging(methodName) && listTypeInfo != null && listTypeInfo.isReadonly()) {
            throw getException(call.ast(), methodName + "() cannot change "
                    + AstUtils.getSourceText(compiler, call.receiver()) + ", because it is read-only");
        }
        String returnType = isReturningReceiver(methodName)
                ? ConstantJavaType.LJAVA_UTIL_LIST : getReturnType(call.receiverType(), methodName);
        int usedCount = 0;
        switch (methodName) {
            case ConstantJavaMethod.METHOD_CONCAT, ConstantJavaMethod.METHOD_PUSH, ConstantJavaMethod.METHOD_UNSHIFT -> {
                // All arguments are evaluated before the list changes
                if (ConstantJavaMethod.METHOD_CONCAT.equals(methodName)) {
                    generateConcatArguments(code, classWriter, call);
                } else {
                    generateElements(code, classWriter, args, 0, getElementType(call));
                }
                invokeHelper(code, classWriter, methodName, OBJECT_ARRAY, returnType);
                usedCount = args.size();
            }
            case ConstantJavaMethod.METHOD_COPY_WITHIN -> {
                checkArguments(call, 2, "requires at least two arguments (target, start)");
                generateIntArgument(code, classWriter, args, 0, 0);
                generateIntArgument(code, classWriter, args, 1, 0);
                if (args.size() > 2) {
                    generateIntArgument(code, classWriter, args, 2, Integer.MAX_VALUE);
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
                generateCallback(code, classWriter, call, returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_FILL -> {
                checkArguments(call, 1, "requires at least one argument (value)");
                compiler.getExpressionProcessor().generateElement(
                        code, classWriter, args.get(0).getExpr(), getElementType(call));
                for (int i = 1; i < Math.min(args.size(), 3); i++) {
                    generateIntArgument(code, classWriter, args, i, i == 1 ? 0 : Integer.MAX_VALUE);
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
                generateCallback(code, classWriter, call, returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_FOR_EACH -> {
                checkArguments(call, 1, "requires a callback");
                generateCallback(code, classWriter, call, returnType);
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
                invokeHelper(code, classWriter, methodName, ConstantJavaType.LJAVA_LANG_STRING, returnType);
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
                if (!args.isEmpty()) {
                    GenericTypeInfo.ElementType elementType = getCallbackElementType(call);
                    setCallbackTypes(call, List.of(elementType, elementType), GenericTypeInfo.ElementType.OBJECT);
                }
                generateFunctionArgument(code, classWriter, args, 0, COMPARISON);
                invokeHelper(code, classWriter, methodName, COMPARISON, returnType);
                usedCount = 1;
            }
            case ConstantJavaMethod.METHOD_SPLICE, ConstantJavaMethod.METHOD_TO_SPLICED -> {
                generateIntArgument(code, classWriter, args, 0, 0);
                // With a start only, everything after it is removed
                generateIntArgument(code, classWriter, args, 1, args.size() == 1 ? Integer.MAX_VALUE : 0);
                generateElements(code, classWriter, args, 2, getElementType(call));
                invokeHelper(code, classWriter, methodName, "II" + OBJECT_ARRAY, returnType);
                usedCount = args.size();
            }
            case ConstantJavaMethod.METHOD_TO_LOCALE_STRING -> invokeHelper(
                    code, classWriter, ConstantJavaMethod.METHOD_ARRAY_TO_LOCALE_STRING, "", returnType);
            case ConstantJavaMethod.METHOD_TO_REVERSED -> invokeHelper(code, classWriter, methodName, "", returnType);
            case ConstantJavaMethod.METHOD_TO_STRING -> invokeHelper(
                    code, classWriter, ConstantJavaMethod.METHOD_ARRAY_TO_STRING, "", returnType);
            case ConstantJavaMethod.METHOD_WITH -> {
                checkArguments(call, 2, "requires two arguments (index, value)");
                generateIntArgument(code, classWriter, args, 0, 0);
                compiler.getExpressionProcessor().generateElement(
                        code, classWriter, args.get(1).getExpr(), getElementType(call));
                invokeHelper(code, classWriter, methodName, "I" + OBJECT, returnType);
                usedCount = 2;
            }
            default -> throw getException(call.ast(), "Method '" + methodName + "()' not supported on ArrayList");
        }
        discardArguments(code, classWriter, args, usedCount);
    }

    private void generateCallback(
            CodeBuilder code, ClassWriter classWriter, ApiCall call, String returnType)
            throws Swc4jByteCodeCompilerException {
        boolean isMap = ConstantJavaMethod.METHOD_MAP.equals(call.methodName());
        GenericTypeInfo.ElementType resultType = !isMap ? null : !call.typeArguments().isEmpty()
                ? call.typeArguments().get(0) : call.targetTypeInfo() == null || !call.targetTypeInfo().isArray()
                ? null : call.targetTypeInfo().getElementType();
        // The wanted elements decide how the results of the callback are converted
        setCallbackTypes(call, getCallbackParameterTypes(call),
                resultType == null ? GenericTypeInfo.ElementType.OBJECT : resultType);
        compiler.getExpressionProcessor().generateValue(code, classWriter, call.args().get(0).getExpr(), ARRAY_CALLBACK);
        invokeHelper(code, classWriter, call.methodName(), ARRAY_CALLBACK, returnType);
    }

    /**
     * Generate the arguments of concat(), which are elements or lists of elements.
     */
    private void generateConcatArguments(CodeBuilder code, ClassWriter classWriter, ApiCall call)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo typeInfo = inferTypeInfo(call);
        GenericTypeInfo.ElementType elementType = typeInfo == null ? null : typeInfo.getElementType();
        List<Swc4jAstExprOrSpread> args = call.args();
        CodeGeneratorUtils.loadInt(code, classWriter, args.size());
        CodeGeneratorUtils.newArray(code, classWriter, OBJECT);
        for (int i = 0; i < args.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            ISwc4jAstExpr expr = args.get(i).getExpr();
            boolean isList = elementType == null || IterationUtils.isList(
                    compiler, compiler.getTypeResolver().inferTypeFromExpr(expr));
            compiler.getExpressionProcessor().generateElement(code, classWriter, expr, !isList ? elementType
                    : AstUtils.stripParentheses(expr) instanceof Swc4jAstArrayLit
                    ? new GenericTypeInfo.ElementType(ARRAY_LIST, typeInfo) : null);
            code.aastore();
        }
    }

    /**
     * Generate an array of new elements. They get the declared element type of the list.
     */
    private void generateElements(
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstExprOrSpread> args,
            int startIndex,
            GenericTypeInfo.ElementType elementType) throws Swc4jByteCodeCompilerException {
        int count = Math.max(0, args.size() - startIndex);
        CodeGeneratorUtils.loadInt(code, classWriter, count);
        CodeGeneratorUtils.newArray(code, classWriter, OBJECT);
        for (int i = 0; i < count; i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            compiler.getExpressionProcessor().generateElement(
                    code, classWriter, args.get(startIndex + i).getExpr(), elementType);
            code.aastore();
        }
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
        GenericTypeInfo.ElementType accumulatorType = getAccumulatorType(call);
        if (call.targetTypeInfo() != null && args.size() > 1 && call.typeArguments().isEmpty()
                && LiteralUtils.isContextual(args.get(1).getExpr())) {
            // The place of the result says what the elements of the initial literal are
            accumulatorType = new GenericTypeInfo.ElementType(accumulatorType.type(), call.targetTypeInfo());
        }
        List<GenericTypeInfo.ElementType> paramTypes = new ArrayList<>(List.of(accumulatorType));
        paramTypes.addAll(getCallbackParameterTypes(call));
        setCallbackTypes(call, paramTypes, accumulatorType);
        compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(0).getExpr(), ARRAY_REDUCER);
        if (args.size() > 1) {
            compiler.getExpressionProcessor().generateElement(code, classWriter, args.get(1).getExpr(),
                    ArithmeticUtils.isUnknown(compiler, accumulatorType) ? null : accumulatorType);
        }
        invokeHelper(code, classWriter, call.methodName(), ARRAY_REDUCER + (args.size() > 1 ? OBJECT : ""), returnType);
    }

    /**
     * Get the type of the accumulator of reduce(). An integer can get a fraction, so its type is not known.
     */
    private GenericTypeInfo.ElementType getAccumulatorType(ApiCall call) throws Swc4jByteCodeCompilerException {
        if (!call.typeArguments().isEmpty()) {
            GenericTypeInfo.ElementType type = call.typeArguments().get(0);
            return new GenericTypeInfo.ElementType(type.getBoxedType(), type.genericTypeInfo());
        }
        boolean isLiteral = call.args().size() > 1 && LiteralUtils.isContextual(call.args().get(1).getExpr());
        GenericTypeInfo.ElementType declaredType = !isLiteral ? null : getDeclaredAccumulatorType(call);
        if (declaredType != null) {
            return new GenericTypeInfo.ElementType(declaredType.getBoxedType(), declaredType.genericTypeInfo());
        }
        GenericTypeInfo.ElementType type = call.args().size() > 1
                ? compiler.getTypeResolver().inferElementType(call.args().get(1).getExpr()) : getCallbackElementType(call);
        if (type.type() == null || ConstantJavaType.ABBR_VOID.equals(type.type())
                || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type.type()))
                && !ArithmeticUtils.isFloatingPoint(type.type())) {
            return GenericTypeInfo.ElementType.OBJECT;
        }
        return new GenericTypeInfo.ElementType(type.getBoxedType(), type.withoutLiterals());
    }

    /**
     * Get the type of the elements that a callback receives.
     */
    private GenericTypeInfo.ElementType getCallbackElementType(ApiCall call) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType elementType = getElementType(call);
        if (elementType == null && AstUtils.stripParentheses(call.receiver()) instanceof Swc4jAstArrayLit arrayLit) {
            // Nothing else can change the elements of a literal
            elementType = new GenericTypeInfo.ElementType(
                    compiler.getTypeResolver().inferArrayElementType(arrayLit), null);
            String primitiveType = TypeConversionUtils.getPrimitiveType(elementType.type());
            if (TypeConversionUtils.isNumericPrimitive(primitiveType) && !call.typeArguments().isEmpty()
                    && ArithmeticUtils.isFloatingPoint(call.typeArguments().get(0).type())) {
                // The type argument number says that the calculation has fractions
                elementType = call.typeArguments().get(0);
            }
        }
        return elementType == null ? GenericTypeInfo.ElementType.OBJECT
                : new GenericTypeInfo.ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
    }

    private List<GenericTypeInfo.ElementType> getCallbackParameterTypes(ApiCall call)
            throws Swc4jByteCodeCompilerException {
        return List.of(getCallbackElementType(call),
                new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_INTEGER, null),
                new GenericTypeInfo.ElementType(
                        ConstantJavaType.LJAVA_UTIL_LIST, call.receiverElementType().genericTypeInfo()));
    }

    /**
     * Get the type that the callback of reduce() declares for its first parameter. An initial literal gets this type.
     */
    private GenericTypeInfo.ElementType getDeclaredAccumulatorType(ApiCall call) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(call.args().get(0).getExpr());
        List<ISwc4jAstPat> pats = expr instanceof Swc4jAstArrowExpr arrowExpr ? arrowExpr.getParams()
                : expr instanceof Swc4jAstFnExpr fnExpr
                ? fnExpr.getFunction().getParams().stream().map(Swc4jAstParam::getPat).toList() : null;
        GenericTypeInfo.ElementType type = null;
        if (pats == null) {
            GenericTypeInfo functionTypeInfo = compiler.getFunctionTypeResolver().getFunctionTypeInfo(
                    compiler.getTypeResolver().inferElementType(expr));
            List<GenericTypeInfo.ElementType> paramTypes =
                    functionTypeInfo == null ? null : functionTypeInfo.getParameterTypes();
            type = paramTypes == null || paramTypes.isEmpty() ? null : paramTypes.get(0);
        } else if (!pats.isEmpty() && compiler.getTypeResolver().getTypeAnn(pats.get(0)).isPresent()) {
            type = compiler.getTypeResolver().extractParameterElementType(pats.get(0));
        }
        return type == null || ArithmeticUtils.isUnknown(compiler, type) ? null : type;
    }

    private GenericTypeInfo.ElementType getElementType(ApiCall call) {
        GenericTypeInfo genericTypeInfo = call.receiverElementType().genericTypeInfo();
        return genericTypeInfo == null || !genericTypeInfo.isArray() ? null : genericTypeInfo.getElementType();
    }

    /**
     * Get the type of the elements that the callback of filter() or find() selects, if its result is a type predicate.
     */
    private GenericTypeInfo.ElementType getPredicateType(ApiCall call) throws Swc4jByteCodeCompilerException {
        if (call.args().isEmpty()) {
            return null;
        }
        if (!call.typeArguments().isEmpty()) {
            return call.typeArguments().get(0);
        }
        ISwc4jAstExpr expr = AstUtils.stripParentheses(call.args().get(0).getExpr());
        MethodInfo.TypeGuard typeGuard = null;
        FunctionTypeResolver.FunctionReference reference = compiler.getFunctionTypeResolver().findReference(expr);
        if (reference != null) {
            typeGuard = reference.methods().get(0).methodInfo().signature().typeGuard();
        } else if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            typeGuard = MethodSignatureUtils.getTypeGuard(compiler, arrowExpr.getParams(), arrowExpr.getReturnType());
        } else if (expr instanceof Swc4jAstFnExpr fnExpr) {
            typeGuard = MethodSignatureUtils.getTypeGuard(
                    compiler, fnExpr.getFunction().getParams().stream().map(Swc4jAstParam::getPat).toList(),
                    fnExpr.getFunction().getReturnType());
        }
        return typeGuard == null || typeGuard.index() != 0 || typeGuard.isAsserted() ? null
                : TypeGuardUtils.narrowObject(compiler, getElementType(call), typeGuard.elementType());
    }

    @Override
    String getReturnType(String receiverType, String methodName) {
        if (isReturningReceiver(methodName)) {
            return receiverType;
        }
        return switch (methodName) {
            case ConstantJavaMethod.METHOD_CONCAT, ConstantJavaMethod.METHOD_ENTRIES, ConstantJavaMethod.METHOD_FILTER,
                    ConstantJavaMethod.METHOD_FLAT, ConstantJavaMethod.METHOD_FLAT_MAP, ConstantJavaMethod.METHOD_KEYS,
                    ConstantJavaMethod.METHOD_MAP, ConstantJavaMethod.METHOD_SLICE, ConstantJavaMethod.METHOD_SPLICE,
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

    @Override
    GenericTypeInfo.ElementType getReturnedElementType(ApiCall call) throws Swc4jByteCodeCompilerException {
        return switch (call.methodName()) {
            case ConstantJavaMethod.METHOD_FIND -> {
                GenericTypeInfo.ElementType predicateType = getPredicateType(call);
                yield predicateType == null ? getElementType(call) : predicateType;
            }
            case ConstantJavaMethod.METHOD_POP, ConstantJavaMethod.METHOD_SHIFT -> getElementType(call);
            case ConstantJavaMethod.METHOD_REDUCE, ConstantJavaMethod.METHOD_REDUCE_RIGHT -> {
                GenericTypeInfo.ElementType type = call.args().isEmpty() ? null : getAccumulatorType(call);
                yield type == null || ArithmeticUtils.isUnknown(compiler, type) ? null : type;
            }
            default -> null;
        };
    }

    private GenericTypeInfo.ElementType inferCallbackResult(ApiCall call) {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(call.args().get(0).getExpr());
        try {
            GenericTypeInfo.ElementType resultType = compiler.getArrowExpressionProcessor().inferReturnType(expr,
                    new GenericTypeInfo.ElementType(ARRAY_CALLBACK, GenericTypeInfo.ofFunction(
                            getCallbackParameterTypes(call), GenericTypeInfo.ElementType.OBJECT)));
            if (resultType == null) {
                GenericTypeInfo functionTypeInfo = compiler.getFunctionTypeResolver().getFunctionTypeInfo(
                        compiler.getTypeResolver().inferElementType(expr));
                resultType = functionTypeInfo == null ? null : functionTypeInfo.getReturnType();
            }
            return resultType;
        } catch (Swc4jByteCodeCompilerException e) {
            // The error is reported when the callback is generated
            return null;
        }
    }

    private GenericTypeInfo inferConcatTypeInfo(ApiCall call, GenericTypeInfo.ElementType receiverElementType)
            throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        GenericTypeInfo.ElementType elementType = receiverElementType;
        for (Swc4jAstExprOrSpread arg : call.args()) {
            GenericTypeInfo.ElementType type = typeResolver.inferElementType(arg.getExpr());
            if (LiteralUtils.isContextual(arg.getExpr()) && !IterationUtils.isList(compiler, type.type())
                    && LiteralTypeUtils.isFitting(compiler, arg.getExpr(), receiverElementType)) {
                continue;
            }
            if (IterationUtils.isList(compiler, type.type())) {
                if (AstUtils.stripParentheses(arg.getExpr()) instanceof Swc4jAstArrayLit arrayLit) {
                    // The elements of a literal are converted to the declared type
                    String literalType = typeResolver.inferArrayElementType(arrayLit);
                    if (arrayLit.getElems().isEmpty() || compiler.getMemberResolver().isConvertible(
                            TypeConversionUtils.getWrapperType(literalType), receiverElementType.getBoxedType())
                            || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(literalType))
                            && TypeConversionUtils.isNumericPrimitive(
                            TypeConversionUtils.getPrimitiveType(receiverElementType.type()))) {
                        continue;
                    }
                }
                type = IterationUtils.getSpreadType(compiler, type);
            }
            if (type.type() != null && ArithmeticUtils.isUnknown(compiler, type)) {
                return null;
            }
            elementType = typeResolver.getCommonType(elementType, type);
        }
        return ArithmeticUtils.isUnknown(compiler, elementType) ? null : GenericTypeInfo.ofArray(elementType);
    }

    private GenericTypeInfo inferFlatTypeInfo(ApiCall call, GenericTypeInfo receiverTypeInfo) {
        BigDecimal depth = call.args().isEmpty() ? BigDecimal.ONE : ConstantUtils.getNumber(call.args().get(0).getExpr());
        GenericTypeInfo typeInfo = toArrayTypeInfo(receiverTypeInfo);
        if (depth == null || typeInfo == null) {
            return null;
        }
        for (int i = 0; i < depth.intValue() && typeInfo != null
                && IterationUtils.isList(compiler, typeInfo.getElementType().type()); i++) {
            typeInfo = toArrayTypeInfo(typeInfo.getElementType().genericTypeInfo());
        }
        return typeInfo;
    }

    @Override
    GenericTypeInfo inferTypeInfo(ApiCall call) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo receiverTypeInfo = call.receiverElementType().genericTypeInfo();
        String methodName = call.methodName();
        if (ConstantJavaMethod.METHOD_FILTER.equals(methodName)) {
            GenericTypeInfo.ElementType predicateType = getPredicateType(call);
            if (predicateType != null) {
                return GenericTypeInfo.ofArray(
                        new GenericTypeInfo.ElementType(predicateType.getBoxedType(), predicateType.genericTypeInfo()));
            }
        }
        if (isReturningSameElements(methodName)) {
            // The elements of a tuple change their positions
            return toArrayTypeInfo(receiverTypeInfo);
        }
        GenericTypeInfo.ElementType elementType = getElementType(call);
        switch (methodName) {
            case ConstantJavaMethod.METHOD_VALUES -> {
                return toArrayTypeInfo(receiverTypeInfo);
            }
            case ConstantJavaMethod.METHOD_ENTRIES -> {
                return GenericTypeInfo.ofArray(new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_LIST,
                        GenericTypeInfo.ofTuple(List.of(
                                new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_INTEGER, null),
                                elementType == null ? GenericTypeInfo.ElementType.OBJECT : elementType))));
            }
            case ConstantJavaMethod.METHOD_KEYS -> {
                return GenericTypeInfo.ofArray(
                        new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_INTEGER, null));
            }
            case ConstantJavaMethod.METHOD_FLAT -> {
                return inferFlatTypeInfo(call, receiverTypeInfo);
            }
            case ConstantJavaMethod.METHOD_CONCAT -> {
                return elementType == null ? null : inferConcatTypeInfo(call, elementType);
            }
            case ConstantJavaMethod.METHOD_MAP, ConstantJavaMethod.METHOD_FLAT_MAP -> {
                if (!call.typeArguments().isEmpty()) {
                    GenericTypeInfo.ElementType type = call.typeArguments().get(0);
                    return GenericTypeInfo.ofArray(
                            new GenericTypeInfo.ElementType(type.getBoxedType(), type.genericTypeInfo()));
                }
                GenericTypeInfo.ElementType resultType = call.args().isEmpty() ? null : inferCallbackResult(call);
                if (resultType != null && ConstantJavaMethod.METHOD_FLAT_MAP.equals(methodName)
                        && IterationUtils.isList(compiler, resultType.type())) {
                    resultType = IterationUtils.getSpreadType(compiler, resultType);
                }
                return ArrayLiteralProcessor.toElementTypeInfo(compiler, resultType);
            }
            default -> {
                return null;
            }
        }
    }

    private void invokeHelper(
            CodeBuilder code, ClassWriter classWriter, String methodName, String paramTypes, String returnType) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                ARRAY_LIST_API_UTILS, methodName, "(" + ConstantJavaType.LJAVA_UTIL_LIST + paramTypes + ")" + returnType));
    }

    private void setCallbackTypes(
            ApiCall call, List<GenericTypeInfo.ElementType> paramTypes, GenericTypeInfo.ElementType returnType)
            throws Swc4jByteCodeCompilerException {
        var callback = AstUtils.stripParentheses(call.args().get(0).getExpr());
        var resolver = compiler.getFunctionTypeResolver();
        if (!(callback instanceof Swc4jAstArrowExpr || callback instanceof Swc4jAstFnExpr)) {
            var function = compiler.getTypeResolver().inferElementType(callback);
            var signature = resolver.getFunctionTypeInfo(function);
            if (signature != null) {
                var sam = compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(
                        TypeConversionUtils.descriptorToInternalName(function.type()));
                var types = signature.getParameterTypes();
                int fixed = sam != null && sam.isVarArgs() ? types.size() - 1 : types.size();
                for (int i = 0; i < Math.min(fixed, paramTypes.size()); i++) {
                    resolver.checkCallbackParameter(callback, paramTypes.get(i), types.get(i));
                }
            }
        }
        compiler.getMemory().getCallbackTypes().put(callback,
                GenericTypeInfo.ofFunction(paramTypes, returnType));
    }

    /**
     * Get the type of a list with the elements of another one in another order.
     */
    private GenericTypeInfo toArrayTypeInfo(GenericTypeInfo typeInfo) {
        if (typeInfo == null || !typeInfo.isTuple()) {
            return typeInfo;
        }
        GenericTypeInfo.ElementType elementType = null;
        for (GenericTypeInfo.ElementType type : typeInfo.getElementTypes()) {
            elementType = compiler.getTypeResolver().getCommonType(elementType, new GenericTypeInfo.ElementType(
                    type.getBoxedType(), type.withoutLiterals()));
        }
        return elementType == null || ArithmeticUtils.isUnknown(compiler, elementType)
                ? null : GenericTypeInfo.ofArray(elementType);
    }
}
