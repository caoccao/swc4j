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

import com.caoccao.swc4j.ast.expr.Swc4jAstCondExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Processes conditional (ternary) expressions (test ? consequent : alternate).
 */
public final class ConditionalExpressionProcessor extends BaseAstProcessor<Swc4jAstCondExpr> {
    /**
     * Constructs a new ConditionalExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public ConditionalExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCondExpr condExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        // Both branches produce the type that the surroundings want, or their common type
        String type = returnTypeInfo != null && returnTypeInfo.type() != ReturnType.VOID
                ? TypeConversionUtils.getReturnDescriptor(returnTypeInfo)
                : inferType(condExpr);
        List<Integer> alternateBranches =
                ConditionUtils.generateJump(compiler, code, classWriter, condExpr.getTest(), false, false);
        compiler.getExpressionProcessor().generateOptionalValue(code, classWriter, condExpr.getCons(), type);
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, alternateBranches);
        compiler.getExpressionProcessor().generateOptionalValue(code, classWriter, condExpr.getAlt(), type);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Generates a conditional expression whose result is not used, so the operands do not need a value.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param condExpr    the expression
     * @throws Swc4jByteCodeCompilerException if an operand cannot be generated
     */
    public void generateDiscarded(CodeBuilder code, ClassWriter classWriter, Swc4jAstCondExpr condExpr)
            throws Swc4jByteCodeCompilerException {
        List<Integer> alternateBranches =
                ConditionUtils.generateJump(compiler, code, classWriter, condExpr.getTest(), false, false);
        compiler.getExpressionProcessor().generateDiscarded(code, classWriter, condExpr.getCons());
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, alternateBranches);
        compiler.getExpressionProcessor().generateDiscarded(code, classWriter, condExpr.getAlt());
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Infer the type of a conditional expression.
     *
     * @param condExpr the conditional expression
     * @return the common type of both branches, or null if both are null
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public String inferType(Swc4jAstCondExpr condExpr) throws Swc4jByteCodeCompilerException {
        return compiler.getTypeResolver().getCommonType(
                compiler.getTypeResolver().inferTypeFromExpr(condExpr.getCons()),
                compiler.getTypeResolver().inferTypeFromExpr(condExpr.getAlt()));
    }
}
