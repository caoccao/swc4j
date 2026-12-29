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

import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LoopUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.VariableUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generator for for loops.
 * <p>
 * Bytecode pattern matching javac output:
 * <pre>
 *   [init code]            // Execute initialization
 *   TEST_LABEL:            // Loop entry point
 *   [load left operand]
 *   [load right operand]
 *   if_icmpge END_LABEL    // Direct comparison jump (for i &lt; 10: if i &gt;= 10, exit)
 *   [body statements]
 *   [update: iinc]         // Execute update
 *   goto TEST_LABEL        // Jump back to test (backward jump)
 *   END_LABEL:             // Break target
 * </pre>
 */
public final class ForStatementProcessor extends BaseAstProcessor<Swc4jAstForStmt> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ForStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForStmt forStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        List<String> labelNames = context.popPendingLabelNames();
        localVariableTable.enterScope();
        List<LocalVariable> sharedVariables = new ArrayList<>();
        if (forStmt.getInit().isPresent()) {
            if (forStmt.getInit().get() instanceof Swc4jAstVarDecl varDecl) {
                compiler.getStatementProcessor().generateEarlyDeclarations(code, classWriter, List.of(varDecl));
                compiler.getVarDeclProcessor().generate(code, classWriter, varDecl, null);
                if (varDecl.getKind() == Swc4jAstVarDeclKind.Let) {
                    PatternExtractionUtils.getDeclaredNames(varDecl).stream()
                            .map(bindingIdent -> localVariableTable.getVariable(bindingIdent.getId().getSym()))
                            .filter(LocalVariable::needsHolder).forEach(sharedVariables::add);
                }
            } else if (forStmt.getInit().get() instanceof ISwc4jAstExpr initExpr) {
                compiler.getExpressionProcessor().generateDiscarded(code, classWriter, initExpr);
            }
        }
        List<Integer> endBranches = new ArrayList<>();
        LoopUtils.generateLoop(
                compiler,
                code,
                classWriter,
                labelNames,
                forStmt.getBody(),
                forStmt.getTest().orElse(null),
                returnTypeInfo,
                () -> {
                    if (forStmt.getTest().isPresent()) {
                        endBranches.addAll(ConditionUtils.generateJump(
                                compiler, code, classWriter, forStmt.getTest().get(), false, true));
                    }
                },
                () -> {
                    // Each iteration has its own copy of a let variable that a function shares. A var has only one.
                    for (LocalVariable sharedVariable : sharedVariables) {
                        VariableUtils.loadVariable(compiler, code, classWriter, sharedVariable.name());
                        VariableUtils.storeInitialValue(code, classWriter, sharedVariable);
                    }
                    if (forStmt.getUpdate().isPresent()) {
                        compiler.getExpressionProcessor().generateDiscarded(
                                code, classWriter, forStmt.getUpdate().get());
                    }
                });
        CodeGeneratorUtils.patchBranches(code, endBranches);
        localVariableTable.exitScope();
    }
}
