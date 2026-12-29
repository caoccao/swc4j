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

import com.caoccao.swc4j.ast.clazz.Swc4jAstClass;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstSuper;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Finds and checks the call of another constructor, super() or this(). The JVM requires that each path through a
 * constructor makes exactly one such call before it uses the new object.
 */
public final class ConstructorUtils {
    private ConstructorUtils() {
    }

    /**
     * Check that a call of another constructor is allowed at the current position.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the call
     * @param name        the call for messages, super() or this()
     * @throws Swc4jByteCodeCompilerException if the call is not allowed
     */
    public static void checkConstructorCall(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String name)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String message = null;
        if (!context.isConstructor() || context.isStaticContext()
                || !classWriter.getClassName().equals(context.getLexicalClassInternalName())) {
            message = name + " can only be called in a constructor";
        } else if (code.getThisState() != CodeBuilder.ThisState.UNINITIALIZED) {
            message = "A constructor can call super() or this() only once";
        } else if (context.getCleanupDepth() > 0 || context.getCurrentContinueLabel() != null) {
            message = name + " cannot be called in a loop, in a try statement or after a using declaration";
        }
        if (message != null) {
            throw getException(compiler, ast, message);
        }
    }

    /**
     * Check that another constructor is called on every path that ends here.
     *
     * @param compiler the compiler
     * @param code     the code
     * @param ast      the constructor or the return statement
     * @throws Swc4jByteCodeCompilerException if the object is not initialized
     */
    public static void checkInitialized(ByteCodeCompiler compiler, CodeBuilder code, ISwc4jAst ast)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        if (context.isConstructor() && !context.isStaticContext() && code.isReachable()
                && code.getThisState() != CodeBuilder.ThisState.INITIALIZED) {
            throw getException(compiler, ast, "A constructor has to call super() on every path");
        }
    }

    /**
     * Find the statement at the top level of a constructor that calls another constructor.
     *
     * @param stmts the statements of the constructor
     * @return the index of the statement or -1 if there is none
     */
    public static int findTopLevelCall(List<ISwc4jAstStmt> stmts) {
        for (int i = 0; i < stmts.size(); i++) {
            if (getCallee(stmts.get(i)) != null) {
                return i;
            }
        }
        return -1;
    }

    /**
     * Get the callee of a statement that calls another constructor.
     *
     * @param stmt the statement
     * @return super or this, or null for any other statement
     */
    public static ISwc4jAst getCallee(ISwc4jAstStmt stmt) {
        return stmt instanceof Swc4jAstExprStmt exprStmt
                && AstUtils.stripParentheses(exprStmt.getExpr()) instanceof Swc4jAstCallExpr callExpr
                && isConstructorCall(callExpr) ? callExpr.getCallee() : null;
    }

    private static Swc4jByteCodeCompilerException getException(ByteCodeCompiler compiler, ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Check if a constructor calls another constructor anywhere, e.g. in both branches of an if statement.
     *
     * @param ast the body of the constructor or a part of it
     * @return true if there is a call outside of nested functions and classes
     */
    public static boolean hasConstructorCall(ISwc4jAst ast) {
        if (ast instanceof Swc4jAstCallExpr callExpr && isConstructorCall(callExpr)) {
            return true;
        }
        return !(ast instanceof Swc4jAstArrowExpr) && !(ast instanceof Swc4jAstFunction) && !(ast instanceof Swc4jAstClass)
                && ast.getChildNodes().stream().anyMatch(ConstructorUtils::hasConstructorCall);
    }

    private static boolean isConstructorCall(Swc4jAstCallExpr callExpr) {
        return callExpr.getCallee() instanceof Swc4jAstSuper
                || (ISwc4jAst) callExpr.getCallee() instanceof Swc4jAstThisExpr;
    }
}
