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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstIfStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generator for if statements.
 * <p>
 * Bytecode pattern for if without else:
 * <pre>
 *   [test expression]      // Stack: [boolean]
 *   ifeq END_LABEL         // Jump to end if false (0)
 *   [consequent statements]
 *   END_LABEL:
 * </pre>
 * <p>
 * Bytecode pattern for if-else:
 * <pre>
 *   [test expression]      // Stack: [boolean]
 *   ifeq ELSE_LABEL        // Jump to else if false (0)
 *   [consequent statements]
 *   goto END_LABEL
 *   ELSE_LABEL:
 *   [alternate statements]
 *   END_LABEL:
 * </pre>
 */
public final class IfStatementProcessor extends BaseAstProcessor<Swc4jAstIfStmt> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public IfStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstIfStmt ifStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        List<Integer> falseBranches =
                ConditionUtils.generateJump(compiler, code, classWriter, ifStmt.getTest(), false, false);
        generateBranch(code, classWriter, ifStmt, true, ifStmt.getCons(), returnTypeInfo);
        if (ifStmt.getAlt().isEmpty()) {
            CodeGeneratorUtils.patchBranches(code, falseBranches);
            return;
        }
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, falseBranches);
        generateBranch(code, classWriter, ifStmt, false, ifStmt.getAlt().get(), returnTypeInfo);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateBranch(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstIfStmt ifStmt,
            boolean outcome,
            ISwc4jAstStmt stmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        TypeGuardUtils.enter(compiler, ifStmt.getTest(), outcome);
        try {
            compiler.getStatementProcessor().generateInScope(code, classWriter, stmt, returnTypeInfo);
        } finally {
            TypeGuardUtils.exit(compiler);
        }
    }
}
