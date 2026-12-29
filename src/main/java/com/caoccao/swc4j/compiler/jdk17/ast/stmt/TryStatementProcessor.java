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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstObjectPatProp;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.miscs.Swc4jAstCatchClause;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPatProp;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstKeyValuePatProp;
import com.caoccao.swc4j.ast.pat.Swc4jAstObjectPat;
import com.caoccao.swc4j.ast.stmt.Swc4jAstBlockStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTryStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaField;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CleanupUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.VariableUtils;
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
            compiler.getStatementProcessor().generate(code, classWriter, finallyBlock.get(), returnTypeInfo);
            if (code.isReachable()) {
                code.aload(exceptionSlot);
                code.athrow();
            }
            CleanupUtils.addExceptionHandlers(code, finallyScope, tryStartPc, tryEndPc, handlerPc, 0);
            CleanupUtils.addExceptionHandlers(code, finallyScope, catchStartPc, catchEndPc, handlerPc, 0);
        }
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private String generateCatchClause(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCatchClause catchClause,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        String catchType = ConstantJavaType.LJAVA_LANG_THROWABLE;
        ISwc4jAstPat param = catchClause.getParam().orElse(null);
        localVariableTable.enterScope();
        if (param instanceof Swc4jAstBindingIdent bindingIdent) {
            if (bindingIdent.getTypeAnn().isPresent()) {
                catchType = compiler.getTypeResolver().mapTsTypeToDescriptor(bindingIdent.getTypeAnn().get().getTypeAnn());
            }
            code.beginHandler(catchType);
            LocalVariable localVariable = localVariableTable.enterDeclaration(bindingIdent);
            if (localVariable == null) {
                localVariable = compiler.getVariableAnalyzer().declareVariable(bindingIdent, catchType, true);
            }
            VariableUtils.storeInitialValue(code, classWriter, localVariable);
        } else if (param instanceof Swc4jAstObjectPat objectPat) {
            // Object destructuring: catch ({message, stack})
            if (objectPat.getTypeAnn().isPresent()) {
                catchType = compiler.getTypeResolver().mapTsTypeToDescriptor(objectPat.getTypeAnn().get().getTypeAnn());
            }
            code.beginHandler(catchType);
            int exceptionSlot = localVariableTable.allocateTemporary(catchType);
            code.astore(exceptionSlot);
            generateCatchDestructuring(code, classWriter, objectPat, exceptionSlot);
        } else {
            code.beginHandler(catchType);
            code.pop();
        }
        compiler.getStatementProcessor().generate(code, classWriter, catchClause.getBody(), returnTypeInfo);
        localVariableTable.exitScope();
        return catchType;
    }

    private void generateCatchDestructuring(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstObjectPat objectPat,
            int exceptionSlot) throws Swc4jByteCodeCompilerException {
        for (ISwc4jAstObjectPatProp prop : objectPat.getProps()) {
            String propertyName;
            ISwc4jAstPat pat;
            Optional<ISwc4jAstExpr> defaultExpr = Optional.empty();
            if (prop instanceof Swc4jAstAssignPatProp assignPatProp) {
                // Shorthand property: { message } or { message = "default" }
                pat = assignPatProp.getKey();
                propertyName = assignPatProp.getKey().getId().getSym();
                defaultExpr = assignPatProp.getValue();
            } else if (prop instanceof Swc4jAstKeyValuePatProp keyValuePatProp) {
                // Renamed property: { message: msg }
                pat = keyValuePatProp.getValue();
                propertyName = AstUtils.extractPropertyName(keyValuePatProp.getKey());
            } else {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), prop,
                        "Unsupported property type in catch destructuring: " + prop.getClass().getName());
            }
            if (!(pat instanceof Swc4jAstBindingIdent bindingIdent)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), prop,
                        "Unsupported value pattern type in catch destructuring: " + pat.getClass().getName());
            }
            String type = getPropertyType(propertyName);
            generatePropertyExtraction(code, classWriter, prop, exceptionSlot, propertyName);
            if (defaultExpr.isPresent()) {
                code.dup();
                List<Integer> presentBranches = List.of(code.getCurrentOffset());
                code.ifnonnull(0);
                code.pop();
                compiler.getExpressionProcessor().generateValue(code, classWriter, defaultExpr.get(), type);
                CodeGeneratorUtils.patchBranches(code, presentBranches);
            }
            VariableUtils.storeInitialValue(code, classWriter,
                    compiler.getVariableAnalyzer().declareVariable(bindingIdent, type, true));
        }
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
                compiler.getStatementProcessor().generate(code, classWriter, finallyBlock.get(), returnTypeInfo);
            }
            endBranches.addAll(CodeGeneratorUtils.generateGoto(code));
        }
    }

    private void generatePropertyExtraction(
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstObjectPatProp prop,
            int exceptionSlot,
            String propertyName) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        switch (propertyName) {
            case ConstantJavaField.PROPERTY_MESSAGE -> {
                // exception.getMessage() -> String
                code.aload(exceptionSlot);
                int getMessageRef = cp.addMethodRef(ConstantJavaType.JAVA_LANG_THROWABLE, ConstantJavaMethod.METHOD_GET_MESSAGE, ConstantJavaDescriptor.__LJAVA_LANG_STRING);
                code.invokevirtual(getMessageRef);
            }
            case ConstantJavaField.PROPERTY_STACK -> {
                // Arrays.toString(exception.getStackTrace()) -> String
                code.aload(exceptionSlot);
                int getStackTraceRef = cp.addMethodRef(ConstantJavaType.JAVA_LANG_THROWABLE, ConstantJavaMethod.METHOD_GET_STACK_TRACE,
                        ConstantJavaDescriptor.__ARRAY_LJAVA_LANG_STACKTRACEELEMENT);
                code.invokevirtual(getStackTraceRef);
                int arraysToStringRef = cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYS, ConstantJavaMethod.METHOD_TO_STRING,
                        ConstantJavaDescriptor.ARRAY_LJAVA_LANG_OBJECT__LJAVA_LANG_STRING);
                code.invokestatic(arraysToStringRef);
            }
            case ConstantJavaField.PROPERTY_CAUSE -> {
                // exception.getCause() -> Throwable
                code.aload(exceptionSlot);
                int getCauseRef = cp.addMethodRef(ConstantJavaType.JAVA_LANG_THROWABLE, ConstantJavaMethod.METHOD_GET_CAUSE, ConstantJavaDescriptor.__LJAVA_LANG_THROWABLE);
                code.invokevirtual(getCauseRef);
            }
            case ConstantJavaField.PROPERTY_NAME -> {
                // For JsError types, use getName(); for others, use class simple name
                // Use runtime instanceof check since catch type may be Throwable
                int jsErrorClass = cp.addClass(ConstantJavaType.COM_CAOCCAO_SWC4J_EXCEPTIONS_JS_ERROR);

                // Check if exception instanceof JsError
                code.aload(exceptionSlot);
                code.instanceof_(jsErrorClass);
                List<Integer> otherBranches = List.of(code.getCurrentOffset());
                code.ifeq(0);
                code.aload(exceptionSlot);
                code.checkcast(jsErrorClass);
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.COM_CAOCCAO_SWC4J_EXCEPTIONS_JS_ERROR, ConstantJavaMethod.METHOD_GET_NAME,
                        ConstantJavaDescriptor.__LJAVA_LANG_STRING));
                List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
                CodeGeneratorUtils.patchBranches(code, otherBranches);
                code.aload(exceptionSlot);
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_GET_CLASS, ConstantJavaDescriptor.__LJAVA_LANG_CLASS));
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_CLASS, ConstantJavaMethod.METHOD_GET_SIMPLE_NAME, ConstantJavaDescriptor.__LJAVA_LANG_STRING));
                CodeGeneratorUtils.patchBranches(code, endBranches);
            }
            default -> throw new Swc4jByteCodeCompilerException(getSourceCode(), prop,
                    "Unsupported property in catch destructuring: " + propertyName +
                            ". Supported properties: message, stack, cause, name");
        }
    }

    private String getPropertyType(String propertyName) {
        return switch (propertyName) {
            case ConstantJavaField.PROPERTY_MESSAGE, ConstantJavaField.PROPERTY_STACK,
                 ConstantJavaField.PROPERTY_NAME -> ConstantJavaType.LJAVA_LANG_STRING;
            case ConstantJavaField.PROPERTY_CAUSE -> ConstantJavaType.LJAVA_LANG_THROWABLE;
            default -> ConstantJavaType.LJAVA_LANG_OBJECT;
        };
    }
}
