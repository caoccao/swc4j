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

import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBool;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.miscs.Swc4jAstSwitchCase;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBreakStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstContinueStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstIfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstReturnStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstSwitchStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstThrowStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Utility class for control flow analysis.
 */
public final class ControlFlowUtils {
    private ControlFlowUtils() {
    }

    /**
     * Get the outcome that the condition of an if statement has in the statements after it, because one of its branches
     * never ends normally.
     *
     * @param compiler the compiler
     * @param stmt     the statement
     * @return the outcome or null if the statement tells nothing about its condition
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static Boolean getOutcomeAfter(ByteCodeCompiler compiler, ISwc4jAstStmt stmt)
            throws Swc4jByteCodeCompilerException {
        if (!(stmt instanceof Swc4jAstIfStmt ifStmt)) {
            return null;
        }
        boolean isConsLeft = isLeft(compiler, ifStmt.getCons());
        boolean isAltLeft = ifStmt.getAlt().isPresent() && isLeft(compiler, ifStmt.getAlt().get());
        return isConsLeft == isAltLeft ? null : isAltLeft;
    }

    /**
     * Can a statement of a switch statement end the switch statement.
     */
    private static boolean hasBreak(ISwc4jAst ast) {
        return ast instanceof Swc4jAstBreakStmt || !(ast instanceof ISwc4jAstExpr)
                && ast.getChildNodes().stream().anyMatch(ControlFlowUtils::hasBreak);
    }

    /**
     * Checks if the given expression is a constant true value.
     * This includes literal {@code true} and non-zero numeric literals.
     *
     * @param testExpr the expression to check
     * @return {@code true} if the expression is a constant truthy value
     */
    public static boolean isConstantTrue(ISwc4jAstExpr testExpr) {
        if (testExpr instanceof Swc4jAstBool bool) {
            return bool.isValue();
        }
        if (testExpr instanceof Swc4jAstNumber number) {
            // getRaw returns an Optional, so comparing it with a String is always false
            return number.getValue() != 0;
        }
        return false;
    }

    /**
     * Does a statement always leave the block that contains it.
     */
    private static boolean isLeft(ByteCodeCompiler compiler, ISwc4jAstStmt stmt) throws Swc4jByteCodeCompilerException {
        if (stmt instanceof Swc4jAstBlockStmt blockStmt) {
            for (ISwc4jAstStmt innerStmt : blockStmt.getStmts()) {
                if (isLeft(compiler, innerStmt)) {
                    return true;
                }
            }
            return false;
        }
        if (stmt instanceof Swc4jAstIfStmt ifStmt) {
            return ifStmt.getAlt().isPresent()
                    && isLeft(compiler, ifStmt.getCons()) && isLeft(compiler, ifStmt.getAlt().get());
        }
        return stmt instanceof Swc4jAstReturnStmt || stmt instanceof Swc4jAstThrowStmt
                || stmt instanceof Swc4jAstBreakStmt || stmt instanceof Swc4jAstContinueStmt
                || stmt instanceof Swc4jAstExprStmt exprStmt
                && compiler.getCallExpressionProcessor().isReturningNever(exprStmt.getExpr());
    }

    /**
     * Do statements always leave the block that contains them.
     *
     * @param compiler the compiler
     * @param stmts    the statements
     * @return true : yes, false : no
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static boolean isLeft(ByteCodeCompiler compiler, List<ISwc4jAstStmt> stmts)
            throws Swc4jByteCodeCompilerException {
        for (ISwc4jAstStmt stmt : stmts) {
            if (isLeft(compiler, stmt)) {
                return true;
            }
        }
        return false;
    }

    /**
     * Do all clauses of a switch statement leave the function or a loop around it, so that the statements after it only run
     * if no label has the value.
     *
     * @param compiler   the compiler
     * @param switchStmt the switch statement
     * @return true : yes, false : no
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static boolean isLeftByAllClauses(ByteCodeCompiler compiler, Swc4jAstSwitchStmt switchStmt)
            throws Swc4jByteCodeCompilerException {
        List<Swc4jAstSwitchCase> cases = switchStmt.getCases();
        for (int i = 0; i < cases.size(); i++) {
            List<ISwc4jAstStmt> stmts = cases.get(i).getCons();
            boolean isContinued = stmts.isEmpty() && i < cases.size() - 1;
            if (cases.get(i).getTest().isEmpty() || !isContinued && !isLeft(compiler, stmts)
                    || stmts.stream().anyMatch(ControlFlowUtils::hasBreak)) {
                return false;
            }
        }
        return !cases.isEmpty();
    }
}
