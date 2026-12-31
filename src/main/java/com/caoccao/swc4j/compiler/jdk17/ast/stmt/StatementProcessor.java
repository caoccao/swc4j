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
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CleanupUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConstructorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.PatternExtractionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.UsingResourceUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.VariableUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Main dispatcher for statement code generation.
 * Delegates to specialized generators based on statement type.
 */
public final class StatementProcessor extends BaseAstProcessor<ISwc4jAstStmt> {
    /**
     * Instantiates a new Statement processor.
     *
     * @param compiler the compiler
     */
    public StatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Generate bytecode for a statement.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param stmt           the statement to generate code for
     * @param returnTypeInfo return type information for the enclosing method
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstStmt stmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        LineNumberUtils.setLineNumber(compiler, code, stmt);
        TypeGuardUtils.enterStatement(compiler, stmt);
        generateByType(code, classWriter, stmt, returnTypeInfo);
        TypeGuardUtils.exitStatement(compiler, stmt);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            List<ISwc4jAstStmt> stmts,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generateEarlyDeclarations(code, classWriter, stmts);
        generateStatements(code, classWriter, stmts, returnTypeInfo);
    }

    /**
     * Generate bytecode for a block statement.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param blockStmt      the block statement
     * @param returnTypeInfo return type information
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    private void generateBlockStmt(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBlockStmt blockStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.getLocalVariableTable().enterScope();
        try {
            // Delegate to generate(List) which handles using declarations
            generate(code, classWriter, blockStmt.getStmts(), returnTypeInfo);
        } finally {
            context.getLocalVariableTable().exitScope();
        }
    }

    private void generateByType(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstStmt stmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (stmt instanceof Swc4jAstVarDecl varDecl) {
            compiler.getVarDeclProcessor().generate(code, classWriter, varDecl, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstExprStmt exprStmt) {
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, exprStmt.getExpr());
        } else if (stmt instanceof Swc4jAstReturnStmt returnStmt) {
            generateReturnStmt(code, classWriter, returnStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstIfStmt ifStmt) {
            compiler.getIfStatementProcessor().generate(code, classWriter, ifStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstForStmt forStmt) {
            compiler.getForStatementProcessor().generate(code, classWriter, forStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstForInStmt forInStmt) {
            compiler.getForInStatementProcessor().generate(code, classWriter, forInStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstForOfStmt forOfStmt) {
            compiler.getForOfStatementProcessor().generate(code, classWriter, forOfStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstWhileStmt whileStmt) {
            compiler.getWhileStatementProcessor().generate(code, classWriter, whileStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstDoWhileStmt doWhileStmt) {
            compiler.getDoWhileStatementProcessor().generate(code, classWriter, doWhileStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstBreakStmt breakStmt) {
            compiler.getBreakStatementProcessor().generate(code, classWriter, breakStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstContinueStmt continueStmt) {
            compiler.getContinueStatementProcessor().generate(code, classWriter, continueStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstLabeledStmt labeledStmt) {
            compiler.getLabeledStatementProcessor().generate(code, classWriter, labeledStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstBlockStmt blockStmt) {
            generateBlockStmt(code, classWriter, blockStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstSwitchStmt switchStmt) {
            compiler.getSwitchStatementProcessor().generate(code, classWriter, switchStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstThrowStmt throwStmt) {
            compiler.getThrowStatementProcessor().generate(code, classWriter, throwStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstTryStmt tryStmt) {
            compiler.getTryStatementProcessor().generate(code, classWriter, tryStmt, returnTypeInfo);
        } else if (stmt instanceof Swc4jAstUsingDecl usingDecl) {
            // Using declarations should be handled via generate(List) which provides remaining-statements context.
            // If reached here directly, it means the using declaration is outside a proper block iteration.
            throw new Swc4jByteCodeCompilerException(getSourceCode(), usingDecl,
                    "Using declaration must be processed within a block statement context");
        } else if (stmt instanceof Swc4jAstDebuggerStmt || stmt instanceof Swc4jAstEmptyStmt) {
            // No-op: debugger and empty statements produce no bytecode
        } else {
            String kind = stmt instanceof Swc4jAstFnDecl ? "Functions" : stmt instanceof Swc4jAstClassDecl ? "Classes"
                    : stmt instanceof Swc4jAstTsInterfaceDecl ? "Interfaces"
                    : stmt instanceof Swc4jAstTsTypeAliasDecl ? "Type aliases"
                    : stmt instanceof Swc4jAstTsEnumDecl ? "Enums" : null;
            throw new Swc4jByteCodeCompilerException(getSourceCode(), stmt, kind == null
                    ? "The statement is not supported: " + AstUtils.getSourceText(compiler, stmt)
                    : kind + " inside of functions are not supported. " + (stmt instanceof Swc4jAstFnDecl
                    ? "Use an arrow function" : "Move the declaration out of the function"));
        }
    }

    /**
     * Declare the variables that a function refers to before their declarations. The function shares the holder, which
     * has the default value until the declaration is reached.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param stmts       the statements of the block
     */
    public void generateEarlyDeclarations(
            CodeBuilder code, ClassWriter classWriter, List<? extends ISwc4jAstStmt> stmts) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        for (ISwc4jAstStmt stmt : stmts) {
            for (Swc4jAstBindingIdent bindingIdent : PatternExtractionUtils.getDeclaredNames(stmt)) {
                LocalVariable localVariable = context.isEarlyDeclaration(bindingIdent)
                        ? localVariableTable.enterDeclaration(bindingIdent) : null;
                // The holder of a var is created at the start of the function
                if (localVariable != null && !localVariableTable.isHoisted(localVariable)) {
                    VariableUtils.storeDefaultValue(code, classWriter, localVariable);
                }
            }
        }
    }

    /**
     * Generate a statement that has a scope of its own even if it is no block, such as the body of a loop.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param stmt           the statement
     * @param returnTypeInfo the return type of the function
     * @throws Swc4jByteCodeCompilerException if the statement cannot be generated
     */
    public void generateInScope(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstStmt stmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        localVariableTable.enterScope();
        try {
            generate(code, classWriter, stmt, returnTypeInfo);
        } finally {
            localVariableTable.exitScope();
        }
    }

    private void generateReturnStmt(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstReturnStmt returnStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String returnType = returnTypeInfo == null
                ? ConstantJavaType.ABBR_VOID : TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        boolean isVoid = ConstantJavaType.ABBR_VOID.equals(returnType);
        ConstructorUtils.checkInitialized(compiler, code, returnStmt);
        if (returnStmt.getArg().isEmpty()) {
            if (context.isReturningUndefined()) {
                code.aconst_null();
            } else if (!isVoid) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), returnStmt,
                        "The function has to return a value of type " + TypeConversionUtils.descriptorToTypeName(returnType));
            }
        } else if (isVoid) {
            // The value of a void function is evaluated for its side effects
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, returnStmt.getArg().get());
        } else if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(returnType)
                && ConstantJavaType.ABBR_VOID.equals(compiler.getTypeResolver().inferTypeFromExpr(returnStmt.getArg().get()))) {
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, returnStmt.getArg().get());
            code.aconst_null();
        } else {
            compiler.getExpressionProcessor().generate(code, classWriter, returnStmt.getArg().get(), returnTypeInfo);
        }
        if (isVoid) {
            CleanupUtils.generateExit(compiler, code, classWriter, 0, returnTypeInfo, code::returnVoid);
        } else if (context.getCleanupDepth() == 0) {
            CodeGeneratorUtils.generateReturn(code, returnTypeInfo);
        } else {
            // The value is ready before the finally blocks run
            int returnSlot = context.getLocalVariableTable().allocateTemporary(returnType);
            CodeGeneratorUtils.storeVariable(code, returnSlot, returnType);
            CleanupUtils.generateExit(compiler, code, classWriter, 0, returnTypeInfo, () -> {
                CodeGeneratorUtils.loadParameter(code, returnSlot, returnType);
                CodeGeneratorUtils.generateReturn(code, returnTypeInfo);
            });
        }
    }

    /**
     * Generate the statements of a block or of a clause of a switch statement, whose variables are declared already.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param stmts          the statements
     * @param returnTypeInfo return type information for the enclosing method
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    public void generateStatements(
            CodeBuilder code,
            ClassWriter classWriter,
            List<ISwc4jAstStmt> stmts,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        int guardCount = 1;
        TypeGuardUtils.enterBlock(compiler);
        try {
            for (int i = 0; i < stmts.size(); i++) {
                ISwc4jAstStmt stmt = stmts.get(i);
                if (stmt instanceof Swc4jAstUsingDecl usingDecl) {
                    // The rest of the block runs while the resource is open
                    List<ISwc4jAstStmt> remaining = stmts.subList(i + 1, stmts.size());
                    UsingResourceUtils.generateWithRemainingStatements(
                            compiler, code, classWriter, usingDecl, remaining, returnTypeInfo);
                    return;
                }
                generate(code, classWriter, stmt, returnTypeInfo);
                if (!code.isReachable()) {
                    // Nothing after this statement can run
                    break;
                }
                if (TypeGuardUtils.enterAfter(compiler, stmt)) {
                    guardCount++;
                }
            }
        } finally {
            for (; guardCount > 0; guardCount--) {
                TypeGuardUtils.exit(compiler);
            }
        }
    }
}
