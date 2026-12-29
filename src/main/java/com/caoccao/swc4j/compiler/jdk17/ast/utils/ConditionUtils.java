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

import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Evaluates the conditions of statements and expressions.
 * <p>
 * A condition is false if it is false, null, zero, NaN or an empty string.
 */
public final class ConditionUtils {
    private static final String TRUTHINESS_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/TruthinessApiUtils";

    private ConditionUtils() {
    }

    /**
     * Convert the value on the stack to a condition.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param type        the type of the value
     * @throws Swc4jByteCodeCompilerException if the value cannot be a condition
     */
    public static void convertToCondition(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String type)
            throws Swc4jByteCodeCompilerException {
        String parameterType;
        if (type == null || ConstantJavaType.ABBR_VOID.equals(type)) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, "A condition needs a value");
        }
        switch (type) {
            case ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_BYTE, ConstantJavaType.ABBR_CHARACTER,
                 ConstantJavaType.ABBR_SHORT, ConstantJavaType.ABBR_INTEGER -> {
                return; // Every int except for zero is true
            }
            case ConstantJavaType.ABBR_LONG -> {
                code.lconst(0);
                code.lcmp();
                return;
            }
            case ConstantJavaType.ABBR_FLOAT -> {
                code.f2d();
                parameterType = ConstantJavaType.ABBR_DOUBLE;
            }
            case ConstantJavaType.ABBR_DOUBLE -> parameterType = ConstantJavaType.ABBR_DOUBLE;
            default -> parameterType = ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                TRUTHINESS_API_UTILS, "isTruthy", "(" + parameterType + ")" + ConstantJavaType.ABBR_BOOLEAN));
    }

    /**
     * Load true, or false if one of the branches jumps here.
     *
     * @param code          the code builder
     * @param falseBranches the branches of the false value
     */
    public static void generateBoolean(CodeBuilder code, List<Integer> falseBranches) {
        code.iconst(1);
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, falseBranches);
        code.iconst(0);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Compare two ints on the stack and jump.
     *
     * @param code      the code builder
     * @param op        the comparison
     * @param jumpValue the result that jumps
     */
    public static void generateIntBranch(CodeBuilder code, Swc4jAstBinaryOp op, boolean jumpValue) {
        switch (op) {
            case EqEq, EqEqEq -> {
                if (jumpValue) {
                    code.if_icmpeq(0);
                } else {
                    code.if_icmpne(0);
                }
            }
            case NotEq, NotEqEq -> {
                if (jumpValue) {
                    code.if_icmpne(0);
                } else {
                    code.if_icmpeq(0);
                }
            }
            case Lt -> {
                if (jumpValue) {
                    code.if_icmplt(0);
                } else {
                    code.if_icmpge(0);
                }
            }
            case LtEq -> {
                if (jumpValue) {
                    code.if_icmple(0);
                } else {
                    code.if_icmpgt(0);
                }
            }
            case Gt -> {
                if (jumpValue) {
                    code.if_icmpgt(0);
                } else {
                    code.if_icmple(0);
                }
            }
            default -> {
                if (jumpValue) {
                    code.if_icmpge(0);
                } else {
                    code.if_icmplt(0);
                }
            }
        }
    }

    /**
     * Jump if a condition has a value. Constant conditions either jump always or never.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param testExpr    the condition
     * @param jumpValue   the value of the condition that jumps
     * @param isLoop      true to follow a constant condition, as in while (true)
     * @return the branches to patch, see {@link CodeGeneratorUtils#patchBranches(CodeBuilder, List)}
     * @throws Swc4jByteCodeCompilerException if the condition cannot be generated
     */
    public static List<Integer> generateJump(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr testExpr,
            boolean jumpValue,
            boolean isLoop) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr expr = AstUtils.stripParentheses(testExpr);
        List<Integer> branches = new ArrayList<>();
        if (isLoop && ControlFlowUtils.isConstantTrue(expr)) {
            if (jumpValue) {
                branches.add(code.getCurrentOffset());
                code.gotoLabel(0);
            }
            return branches;
        }
        if (expr instanceof Swc4jAstUnaryExpr unaryExpr && unaryExpr.getOp() == Swc4jAstUnaryOp.Bang) {
            return generateJump(compiler, code, classWriter, unaryExpr.getArg(), !jumpValue, false);
        }
        if (expr instanceof Swc4jAstBinExpr binExpr) {
            Swc4jAstBinaryOp op = binExpr.getOp();
            if (op == Swc4jAstBinaryOp.LogicalAnd || op == Swc4jAstBinaryOp.LogicalOr) {
                // The left operand decides alone if it is false for && or true for ||
                boolean decidingValue = op == Swc4jAstBinaryOp.LogicalOr;
                List<Integer> decidedBranches =
                        generateJump(compiler, code, classWriter, binExpr.getLeft(), decidingValue, false);
                // The right operand is only evaluated if the left one does not decide
                TypeGuardUtils.enter(compiler, binExpr.getLeft(), !decidingValue, binExpr.getRight());
                try {
                    branches.addAll(generateJump(compiler, code, classWriter, binExpr.getRight(), jumpValue, false));
                } finally {
                    TypeGuardUtils.exit(compiler);
                }
                if (decidingValue == jumpValue) {
                    branches.addAll(decidedBranches);
                } else {
                    CodeGeneratorUtils.patchBranches(code, decidedBranches);
                }
                return branches;
            }
            if (isIntComparison(compiler, binExpr)) {
                compiler.getExpressionProcessor().generateValue(code, classWriter, binExpr.getLeft(), null);
                compiler.getExpressionProcessor().generateValue(code, classWriter, binExpr.getRight(), null);
                branches.add(code.getCurrentOffset());
                generateIntBranch(code, op, jumpValue);
                return branches;
            }
        }
        String type = compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null);
        convertToCondition(compiler, code, classWriter, expr, type);
        branches.add(code.getCurrentOffset());
        if (jumpValue) {
            code.ifne(0);
        } else {
            code.ifeq(0);
        }
        return branches;
    }

    private static boolean isIntComparison(ByteCodeCompiler compiler, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        return switch (binExpr.getOp()) {
            case EqEq, EqEqEq, NotEq, NotEqEq, Lt, LtEq, Gt, GtEq ->
                    ConstantJavaType.ABBR_INTEGER.equals(compiler.getTypeResolver().inferTypeFromExpr(binExpr.getLeft()))
                            && ConstantJavaType.ABBR_INTEGER.equals(compiler.getTypeResolver().inferTypeFromExpr(binExpr.getRight()));
            default -> false;
        };
    }
}
