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

import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTryStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.memory.CleanupScope;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Runs finally blocks and closes resources where a statement leaves their protected regions.
 */
public final class CleanupUtils {
    private CleanupUtils() {
    }

    /**
     * Add the entries of a handler for the protected parts of a range. The copies of the cleanup in the range
     * are not protected, so a cleanup that throws does not run again.
     *
     * @param code         the code builder
     * @param cleanupScope the protected region
     * @param startPc      the start of the range
     * @param endPc        the end of the range
     * @param handlerPc    the offset of the handler
     * @param catchType    the index of the exception class, 0 for every exception
     */
    public static void addExceptionHandlers(
            CodeBuilder code, CleanupScope cleanupScope, int startPc, int endPc, int handlerPc, int catchType) {
        for (CleanupScope.Range range : cleanupScope.getProtectedRanges(startPc, endPc)) {
            code.addExceptionHandler(range.startPc(), range.endPc(), handlerPc, catchType);
        }
    }

    /**
     * Leave protected regions, from the innermost one to the outermost one, and jump or return.
     *
     * @param compiler       the compiler
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param targetDepth    the number of the regions around the target of the jump, 0 for a return
     * @param returnTypeInfo the return type of the function
     * @param exit           emits the jump or the return
     * @throws Swc4jByteCodeCompilerException if a cleanup cannot be generated
     */
    public static void generateExit(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            int targetDepth,
            ReturnTypeInfo returnTypeInfo,
            Runnable exit) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        List<CleanupScope> leftScopes = new ArrayList<>();
        for (int depth = context.getCleanupDepth() - 1; depth >= targetDepth && code.isReachable(); depth--) {
            CleanupScope cleanupScope = context.getCleanupScope(depth);
            cleanupScope.openGap(code.getCurrentOffset());
            leftScopes.add(cleanupScope);
            // The cleanup is outside of its own region, so a return in it leaves the outer regions only
            context.runBeforeCleanupScope(depth, () -> {
                if (cleanupScope.getResourceSlot() != null) {
                    UsingResourceUtils.generateInlineClose(code, classWriter, cleanupScope.getResourceSlot());
                } else if (cleanupScope.getFinallyBlock() != null) {
                    generateFinallyBlock(compiler, code, classWriter, cleanupScope.getFinallyBlock(), returnTypeInfo);
                }
            });
        }
        if (code.isReachable()) {
            exit.run();
        }
        for (CleanupScope cleanupScope : leftScopes) {
            cleanupScope.closeGap(code.getCurrentOffset());
        }
    }

    /**
     * Generate a copy of a finally block. Each exit from the protected region has its own copy, so the size of nested
     * blocks grows exponentially. This is an error before the copies use up the memory.
     *
     * @param compiler       the compiler
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param finallyBlock   the finally block
     * @param returnTypeInfo the return type of the function
     * @throws Swc4jByteCodeCompilerException if the block cannot be generated
     */
    public static void generateFinallyBlock(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBlockStmt finallyBlock,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        TypeGuardUtils.enterBlock(compiler);
        if (finallyBlock.getParent() instanceof Swc4jAstTryStmt tryStmt) {
            // The block runs after some of the assignments in the other clauses
            TypeGuardUtils.exitStatement(compiler, tryStmt.getBlock());
            if (tryStmt.getHandler().isPresent()) {
                TypeGuardUtils.exitStatement(compiler, tryStmt.getHandler().get().getBody());
            }
        }
        compiler.getStatementProcessor().generate(code, classWriter, finallyBlock, returnTypeInfo);
        TypeGuardUtils.exit(compiler);
        // The final code can be smaller, because it has no instructions that are never executed
        if (code.getCurrentOffset() > 2 * ClassWriter.MAX_CODE_LENGTH) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(),
                    finallyBlock, "The code of the function has more than " + ClassWriter.MAX_CODE_LENGTH
                    + " bytes, because each exit from a 'try' statement has a copy of the 'finally' block");
        }
    }
}
