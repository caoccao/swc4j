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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstForHead;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstUsingDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.LoopLabelInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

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
     * @param labelNames     the labels of the loop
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
            List<String> labelNames,
            ISwc4jAstStmt body,
            ISwc4jAstExpr testExpr,
            ReturnTypeInfo returnTypeInfo,
            Part test,
            Part update) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        int testPc = code.getCurrentOffset();
        test.generate();
        LoopLabelInfo breakLabel = new LoopLabelInfo(labelNames);
        LoopLabelInfo continueLabel = new LoopLabelInfo(labelNames);
        context.pushBreakLabel(breakLabel);
        context.pushContinueLabel(continueLabel);
        if (testExpr != null) {
            TypeGuardUtils.enter(compiler, testExpr, true);
        }
        try {
            compiler.getStatementProcessor().generateInScope(code, classWriter, body, returnTypeInfo);
        } finally {
            if (testExpr != null) {
                TypeGuardUtils.exit(compiler);
            }
        }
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
     * Stores the value on the stack in the variable, the pattern or the member of a loop head.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param forHead     the loop head
     * @param elementType the type of the value
     * @throws Swc4jByteCodeCompilerException if the loop head is not supported
     */
    public static void storeIterationValue(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstForHead forHead,
            GenericTypeInfo.ElementType elementType) throws Swc4jByteCodeCompilerException {
        if (forHead instanceof Swc4jAstVarDecl varDecl && !varDecl.getDecls().isEmpty()) {
            PatternExtractionUtils.generateExtraction(compiler, code, classWriter,
                    varDecl.getDecls().get(0).getName(), elementType, varDecl.getKind());
        } else if (forHead instanceof ISwc4jAstPat pat) {
            PatternExtractionUtils.generateExtraction(compiler, code, classWriter, pat, elementType, null);
        } else {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), forHead,
                    forHead instanceof Swc4jAstUsingDecl
                            ? "A using declaration is not supported as a loop variable. Declare the resource in the body"
                            : "The loop variable is not supported: " + AstUtils.getSourceText(compiler, forHead));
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
