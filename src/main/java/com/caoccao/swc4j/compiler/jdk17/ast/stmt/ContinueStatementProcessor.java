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

package com.caoccao.swc4j.compiler.jdk17.ast.stmt;

import com.caoccao.swc4j.ast.stmt.Swc4jAstContinueStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CleanupUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.LoopLabelInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Generator for continue statements.
 * <p>
 * Continue statements skip to the next iteration of the innermost loop (or labeled loop)
 * by jumping to the update label (or test label if no update).
 * If there are pending finally blocks (from enclosing try-finally statements), they are
 * executed before the continue.
 * <p>
 * Bytecode pattern (without finally):
 * <pre>
 *   goto UPDATE_LABEL      // Jump to continue target
 * </pre>
 * <p>
 * Bytecode pattern (with finally):
 * <pre>
 *   [finally block code]   // Execute pending finally blocks
 *   goto UPDATE_LABEL      // Jump to continue target
 * </pre>
 */
public final class ContinueStatementProcessor extends BaseAstProcessor<Swc4jAstContinueStmt> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ContinueStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Generate bytecode for a continue statement.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param continueStmt   the continue statement AST node
     * @param returnTypeInfo return type information (unused for continue statements)
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstContinueStmt continueStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LoopLabelInfo label;
        if (continueStmt.getLabel().isPresent()) {
            String labelName = continueStmt.getLabel().get().getSym();
            label = context.getLabeledContinueLabel(labelName);
            if (label == null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), continueStmt,
                        "Label '" + labelName + "' not found for continue statement");
            }
        } else {
            label = context.getCurrentContinueLabel();
            if (label == null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), continueStmt,
                        "Continue statement outside of loop");
            }
        }
        // Only the protected regions inside of the target are left
        CleanupUtils.generateExit(compiler, code, classWriter, label.getCleanupDepth(), returnTypeInfo, () -> {
            int gotoPc = code.getCurrentOffset();
            code.goto_w(0);
            label.addPatchPosition(gotoPc + 1, gotoPc);
        });
    }
}
