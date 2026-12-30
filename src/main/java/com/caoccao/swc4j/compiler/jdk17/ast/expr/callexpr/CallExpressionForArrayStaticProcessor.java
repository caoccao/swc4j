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

import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdentName;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.expr.lit.ArrayLiteralProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Processes call expressions for Array static methods.
 */
public final class CallExpressionForArrayStaticProcessor extends BaseAstProcessor<Swc4jAstCallExpr> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public CallExpressionForArrayStaticProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        if (!(callExpr.getCallee() instanceof Swc4jAstMemberExpr memberExpr)) {
            return;
        }
        String methodName = null;
        if (memberExpr.getProp() instanceof Swc4jAstIdentName propIdent) {
            methodName = propIdent.getSym();
        }
        if (methodName == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Array static method name not supported");
        }
        switch (methodName) {
            case ConstantJavaMethod.METHOD_IS_ARRAY -> generateIsArray(code, classWriter, callExpr);
            case ConstantJavaMethod.METHOD_FROM -> generateFrom(code, classWriter, callExpr, returnTypeInfo);
            case ConstantJavaMethod.METHOD_OF -> generateOf(code, classWriter, callExpr, returnTypeInfo);
            default ->
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Array." + methodName + "() not supported");
        }
    }

    private void generateFrom(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (callExpr.getArgs().isEmpty()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Array.from() requires an argument");
        }
        if (callExpr.getArgs().size() > 1) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "Array.from() with mapping function not supported");
        }
        var arg = callExpr.getArgs().get(0);
        if (arg.getSpread().isPresent()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arg, "Spread arguments not supported");
        }
        var cp = classWriter.getConstantPool();
        GenericTypeInfo.ElementType elementType = getDeclaredElementType(callExpr, returnTypeInfo);
        if (elementType != null) {
            generateTypedList(code, classWriter, arg, elementType);
            code.ldc(cp.addClass(TypeConversionUtils.toInternalName(elementType.type())));
            code.invokestatic(cp.addMethodRef(
                    ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_STATIC_API_UTILS,
                    ConstantJavaMethod.METHOD_FROM, "(Ljava/lang/Object;Ljava/lang/Class;)Ljava/util/ArrayList;"));
            return;
        }
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, arg.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
        int fromMethod = cp.addMethodRef(
                ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_STATIC_API_UTILS,
                ConstantJavaMethod.METHOD_FROM,
                ConstantJavaDescriptor.DESCRIPTOR_LJAVA_LANG_OBJECT__LJAVA_UTIL_ARRAYLIST);
        code.invokestatic(fromMethod);
    }

    private void generateIsArray(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        if (callExpr.getArgs().isEmpty()) {
            code.iconst(0);
            return;
        }
        var arg = callExpr.getArgs().get(0);
        if (arg.getSpread().isPresent()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arg, "Spread arguments not supported");
        }
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, arg.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
        for (Swc4jAstExprOrSpread otherArg : callExpr.getArgs().subList(1, callExpr.getArgs().size())) {
            // The function ignores the other arguments, but the call evaluates them
            if (otherArg.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), otherArg, "Spread arguments not supported");
            }
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, otherArg.getExpr());
        }
        var cp = classWriter.getConstantPool();
        int isArrayMethod = cp.addMethodRef(
                ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_STATIC_API_UTILS,
                ConstantJavaMethod.METHOD_IS_ARRAY,
                ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z);
        code.invokestatic(isArrayMethod);
    }

    private void generateOf(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType elementType = getDeclaredElementType(callExpr, returnTypeInfo);
        var cp = classWriter.getConstantPool();
        int arrayListClass = cp.addClass(ConstantJavaType.JAVA_UTIL_ARRAYLIST);
        int arrayListInit = cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYLIST, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V);
        int arrayListAdd = cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYLIST, ConstantJavaMethod.METHOD_ADD, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z);

        code.newInstance(arrayListClass);
        code.dup();
        code.invokespecial(arrayListInit);

        for (var arg : callExpr.getArgs()) {
            if (arg.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), arg, "Spread arguments not supported");
            }
            code.dup();
            compiler.getExpressionProcessor().generateElement(code, classWriter, arg.getExpr(), elementType);
            code.invokevirtual(arrayListAdd);
            code.pop();
        }
    }

    /**
     * Generate the argument of from(), whose elements have to fit the declared type.
     */
    private void generateTypedList(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstExprOrSpread arg, GenericTypeInfo.ElementType elementType)
            throws Swc4jByteCodeCompilerException {
        if (AstUtils.stripParentheses(arg.getExpr()) instanceof Swc4jAstArrayLit) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, arg.getExpr(),
                    ConstantJavaType.LJAVA_UTIL_LIST, GenericTypeInfo.ofArray(elementType));
            return;
        }
        GenericTypeInfo.ElementType sourceType = compiler.getTypeResolver().inferElementType(arg.getExpr());
        if (sourceType.type() != null && IterationUtils.getIterationType(compiler, sourceType.type()) != null
                && !LiteralTypeUtils.isFittingType(
                compiler, IterationUtils.getSpreadType(compiler, sourceType), elementType)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arg, "The elements of "
                    + AstUtils.getSourceText(compiler, arg.getExpr()) + " do not fit the type "
                    + TypeConversionUtils.descriptorToTypeName(elementType.type()));
        }
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, arg.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
    }

    /**
     * Get the declared type of the elements of the result.
     *
     * @return the type or null if the arguments decide about it
     */
    private GenericTypeInfo.ElementType getDeclaredElementType(Swc4jAstCallExpr callExpr, ReturnTypeInfo returnTypeInfo)
            throws Swc4jByteCodeCompilerException {
        List<GenericTypeInfo.ElementType> typeArguments =
                compiler.getTypeResolver().toTypeArguments(callExpr.getTypeArgs());
        GenericTypeInfo typeInfo = returnTypeInfo == null ? null : returnTypeInfo.genericTypeInfo();
        GenericTypeInfo.ElementType type = !typeArguments.isEmpty() ? typeArguments.get(0)
                : typeInfo != null && typeInfo.isArray() ? typeInfo.getElementType() : null;
        return type == null || ConstantJavaType.ABBR_VOID.equals(type.type()) ? null
                : new GenericTypeInfo.ElementType(type.getBoxedType(), type.genericTypeInfo());
    }

    /**
     * Infer the types of the elements of the result.
     *
     * @param callExpr the call
     * @return the type information or null if the elements are not known
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo inferTypeInfo(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType declaredType = getDeclaredElementType(callExpr, null);
        if (declaredType != null) {
            return GenericTypeInfo.ofArray(declaredType);
        }
        boolean isFrom = callExpr.getCallee() instanceof Swc4jAstMemberExpr memberExpr
                && ConstantJavaMethod.METHOD_FROM.equals(compiler.getTypeResolver().extractMemberExprPropName(memberExpr));
        GenericTypeInfo.ElementType elementType = null;
        for (Swc4jAstExprOrSpread arg : callExpr.getArgs()) {
            GenericTypeInfo.ElementType type = compiler.getTypeResolver().inferElementType(arg.getExpr());
            if (isFrom) {
                return ArrayLiteralProcessor.toElementTypeInfo(compiler, IterationUtils.getSpreadType(compiler, type));
            }
            elementType = compiler.getTypeResolver().getCommonType(elementType, type);
        }
        return ArrayLiteralProcessor.toElementTypeInfo(compiler, elementType);
    }
}
