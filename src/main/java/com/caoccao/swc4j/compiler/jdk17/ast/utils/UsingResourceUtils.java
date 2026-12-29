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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstUsingDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDeclarator;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.memory.CleanupScope;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Utility class for generating using-declaration resource cleanup bytecode.
 */
public final class UsingResourceUtils {
    private UsingResourceUtils() {
    }

    static void generateCloseWithSuppression(
            ByteCodeCompiler compiler,
            CodeBuilder code, ClassWriter classWriter, int resourceSlot, int primaryExcSlot) {
        var cp = classWriter.getConstantPool();

        // aload <resource>
        code.aload(resourceSlot);
        // ifnull skip
        int ifnullPos = code.getCurrentOffset();
        code.ifnull(0);
        int ifnullOffsetPos = code.getCurrentOffset() - 2;

        // try { resource.close() }
        int tryCloseStartPc = code.getCurrentOffset();
        code.aload(resourceSlot);
        int closeRef = cp.addInterfaceMethodRef(ConstantJavaType.JAVA_LANG_AUTOCLOSEABLE, "close", ConstantJavaDescriptor.__V);
        code.invokeinterface(closeRef, 1);
        int tryCloseEndPc = code.getCurrentOffset();

        // goto skip (close succeeded)
        int gotoOpcodePos = code.getCurrentOffset();
        code.gotoLabel(0);
        int gotoOffsetPos = code.getCurrentOffset() - 2;

        // catch (Throwable suppressed) { primaryExc.addSuppressed(suppressed) }
        int catchClosePc = code.getCurrentOffset();

        code.beginHandler(ConstantJavaType.LJAVA_LANG_THROWABLE);
        int suppressedSlot = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                .allocateTemporary(ConstantJavaType.LJAVA_LANG_THROWABLE);
        // astore <suppressed>
        code.astore(suppressedSlot);
        // aload <primaryExc>; aload <suppressed>; invokevirtual addSuppressed
        code.aload(primaryExcSlot);
        code.aload(suppressedSlot);
        int addSuppressedRef = cp.addMethodRef(
                ConstantJavaType.JAVA_LANG_THROWABLE, "addSuppressed", "(Ljava/lang/Throwable;)V");
        code.invokevirtual(addSuppressedRef);

        // skip: (reached by ifnull, goto after successful close, or fall-through after addSuppressed)
        int skipPc = code.getCurrentOffset();
        code.patchShort(ifnullOffsetPos, skipPc - ifnullPos);
        code.patchShort(gotoOffsetPos, skipPc - gotoOpcodePos);

        // Add inner exception table entry for try-close
        int throwableClassIndex = cp.addClass(ConstantJavaType.JAVA_LANG_THROWABLE);
        code.addExceptionHandler(tryCloseStartPc, tryCloseEndPc, catchClosePc, throwableClassIndex);
    }

    static void generateDeclaratorChain(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstVarDeclarator> decls,
            int idx,
            List<ISwc4jAstStmt> remainingStmts,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {

        String sourceCode = compiler.getMemory().getScopedSourceCode().getSourceCode();
        CompilationContext context = compiler.getMemory().getCompilationContext();

        Swc4jAstVarDeclarator declarator = decls.get(idx);
        ISwc4jAstPat name = declarator.getName();

        if (!(name instanceof Swc4jAstBindingIdent bindingIdent)) {
            throw new Swc4jByteCodeCompilerException(sourceCode, declarator,
                    "Unsupported using declaration pattern: " + name.getClass().getSimpleName());
        }

        String varName = bindingIdent.getId().getSym();
        String varType = compiler.getTypeResolver().extractType(bindingIdent, declarator.getInit());
        validateAutoCloseableType(compiler, varType, declarator);
        LocalVariable localVar = context.getLocalVariableTable().enterDeclaration(bindingIdent);
        if (localVar == null) {
            localVar = compiler.getVariableAnalyzer().declareVariable(bindingIdent, varType, false);
        }
        if (declarator.getInit().isPresent()) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, declarator.getInit().get(), varType);
            VariableUtils.storeInitialValue(code, classWriter, localVar);
        } else {
            VariableUtils.storeDefaultValue(code, classWriter, localVar);
        }

        // The rest of the block is protected
        CleanupScope cleanupScope = context.createCleanupScope(null, localVar.index());
        context.pushCleanupScope(cleanupScope);
        int tryStartPc = code.getCurrentOffset();
        if (idx + 1 < decls.size()) {
            generateDeclaratorChain(compiler, code, classWriter, decls, idx + 1, remainingStmts, returnTypeInfo);
        } else {
            compiler.getStatementProcessor().generate(code, classWriter, remainingStmts, returnTypeInfo);
        }
        int tryEndPc = code.getCurrentOffset();
        context.popCleanupScope();

        // Normal path: close the resource
        List<Integer> endBranches = List.of();
        if (code.isReachable()) {
            generateInlineClose(code, classWriter, localVar.index());
            endBranches = CodeGeneratorUtils.generateGoto(code);
        }
        if (!cleanupScope.getProtectedRanges(tryStartPc, tryEndPc).isEmpty()) {
            // Exception path: close the resource and continue with the exception
            int handlerPc = code.getCurrentOffset();
            code.beginHandler(ConstantJavaType.LJAVA_LANG_THROWABLE);
            int exceptionSlot = context.getLocalVariableTable().allocateTemporary(ConstantJavaType.LJAVA_LANG_THROWABLE);
            code.astore(exceptionSlot);
            // If close() throws, its exception is added to the primary one
            generateCloseWithSuppression(compiler, code, classWriter, localVar.index(), exceptionSlot);
            code.aload(exceptionSlot);
            code.athrow();
            CleanupUtils.addExceptionHandlers(code, cleanupScope, tryStartPc, tryEndPc, handlerPc, 0);
        }
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Generate inline close bytecode for return/break/continue handlers.
     * Called when a control flow transfer is encountered inside a using scope.
     * Generates null-safe AutoCloseable.close() call.
     *
     * @param code         the code builder
     * @param classWriter  the class writer
     * @param resourceSlot the local variable slot of the resource
     */
    public static void generateInlineClose(CodeBuilder code, ClassWriter classWriter, int resourceSlot) {
        var cp = classWriter.getConstantPool();
        // aload <resource>
        code.aload(resourceSlot);
        // ifnull skip (placeholder offset)
        int ifnullPos = code.getCurrentOffset();
        code.ifnull(0);
        int ifnullOffsetPos = code.getCurrentOffset() - 2;
        // aload <resource>
        code.aload(resourceSlot);
        // invokeinterface AutoCloseable.close:()V
        int closeRef = cp.addInterfaceMethodRef(ConstantJavaType.JAVA_LANG_AUTOCLOSEABLE, "close", ConstantJavaDescriptor.__V);
        code.invokeinterface(closeRef, 1);
        // skip:
        int skipPc = code.getCurrentOffset();
        // Patch ifnull offset
        code.patchShort(ifnullOffsetPos, skipPc - ifnullPos);
    }

    /**
     * Generate bytecode for a using declaration with remaining statements.
     * This is the main entry point for using declaration processing.
     *
     * @param compiler       the bytecode compiler
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param usingDecl      the using declaration
     * @param remainingStmts the remaining statements after the using declaration
     * @param returnTypeInfo return type information
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    public static void generateWithRemainingStatements(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstUsingDecl usingDecl,
            List<ISwc4jAstStmt> remainingStmts,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {

        String sourceCode = compiler.getMemory().getScopedSourceCode().getSourceCode();

        // Reject await using
        if (usingDecl.isAwait()) {
            throw new Swc4jByteCodeCompilerException(sourceCode, usingDecl,
                    "await using is not supported");
        }

        List<Swc4jAstVarDeclarator> decls = usingDecl.getDecls();
        if (decls.isEmpty()) {
            return;
        }

        // Start recursive chain from the first declarator
        generateDeclaratorChain(compiler, code, classWriter, decls, 0, remainingStmts, returnTypeInfo);
    }

    static void validateAutoCloseableType(
            ByteCodeCompiler compiler, String varType, Swc4jAstVarDeclarator declarator)
            throws Swc4jByteCodeCompilerException {
        String sourceCode = compiler.getMemory().getScopedSourceCode().getSourceCode();
        if (!TypeConversionUtils.isObjectDescriptor(varType)) {
            throw new Swc4jByteCodeCompilerException(sourceCode, declarator,
                    "Resource type in 'using' declaration must be an object type implementing AutoCloseable");
        }
        String internalName = TypeConversionUtils.descriptorToInternalName(varType);
        // AutoCloseable itself always passes
        if (ConstantJavaType.JAVA_LANG_AUTOCLOSEABLE.equals(internalName)) {
            return;
        }
        if (!ClassHierarchyUtils.isKnown(compiler, internalName)) {
            throw new Swc4jByteCodeCompilerException(sourceCode, declarator,
                    "Resource type '" + TypeConversionUtils.descriptorToQualifiedName(varType)
                            + "' could not be resolved. "
                            + "The 'using' declaration requires resources that implement AutoCloseable.");
        }
        if (!ClassHierarchyUtils.isAssignable(compiler, varType, ConstantJavaType.LJAVA_LANG_AUTOCLOSEABLE)) {
            throw new Swc4jByteCodeCompilerException(sourceCode, declarator,
                    "Resource type '" + TypeConversionUtils.descriptorToQualifiedName(varType)
                            + "' does not implement java.lang.AutoCloseable. "
                            + "The 'using' declaration requires resources that implement AutoCloseable.");
        }
    }
}
