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
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.miscs.Swc4jAstCatchClause;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTryStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CleanupUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.compiler.memory.CleanupScope;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

/**
 * Generator for try-catch-finally statements.
 * <p>
 * Supports three forms:
 * <ul>
 *   <li>try-catch: {@code try { } catch (e) { }}</li>
 *   <li>try-finally: {@code try { } finally { }}</li>
 *   <li>try-catch-finally: {@code try { } catch (e) { } finally { }}</li>
 * </ul>
 * <p>
 * Bytecode patterns follow JVM exception handling:
 * <ul>
 *   <li>Try-catch uses exception table entries to direct control to catch handlers</li>
 *   <li>Finally blocks are duplicated in bytecode for each exit path</li>
 *   <li>Stack map frames are generated at catch handler entry points</li>
 * </ul>
 */
public final class TryStatementProcessor extends BaseAstProcessor<Swc4jAstTryStmt> {
    /**
     * Instantiates a new Try statement processor.
     *
     * @param compiler the compiler
     */
    public TryStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Generate bytecode for a try statement.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param tryStmt        the try statement AST node
     * @param returnTypeInfo return type information for the enclosing method
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstTryStmt tryStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        Optional<Swc4jAstCatchClause> catchClause = tryStmt.getHandler();
        Optional<Swc4jAstBlockStmt> finallyBlock = tryStmt.getFinalizer();
        if (catchClause.isEmpty() && finallyBlock.isEmpty()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), tryStmt,
                    "Try statement must have at least a catch or finally block");
        }
        CompilationContext context = compiler.getMemory().getCompilationContext();
        CleanupScope finallyScope = finallyBlock.map(block -> context.createCleanupScope(block, null)).orElse(null);
        // An exit from the try block must not be protected by the catch clause while it runs the outer cleanup
        CleanupScope catchScope = catchClause.map(clause -> context.createCleanupScope(null, null)).orElse(null);
        int tryStartPc = code.getCurrentOffset();
        if (finallyScope != null) {
            context.pushCleanupScope(finallyScope);
        }
        if (catchScope != null) {
            context.pushCleanupScope(catchScope);
        }
        compiler.getStatementProcessor().generate(code, classWriter, tryStmt.getBlock(), returnTypeInfo);
        // The other clauses run after some of the assignments
        TypeGuardUtils.exitStatement(compiler, tryStmt.getBlock());
        int tryEndPc = code.getCurrentOffset();
        if (catchScope != null) {
            context.popCleanupScope();
        }
        if (finallyScope != null) {
            context.popCleanupScope();
        }
        List<Integer> endBranches = new ArrayList<>();
        generateNormalExit(code, classWriter, finallyBlock, returnTypeInfo, endBranches);
        int catchStartPc = code.getCurrentOffset();
        int catchEndPc = catchStartPc;
        // Without a protected instruction there is no exception to handle
        if (catchScope != null && !catchScope.getProtectedRanges(tryStartPc, tryEndPc).isEmpty()) {
            if (finallyScope != null) {
                context.pushCleanupScope(finallyScope);
            }
            String catchType = generateCatchClause(code, classWriter, catchClause.get(), returnTypeInfo);
            if (finallyScope != null) {
                context.popCleanupScope();
            }
            catchEndPc = code.getCurrentOffset();
            CleanupUtils.addExceptionHandlers(code, catchScope, tryStartPc, tryEndPc, catchStartPc,
                    classWriter.getConstantPool().addClass(TypeConversionUtils.descriptorToInternalName(catchType)));
            generateNormalExit(code, classWriter, finallyBlock, returnTypeInfo, endBranches);
        }
        if (finallyScope != null && !(finallyScope.getProtectedRanges(tryStartPc, tryEndPc).isEmpty()
                && finallyScope.getProtectedRanges(catchStartPc, catchEndPc).isEmpty())) {
            // An exception from the try block or from the catch clause runs the finally block and continues
            int handlerPc = code.getCurrentOffset();
            code.beginHandler(ConstantJavaType.LJAVA_LANG_THROWABLE);
            int exceptionSlot = context.getLocalVariableTable().allocateTemporary(ConstantJavaType.LJAVA_LANG_THROWABLE);
            code.astore(exceptionSlot);
            CleanupUtils.generateFinallyBlock(compiler, code, classWriter, finallyBlock.get(), returnTypeInfo);
            if (code.isReachable()) {
                code.aload(exceptionSlot);
                code.athrow();
            }
            CleanupUtils.addExceptionHandlers(code, finallyScope, tryStartPc, tryEndPc, handlerPc, 0);
            CleanupUtils.addExceptionHandlers(code, finallyScope, catchStartPc, catchEndPc, handlerPc, 0);
        }
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Generate the catch clause.
     *
     * @return the type of the handler
     */
    private String generateCatchClause(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCatchClause catchClause,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        ISwc4jAstPat param = catchClause.getParam().orElse(null);
        String catchType = ConstantJavaType.LJAVA_LANG_THROWABLE;
        if (param != null) {
            catchType = compiler.getVariableAnalyzer().getCatchType(param);
            if (!ClassHierarchyUtils.isAssignable(compiler, catchType, ConstantJavaType.LJAVA_LANG_THROWABLE)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), param,
                        "The type of a catch clause must be a Throwable, but got: "
                                + TypeConversionUtils.descriptorToTypeName(catchType));
            }
        }
        localVariableTable.enterScope();
        code.beginHandler(catchType);
        if (param == null) {
            code.pop();
        } else {
            PatternExtractionUtils.generateExtraction(compiler, code, classWriter, param,
                    new GenericTypeInfo.ElementType(catchType, null), Swc4jAstVarDeclKind.Let);
        }
        compiler.getStatementProcessor().generate(code, classWriter, catchClause.getBody(), returnTypeInfo);
        TypeGuardUtils.exitStatement(compiler, catchClause.getBody());
        localVariableTable.exitScope();
        return catchType;
    }

    /**
     * Run the finally block after a block that ends normally and leave the statement.
     */
    private void generateNormalExit(
            CodeBuilder code,
            ClassWriter classWriter,
            Optional<Swc4jAstBlockStmt> finallyBlock,
            ReturnTypeInfo returnTypeInfo,
            List<Integer> endBranches) throws Swc4jByteCodeCompilerException {
        if (code.isReachable()) {
            if (finallyBlock.isPresent()) {
                CleanupUtils.generateFinallyBlock(compiler, code, classWriter, finallyBlock.get(), returnTypeInfo);
            }
            endBranches.addAll(CodeGeneratorUtils.generateGoto(code));
        }
    }

}
