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

import com.caoccao.swc4j.ast.stmt.Swc4jAstDoWhileStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.LoopLabelInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generator for do-while loops.
 * <p>
 * Bytecode pattern matching javac output:
 * <pre>
 *   BODY_LABEL:            // Loop entry point (body first)
 *   [body statements]
 *   TEST_LABEL:            // Continue target (before test)
 *   [load left operand]
 *   [load right operand]
 *   if_icmplt BODY_LABEL   // Jump back if condition TRUE (inverted from while)
 *   END_LABEL:             // Break target
 * </pre>
 * <p>
 * Key differences from while loops:
 * - Body executes FIRST, before any condition check
 * - Conditional jump uses ifne/if_icmplt etc. to jump BACK if TRUE (not ifeq to exit if false)
 * - Body always executes at least once
 * - Continue jumps to test label (before condition evaluation)
 */
public final class DoWhileStatementProcessor extends BaseAstProcessor<Swc4jAstDoWhileStmt> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public DoWhileStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstDoWhileStmt doWhileStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        List<String> labelNames = context.popPendingLabelNames();
        int bodyPc = code.getCurrentOffset();
        LoopLabelInfo breakLabel = new LoopLabelInfo(labelNames);
        LoopLabelInfo continueLabel = new LoopLabelInfo(labelNames);
        context.pushBreakLabel(breakLabel);
        context.pushContinueLabel(continueLabel);
        compiler.getStatementProcessor().generateInScope(code, classWriter, doWhileStmt.getBody(), returnTypeInfo);
        context.popBreakLabel();
        context.popContinueLabel();
        CodeGeneratorUtils.patchLabelPositions(code, continueLabel, code.getCurrentOffset());
        if (code.isReachable()) {
            // The test is not reached if the body always leaves the loop
            for (int branch : ConditionUtils.generateJump(compiler, code, classWriter, doWhileStmt.getTest(), true, true)) {
                code.patchShort(branch + 1, bodyPc - branch);
            }
        }
        CodeGeneratorUtils.patchLabelPositions(code, breakLabel, code.getCurrentOffset());
    }
}
