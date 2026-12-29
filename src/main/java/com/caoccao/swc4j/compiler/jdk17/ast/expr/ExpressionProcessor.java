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

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.expr.lit.*;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Main processor for expression AST nodes, delegates to specialized processors.
 */
public final class ExpressionProcessor extends BaseAstProcessor<ISwc4jAstExpr> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static boolean isIntOnStack(String type) {
        return ConstantJavaType.ABBR_BOOLEAN.equals(type) || ConstantJavaType.ABBR_BYTE.equals(type)
                || ConstantJavaType.ABBR_CHARACTER.equals(type) || ConstantJavaType.ABBR_SHORT.equals(type)
                || ConstantJavaType.ABBR_INTEGER.equals(type);
    }

    /**
     * Generate an expression. The type info is the contract for the value on the stack: the value is converted to
     * it. Without a type info, the value has the type that the type resolver infers for the expression.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param expr           the expression
     * @param returnTypeInfo the type that the value needs to have, or null
     * @throws Swc4jByteCodeCompilerException if the expression is not supported or its value cannot be converted
     */
    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generateConverted(code, classWriter, expr, returnTypeInfo);
    }

    private void generateByType(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstTsAsExpr tsAsExpr) {
            compiler.getTsAsExpressionProcessor().generate(code, classWriter, tsAsExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            compiler.getTsNonNullExpressionProcessor().generate(code, classWriter, tsNonNullExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsTypeAssertion tsTypeAssertion) {
            compiler.getTsTypeAssertionExpressionProcessor().generate(code, classWriter, tsTypeAssertion, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsConstAssertion tsConstAssertion) {
            compiler.getTsConstAssertionExpressionProcessor().generate(code, classWriter, tsConstAssertion, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsSatisfiesExpr tsSatisfiesExpr) {
            compiler.getTsSatisfiesExpressionProcessor().generate(code, classWriter, tsSatisfiesExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTsInstantiation tsInstantiation) {
            compiler.getTsInstantiationExpressionProcessor().generate(code, classWriter, tsInstantiation, returnTypeInfo);
        } else if (expr instanceof Swc4jAstStr str) {
            compiler.getStringLiteralProcessor().generate(code, classWriter, str, returnTypeInfo);
        } else if (expr instanceof Swc4jAstNumber number) {
            compiler.getNumberLiteralProcessor().generate(code, classWriter, number, returnTypeInfo);
        } else if (expr instanceof Swc4jAstBigInt bigInt) {
            compiler.getBigIntLiteralProcessor().generate(code, classWriter, bigInt, returnTypeInfo);
        } else if (expr instanceof Swc4jAstBool bool) {
            compiler.getBoolLiteralProcessor().generate(code, classWriter, bool, returnTypeInfo);
        } else if (expr instanceof Swc4jAstNull nullLit) {
            compiler.getNullLiteralProcessor().generate(code, classWriter, nullLit, returnTypeInfo);
        } else if (expr instanceof Swc4jAstRegex regex) {
            compiler.getRegexLiteralProcessor().generate(code, classWriter, regex, returnTypeInfo);
        } else if (expr instanceof Swc4jAstArrayLit arrayLit) {
            compiler.getArrayLiteralProcessor().generate(code, classWriter, arrayLit, returnTypeInfo);
        } else if (expr instanceof Swc4jAstObjectLit objectLit) {
            compiler.getObjectLiteralProcessor().generate(code, classWriter, objectLit, returnTypeInfo);
        } else if (expr instanceof Swc4jAstIdent ident) {
            compiler.getIdentifierProcessor().generate(code, classWriter, ident, returnTypeInfo);
        } else if (expr instanceof Swc4jAstMemberExpr memberExpr) {
            compiler.getMemberExpressionProcessor().generate(code, classWriter, memberExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            compiler.getCallExpressionProcessor().generate(code, classWriter, callExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstNewExpr newExpr) {
            compiler.getNewExpressionProcessor().generate(code, classWriter, newExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstAssignExpr assignExpr) {
            compiler.getAssignExpressionProcessor().generate(code, classWriter, assignExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstBinExpr binExpr) {
            compiler.getBinaryExpressionProcessor().generate(code, classWriter, binExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstUnaryExpr unaryExpr) {
            compiler.getUnaryExpressionProcessor().generate(code, classWriter, unaryExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstUpdateExpr updateExpr) {
            compiler.getUpdateExpressionProcessor().generate(code, classWriter, updateExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstOptChainExpr optChainExpr) {
            compiler.getOptionalChainExpressionProcessor().generate(code, classWriter, optChainExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstCondExpr condExpr) {
            compiler.getConditionalExpressionProcessor().generate(code, classWriter, condExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstParenExpr parenExpr) {
            compiler.getParenExpressionProcessor().generate(code, classWriter, parenExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstSeqExpr seqExpr) {
            compiler.getSeqExpressionProcessor().generate(code, classWriter, seqExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstThisExpr thisExpr) {
            compiler.getThisExpressionProcessor().generate(code, classWriter, thisExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstSuperPropExpr superPropExpr) {
            ValueLocation.of(compiler, superPropExpr).generateValue(code, classWriter);
        } else if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            compiler.getArrowExpressionProcessor().generate(code, classWriter, arrowExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstFnExpr fnExpr) {
            compiler.getFunctionExpressionProcessor().generate(code, classWriter, fnExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstClassExpr classExpr) {
            compiler.getClassExpressionProcessor().generate(code, classWriter, classExpr, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTpl tpl) {
            compiler.getTemplateLiteralProcessor().generate(code, classWriter, tpl, returnTypeInfo);
        } else if (expr instanceof Swc4jAstTaggedTpl taggedTpl) {
            compiler.getTaggedTemplateLiteralProcessor().generate(code, classWriter, taggedTpl, returnTypeInfo);
        } else {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), expr, "Unsupported expression type: " + expr.getClass().getSimpleName());
        }
    }

    private String generateConverted(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        boolean hasTarget = returnTypeInfo != null && returnTypeInfo.type() != ReturnType.VOID;
        String staticType = compiler.getTypeResolver().inferTypeFromExpr(expr);
        if (staticType == null) {
            staticType = CodeBuilder.TYPE_NULL;
        }
        int depth = code.getStackDepth();
        generateByType(code, classWriter, expr, hasTarget ? returnTypeInfo : null);
        if (code.getStackDepth() <= depth) {
            if (hasTarget) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), expr, "A value is required, but the expression has none");
            }
            return ConstantJavaType.ABBR_VOID;
        }
        String type = code.getTopType();
        String targetType = hasTarget ? TypeConversionUtils.getReturnDescriptor(returnTypeInfo) : staticType;
        if (isIntOnStack(type)) {
            // The stack does not tell a boolean from an int. A literal can have the wanted type already.
            type = isIntOnStack(staticType) ? staticType : isIntOnStack(targetType) ? targetType : type;
        }
        if (ConstantJavaType.ABBR_VOID.equals(targetType) || CodeBuilder.TYPE_NULL.equals(targetType)) {
            return type;
        }
        ValueConversionUtils.convert(compiler, code, classWriter, expr, type, targetType);
        return targetType;
    }

    /**
     * Generate an expression only for its side effects.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param expr        the expression
     * @throws Swc4jByteCodeCompilerException if the expression is not supported
     */
    public void generateDiscarded(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstAssignExpr assignExpr) {
            compiler.getAssignExpressionProcessor().generate(code, classWriter, assignExpr, null, false);
        } else if (innerExpr instanceof Swc4jAstUpdateExpr updateExpr) {
            compiler.getUpdateExpressionProcessor().generate(code, classWriter, updateExpr, null, false);
        } else if (innerExpr instanceof Swc4jAstSeqExpr seqExpr) {
            for (ISwc4jAstExpr childExpr : seqExpr.getExprs()) {
                generateDiscarded(code, classWriter, childExpr);
            }
        } else {
            int depth = code.getStackDepth();
            generateByType(code, classWriter, innerExpr, null);
            code.discardTo(depth);
        }
    }

    /**
     * Generate an expression whose value has a given type.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param expr        the expression
     * @param targetType  the descriptor of the type that the value needs to have, or null for the inferred one
     * @return the type of the value on the stack: a descriptor, {@link CodeBuilder#TYPE_NULL} for a null, or void
     * if the expression has no value
     * @throws Swc4jByteCodeCompilerException if the expression is not supported or its value cannot be converted
     */
    public String generateValue(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            String targetType) throws Swc4jByteCodeCompilerException {
        ReturnTypeInfo returnTypeInfo = targetType == null || CodeBuilder.TYPE_NULL.equals(targetType)
                ? null : ReturnTypeInfo.of(getSourceCode(), expr, targetType);
        return generateConverted(code, classWriter, expr, returnTypeInfo);
    }
}
