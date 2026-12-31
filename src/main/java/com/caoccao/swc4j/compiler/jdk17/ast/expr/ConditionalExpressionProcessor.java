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
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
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
        GenericTypeInfo.ElementType type = returnTypeInfo != null && returnTypeInfo.type() != ReturnType.VOID
                ? returnTypeInfo.toElementType() : inferElementType(condExpr);
        generateBranches(code, classWriter, condExpr, expr ->
                compiler.getExpressionProcessor().generateOptionalValue(code, classWriter, expr, type));
    }

    private void generateBranches(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstCondExpr condExpr, BranchGenerator branchGenerator)
            throws Swc4jByteCodeCompilerException {
        List<Integer> alternateBranches =
                ConditionUtils.generateJump(compiler, code, classWriter, condExpr.getTest(), false, false);
        generateGuarded(condExpr, true, condExpr.getCons(), branchGenerator);
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, alternateBranches);
        generateGuarded(condExpr, false, condExpr.getAlt(), branchGenerator);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Generate a conditional expression whose value is not used.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param condExpr    the conditional expression
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateDiscarded(CodeBuilder code, ClassWriter classWriter, Swc4jAstCondExpr condExpr)
            throws Swc4jByteCodeCompilerException {
        generateBranches(code, classWriter, condExpr,
                expr -> compiler.getExpressionProcessor().generateDiscarded(code, classWriter, expr));
    }

    private void generateGuarded(
            Swc4jAstCondExpr condExpr, boolean outcome, ISwc4jAstExpr expr, BranchGenerator branchGenerator)
            throws Swc4jByteCodeCompilerException {
        TypeGuardUtils.enter(compiler, condExpr.getTest(), outcome, expr);
        try {
            branchGenerator.generate(expr);
        } finally {
            TypeGuardUtils.exit(compiler);
        }
    }

    /**
     * Infer the type of a conditional expression.
     *
     * @param condExpr the conditional expression
     * @return the type, whose descriptor is null if both branches are the null literal
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstCondExpr condExpr)
            throws Swc4jByteCodeCompilerException {
        return compiler.getTypeResolver().inferCommonType(
                new TypeResolver.Alternative(condExpr.getCons(), condExpr.getTest(), true),
                new TypeResolver.Alternative(condExpr.getAlt(), condExpr.getTest(), false));
    }

    @FunctionalInterface
    private interface BranchGenerator {
        void generate(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException;
    }
}
