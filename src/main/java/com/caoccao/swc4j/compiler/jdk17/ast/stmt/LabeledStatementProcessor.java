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
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.LoopLabelInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Generator for labeled statements.
 * <p>
 * Labeled statements allow break and continue to target specific loops.
 * <p>
 * Example:
 * <pre>
 * outer: for (let i = 0; i &lt; 10; i++) {
 *   for (let j = 0; j &lt; 10; j++) {
 *     if (i * j &gt; 50) break outer;
 *   }
 * }
 * </pre>
 */
public final class LabeledStatementProcessor extends BaseAstProcessor<Swc4jAstLabeledStmt> {
    /**
     * Instantiates a new Labeled statement processor.
     *
     * @param compiler the compiler
     */
    public LabeledStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static boolean consumesPendingLabels(ISwc4jAstStmt body) {
        return body instanceof Swc4jAstForStmt
                || body instanceof Swc4jAstForInStmt
                || body instanceof Swc4jAstForOfStmt
                || body instanceof Swc4jAstLabeledStmt
                || body instanceof Swc4jAstWhileStmt
                || body instanceof Swc4jAstDoWhileStmt
                || body instanceof Swc4jAstSwitchStmt;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstLabeledStmt labeledStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ISwc4jAstStmt body = labeledStmt.getBody();
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.pushPendingLabelName(labeledStmt.getLabel().getSym());
        if (consumesPendingLabels(body)) {
            // The loop, the switch or the inner labeled statement registers all labels
            compiler.getStatementProcessor().generate(code, classWriter, body, returnTypeInfo);
            return;
        }
        // The label of any other statement is only a target for a break with this name
        LoopLabelInfo breakLabel = new LoopLabelInfo(context.popPendingLabelNames());
        breakLabel.setNamedOnly(true);
        context.pushBreakLabel(breakLabel);
        try {
            compiler.getStatementProcessor().generate(code, classWriter, body, returnTypeInfo);
        } finally {
            context.popBreakLabel();
        }
        CodeGeneratorUtils.patchLabelPositions(code, breakLabel, code.getCurrentOffset());
    }
}
