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

import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstForHead;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.pat.Swc4jAstArrayPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstObjectPat;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.LoopLabelInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Generates the parts that loops have in common.
 */
public final class LoopUtils {
    private LoopUtils() {
    }

    /**
     * Generate a loop that tests its condition before the body.
     *
     * @param compiler       the compiler
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param labelName      the label of the loop, or null
     * @param body           the body
     * @param returnTypeInfo the return type of the function
     * @param test           emits the test, which jumps to the end of the loop, and the start of the iteration
     * @param update         emits the end of the iteration, or null
     * @throws Swc4jByteCodeCompilerException if the loop cannot be generated
     */
    public static void generateLoop(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            String labelName,
            ISwc4jAstStmt body,
            ReturnTypeInfo returnTypeInfo,
            Part test,
            Part update) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        int testPc = code.getCurrentOffset();
        test.generate();
        LoopLabelInfo breakLabel = new LoopLabelInfo(labelName);
        LoopLabelInfo continueLabel = new LoopLabelInfo(labelName);
        context.pushBreakLabel(breakLabel);
        context.pushContinueLabel(continueLabel);
        compiler.getStatementProcessor().generateInScope(code, classWriter, body, returnTypeInfo);
        context.popBreakLabel();
        context.popContinueLabel();
        CodeGeneratorUtils.patchLabelPositions(code, continueLabel, code.getCurrentOffset());
        if (code.isReachable()) {
            // The next iteration is not reached if the body always leaves the loop
            if (update != null) {
                update.generate();
            }
            CodeGeneratorUtils.emitBackwardGoto(code, testPc);
        }
        CodeGeneratorUtils.patchLabelPositions(code, breakLabel, code.getCurrentOffset());
    }

    /**
     * Store the value on the stack in the variable of a for-in or for-of loop. A declared variable is a new
     * one for each iteration.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param forHead     the head of the loop
     * @param type        the type of the value
     * @throws Swc4jByteCodeCompilerException if the head is not supported
     */
    public static void storeIterationValue(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstForHead forHead,
            String type) throws Swc4jByteCodeCompilerException {
        Swc4jAstVarDeclKind kind = null;
        Object target = forHead;
        if (forHead instanceof Swc4jAstVarDecl varDecl && !varDecl.getDecls().isEmpty()) {
            kind = varDecl.getKind();
            target = varDecl.getDecls().get(0).getName();
        }
        if (target instanceof Swc4jAstArrayPat || target instanceof Swc4jAstObjectPat) {
            PatternExtractionUtils.generateExtraction(compiler, code, classWriter, (ISwc4jAstPat) target, kind);
        } else if (target instanceof Swc4jAstBindingIdent bindingIdent) {
            if (kind == null) {
                VariableUtils.storeVariable(
                        compiler, code, classWriter, bindingIdent, bindingIdent.getId().getSym(), type);
            } else {
                LocalVariable localVariable = compiler.getVariableAnalyzer().declareVariable(
                        bindingIdent, type, kind != Swc4jAstVarDeclKind.Const);
                VariableUtils.storeInitialValue(code, classWriter, localVariable);
            }
        } else {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), forHead,
                    "Unsupported loop variable: " + target.getClass().getSimpleName());
        }
    }

    /**
     * A part of the code of a loop.
     */
    @FunctionalInterface
    public interface Part {
        /**
         * Generate the part.
         *
         * @throws Swc4jByteCodeCompilerException if it cannot be generated
         */
        void generate() throws Swc4jByteCodeCompilerException;
    }
}
