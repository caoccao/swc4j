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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Reads and writes variables. A variable that is shared with a nested function lives in a holder, which
 * is an array with one element.
 */
public final class VariableUtils {
    private VariableUtils() {
    }

    /**
     * Reports an assignment to a variable that does not exist or that is a constant.
     *
     * @param compiler         the compiler
     * @param ast              the assignment target
     * @param name             the variable name
     * @param localVariable    the local variable or null
     * @param capturedVariable the captured variable or null
     * @throws Swc4jByteCodeCompilerException if the variable cannot be assigned
     */
    public static void checkAssignable(
            ByteCodeCompiler compiler,
            ISwc4jAst ast,
            String name,
            LocalVariable localVariable,
            CapturedVariable capturedVariable) throws Swc4jByteCodeCompilerException {
        String message = null;
        if (localVariable == null && capturedVariable == null) {
            message = "Undefined variable: " + name;
        } else if (localVariable != null ? !localVariable.mutable() : !capturedVariable.isMutable()) {
            message = "Cannot assign to '" + name + "' because it is not mutable";
        }
        if (message != null) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
        }
    }

    /**
     * Get the type that a type guard gives to a variable. A function that captures the variable keeps the type if the
     * variable never changes.
     *
     * @param compiler the compiler
     * @param name     the name of the variable
     * @return the type or null if there is no type guard
     */
    public static GenericTypeInfo.ElementType getNarrowedType(ByteCodeCompiler compiler, String name) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariable localVariable = context.getLocalVariableTable().getVariable(name);
        CapturedVariable capturedVariable = localVariable == null ? context.getCapturedVariable(name) : null;
        boolean isShared = localVariable != null ? localVariable.needsHolder()
                : capturedVariable == null || capturedVariable.isHolder();
        return isShared || context.getTypeNarrowing().isEmpty() ? null : context.getTypeNarrowing().getType(
                List.of(localVariable != null ? localVariable : capturedVariable));
    }

    /**
     * Load a captured variable in a lambda class. For a variable with a holder this is the holder.
     *
     * @param compiler         the compiler
     * @param code             the code builder
     * @param classWriter      the class writer
     * @param capturedVariable the captured variable
     */
    public static void loadCapturedField(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, CapturedVariable capturedVariable) {
        code.aload(0);
        if (capturedVariable.fieldName() == null) {
            return; // A recursive function is the value of its variable
        }
        code.getfield(classWriter.getConstantPool().addFieldRef(
                compiler.getMemory().getCompilationContext().getCurrentClassInternalName(),
                capturedVariable.fieldName(), capturedVariable.type()));
    }

    /**
     * Load a variable.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param name        the name of the variable
     * @return the type of the variable, or null if there is no variable with the name
     */
    public static String loadVariable(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, String name) {
        CapturedVariable capturedVariable = resolveCapture(compiler, code, classWriter, name);
        if (capturedVariable == null) {
            return null;
        }
        if (capturedVariable.isHolder()) {
            code.iconst(0);
            CodeGeneratorUtils.loadArrayElement(code, capturedVariable.originalType());
        }
        return capturedVariable.originalType();
    }

    /**
     * Load the holder of a variable, or the variable itself if it has none. This is what a nested function
     * captures.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param name        the name of the variable
     * @return the captured variable for the nested function, or null if there is no variable with the name
     */
    public static CapturedVariable resolveCapture(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, String name) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String fieldName = "captured$" + name;
        LocalVariable localVariable = context.getLocalVariableTable().getVariable(name);
        if (localVariable != null) {
            if (localVariable.needsHolder()) {
                if (code != null) {
                    code.aload(localVariable.holderIndex());
                }
                return new CapturedVariable(name, fieldName, localVariable.getHolderType(), true,
                        localVariable.type(), localVariable.mutable(), localVariable.details());
            }
            if (code != null) {
                CodeGeneratorUtils.loadParameter(code, localVariable.index(), localVariable.type());
            }
            return new CapturedVariable(name, fieldName, localVariable.type(), false,
                    localVariable.type(), false, localVariable.details());
        }
        CapturedVariable capturedVariable = context.getCapturedVariable(name);
        if (capturedVariable != null && code != null) {
            loadCapturedField(compiler, code, classWriter, capturedVariable);
        }
        return capturedVariable;
    }

    /**
     * Store the value of a declaration. The holder of a variable that exists before its declaration is kept, because
     * closures refer to it.
     *
     * @param compiler      the compiler
     * @param code          the code
     * @param classWriter   the class writer
     * @param declaration   the declaration
     * @param localVariable the variable
     * @throws Swc4jByteCodeCompilerException if the value cannot be stored
     */
    public static void storeDeclaredValue(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst declaration,
            LocalVariable localVariable) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        if (localVariable.needsHolder() && (context.isEarlyDeclaration(declaration)
                || context.getLocalVariableTable().isHoisted(localVariable))) {
            storeInHolder(compiler, code, classWriter, declaration, localVariable.name(), localVariable.type());
        } else {
            storeInitialValue(code, classWriter, localVariable);
        }
    }

    /**
     * Give a variable the default value of its type.
     *
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param localVariable the variable
     */
    public static void storeDefaultValue(CodeBuilder code, ClassWriter classWriter, LocalVariable localVariable) {
        CodeGeneratorUtils.loadDefaultValue(code, localVariable.type());
        storeInitialValue(code, classWriter, localVariable);
    }

    /**
     * Give the value on the stack to a variable that exists already, even if it is a constant.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param name        the name of the variable
     * @param valueType   the type of the value
     * @throws Swc4jByteCodeCompilerException if the variable has another type
     */
    public static void storeInHolder(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String name,
            String valueType) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariable localVariable = context.getLocalVariableTable().getVariable(name);
        CapturedVariable capturedVariable = localVariable == null ? context.getCapturedVariable(name) : null;
        String type = localVariable != null ? localVariable.type() : capturedVariable.originalType();
        ValueConversionUtils.convert(compiler, code, classWriter, ast, valueType, type);
        int slot = localVariable != null
                ? localVariable.index()
                : context.getLocalVariableTable().allocateTemporary(type);
        CodeGeneratorUtils.storeVariable(code, slot, type);
        if (localVariable == null || localVariable.needsHolder()) {
            resolveCapture(compiler, code, classWriter, name);
            code.iconst(0);
            CodeGeneratorUtils.loadParameter(code, slot, type);
            CodeGeneratorUtils.storeArrayElement(code, type);
        }
    }

    /**
     * Initialize a variable with the value on the stack. A variable with a holder gets a new holder.
     *
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param localVariable the variable
     */
    public static void storeInitialValue(CodeBuilder code, ClassWriter classWriter, LocalVariable localVariable) {
        CodeGeneratorUtils.storeVariable(code, localVariable.index(), localVariable.type());
        if (localVariable.needsHolder()) {
            wrapInHolder(code, classWriter, localVariable);
        }
    }

    /**
     * Assign the value on the stack to a variable.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param name        the name of the variable
     * @param valueType   the type of the value
     * @throws Swc4jByteCodeCompilerException if the variable is constant or has another type
     */
    public static void storeVariable(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String name,
            String valueType) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariable localVariable = context.getLocalVariableTable().getVariable(name);
        CapturedVariable capturedVariable = localVariable == null ? context.getCapturedVariable(name) : null;
        checkAssignable(compiler, ast, name, localVariable, capturedVariable);
        storeInHolder(compiler, code, classWriter, ast, name, valueType);
    }

    /**
     * Create a new holder with the value in the slot of a variable.
     *
     * @param code          the code builder
     * @param classWriter   the class writer
     * @param localVariable the variable
     */
    public static void wrapInHolder(CodeBuilder code, ClassWriter classWriter, LocalVariable localVariable) {
        code.iconst(1);
        CodeGeneratorUtils.newArray(code, classWriter, localVariable.type());
        code.dup();
        code.iconst(0);
        CodeGeneratorUtils.loadParameter(code, localVariable.index(), localVariable.type());
        CodeGeneratorUtils.storeArrayElement(code, localVariable.type());
        code.astore(localVariable.holderIndex());
    }
}
