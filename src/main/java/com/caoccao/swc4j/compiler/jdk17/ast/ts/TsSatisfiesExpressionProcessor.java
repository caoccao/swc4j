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

package com.caoccao.swc4j.compiler.jdk17.ast.ts;

import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCondExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsSatisfiesExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * The type Ts satisfies expression processor.
 */
public final class TsSatisfiesExpressionProcessor extends BaseAstProcessor<Swc4jAstTsSatisfiesExpr> {
    /**
     * Instantiates a new Ts satisfies expression processor.
     *
     * @param compiler the compiler
     */
    public TsSatisfiesExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstTsSatisfiesExpr satisfiesExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = satisfiesExpr.getExpr();
        if (!LiteralTypeUtils.isFitting(
                compiler, expr, compiler.getTypeResolver().toValueType(satisfiesExpr.getTypeAnn()))) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), satisfiesExpr,
                    "The expression does not satisfy the type "
                            + AstUtils.getSourceText(compiler, satisfiesExpr.getTypeAnn()));
        }
        boolean isTyped = returnTypeInfo != null
                && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(TypeConversionUtils.getReturnDescriptor(returnTypeInfo));
        if (AstUtils.stripParentheses(expr) instanceof Swc4jAstCondExpr) {
            var type = inferElementType(satisfiesExpr);
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, type.type(), type.genericTypeInfo());
        } else if (!LiteralUtils.isContextual(expr)
                || isTyped && !compiler.getObjectLiteralProcessor().isInstanceType(inferElementType(satisfiesExpr).type())) {
            compiler.getExpressionProcessor().generate(code, classWriter, expr, returnTypeInfo);
        } else {
            GenericTypeInfo.ElementType type = inferElementType(satisfiesExpr);
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, type.type(), type.genericTypeInfo());
        }
    }

    /**
     * Infer the type of an expression, for which the declared type is the context.
     *
     * @param satisfiesExpr the expression
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstTsSatisfiesExpr satisfiesExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(satisfiesExpr.getExpr());
        if (expr instanceof Swc4jAstCondExpr conditional
                && LiteralUtils.isContextual(conditional.getCons()) && LiteralUtils.isContextual(conditional.getAlt())) {
            return compiler.getTypeResolver().toValueType(satisfiesExpr.getTypeAnn());
        }
        if (!LiteralUtils.isContextual(expr)) {
            return compiler.getTypeResolver().inferElementType(expr);
        }
        GenericTypeInfo.ElementType declaredType =
                compiler.getTypeResolver().toValueType(satisfiesExpr.getTypeAnn());
        // The parameters of a function get their types from the declared type
        boolean isFunction = expr instanceof Swc4jAstArrowExpr || expr instanceof Swc4jAstFnExpr;
        return isFunction ? declaredType : LiteralTypeUtils.getSatisfiedType(
                compiler, expr, compiler.getTypeResolver().inferElementType(expr), declaredType);
    }

}
