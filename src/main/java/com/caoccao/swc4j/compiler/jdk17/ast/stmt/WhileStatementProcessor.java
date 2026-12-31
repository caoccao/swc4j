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

import com.caoccao.swc4j.ast.stmt.Swc4jAstWhileStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LoopUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generator for while loops.
 * <p>
 * Bytecode pattern matching javac output:
 * <pre>
 *   TEST_LABEL:            // Loop entry point
 *   [load left operand]
 *   [load right operand]
 *   if_icmpge END_LABEL    // Direct comparison jump (for i &lt; 10: if i &gt;= 10, exit)
 *   [body statements]
 *   goto TEST_LABEL        // Jump back to test (backward jump)
 *   END_LABEL:             // Break target
 * </pre>
 */
public final class WhileStatementProcessor extends BaseAstProcessor<Swc4jAstWhileStmt> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public WhileStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstWhileStmt whileStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        List<String> labelNames = compiler.getMemory().getCompilationContext().popPendingLabelNames();
        List<Integer> endBranches = new ArrayList<>();
        LoopUtils.generateLoop(
                compiler,
                code,
                classWriter,
                labelNames,
                whileStmt.getBody(),
                whileStmt.getTest(),
                returnTypeInfo,
                () -> endBranches.addAll(
                        ConditionUtils.generateJump(compiler, code, classWriter, whileStmt.getTest(), false, true)),
                null);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }
}
