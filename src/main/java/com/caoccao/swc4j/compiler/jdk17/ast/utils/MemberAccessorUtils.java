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
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generates the access to members that a closure cannot use itself.
 * <p>
 * A closure is a class of its own. It can use the private members of its outer class, because both are in the same
 * nest, but the JVM does not let it use the protected members that its outer class inherits from another package,
 * and it cannot call the methods of super. A static method in the outer class does this for the closure.
 */
public final class MemberAccessorUtils {
    private static final int ACC_PRIVATE_STATIC_SYNTHETIC = 0x100A;

    private MemberAccessorUtils() {
    }

    private static void generateAccessorCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String key,
            List<String> paramTypes,
            String returnType,
            AccessPart access) throws Swc4jByteCodeCompilerException {
        String outerClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        String descriptor = "(" + String.join("", paramTypes) + ")" + returnType;
        var accessorNames = compiler.getMemory().getMemberAccessorNames();
        String accessorKey = outerClass + " " + key;
        String name = accessorNames.get(accessorKey);
        if (name == null) {
            name = "access$" + accessorNames.size();
            accessorNames.put(accessorKey, name);
            ClassWriter outerClassWriter = compiler.getMemory().getClassWriters().get(outerClass);
            CodeBuilder accessorCode = new CodeBuilder();
            int slot = 0;
            for (String paramType : paramTypes) {
                CodeGeneratorUtils.loadParameter(accessorCode, slot, paramType);
                slot += CodeGeneratorUtils.getSlotSize(paramType);
            }
            access.generate(accessorCode, outerClassWriter);
            CodeGeneratorUtils.generateReturn(accessorCode,
                    compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(returnType));
            MethodGenerationUtils.addMethod(compiler, outerClassWriter, accessorCode,
                    ACC_PRIVATE_STATIC_SYNTHETIC, name, descriptor, ast, null);
        }
        code.invokestatic(classWriter.getConstantPool().addMethodRef(outerClass, name, descriptor));
    }

    /**
     * Read or write a field. The object and the new value are on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param field       the field
     * @param isWrite     true if the field gets a value
     * @throws Swc4jByteCodeCompilerException if the accessor cannot be generated
     */
    public static void generateFieldAccess(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            MemberResolver.ResolvedField field,
            boolean isWrite) throws Swc4jByteCodeCompilerException {
        FieldInfo fieldInfo = field.fieldInfo();
        if (!isAccessorNeeded(compiler, classWriter, fieldInfo.access(), field.owner())) {
            generateFieldInstruction(code, classWriter, field, isWrite);
            return;
        }
        List<String> paramTypes = new ArrayList<>();
        if (!fieldInfo.isStatic()) {
            paramTypes.add(getOuterType(compiler));
        }
        if (isWrite) {
            paramTypes.add(fieldInfo.descriptor());
        }
        generateAccessorCall(compiler, code, classWriter, ast,
                (isWrite ? "put " : "get ") + field.owner() + "." + fieldInfo.name(), paramTypes,
                isWrite ? ConstantJavaType.ABBR_VOID : fieldInfo.descriptor(),
                (accessorCode, outerClassWriter) ->
                        generateFieldInstruction(accessorCode, outerClassWriter, field, isWrite));
    }

    private static void generateFieldInstruction(
            CodeBuilder code, ClassWriter classWriter, MemberResolver.ResolvedField field, boolean isWrite) {
        int fieldRef = classWriter.getConstantPool().addFieldRef(
                field.owner(), field.fieldInfo().name(), field.fieldInfo().descriptor());
        if (field.fieldInfo().isStatic()) {
            if (isWrite) {
                code.putstatic(fieldRef);
            } else {
                code.getstatic(fieldRef);
            }
        } else if (isWrite) {
            code.putfield(fieldRef);
        } else {
            code.getfield(fieldRef);
        }
    }

    private static void generateMethodAccessorCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String kind,
            MemberResolver.ResolvedMethod method,
            AccessPart call) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        if (!methodInfo.isStatic()) {
            paramTypes.add(0, getOuterType(compiler));
        }
        generateAccessorCall(compiler, code, classWriter, ast,
                kind + method.owner() + "." + methodInfo.methodName() + methodInfo.descriptor(),
                paramTypes, methodInfo.returnType(), call);
    }

    /**
     * Call a protected method that the outer class of a closure inherits. The object and the arguments are on the
     * stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param method      the method
     * @throws Swc4jByteCodeCompilerException if the accessor cannot be generated
     */
    public static void generateProtectedCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            MemberResolver.ResolvedMethod method) throws Swc4jByteCodeCompilerException {
        generateMethodAccessorCall(compiler, code, classWriter, ast, "call ", method, (callCode, outerClassWriter) ->
                CallUtils.generateInvocation(compiler, callCode, outerClassWriter, ast, method));
    }

    /**
     * Call a method of the superclass, even if a closure is generated. The object and the arguments are on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param method      the method
     * @throws Swc4jByteCodeCompilerException if the accessor cannot be generated
     */
    public static void generateSuperCall(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            MemberResolver.ResolvedMethod method) throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo();
        AccessPart call = (callCode, callClassWriter) -> {
            var cp = callClassWriter.getConstantPool();
            int methodRef = method.isInterface()
                    ? cp.addInterfaceMethodRef(method.owner(), methodInfo.methodName(), methodInfo.descriptor())
                    : cp.addMethodRef(method.owner(), methodInfo.methodName(), methodInfo.descriptor());
            if (methodInfo.isStatic()) {
                callCode.invokestatic(methodRef);
            } else {
                callCode.invokespecial(methodRef);
            }
        };
        if (isOuterClass(compiler, classWriter)) {
            call.generate(code, classWriter);
        } else {
            generateMethodAccessorCall(compiler, code, classWriter, ast, "super ", method, call);
        }
    }

    private static String getOuterType(ByteCodeCompiler compiler) {
        return "L" + compiler.getMemory().getCompilationContext().getLexicalClassInternalName() + ";";
    }

    private static String getPackageName(String internalName) {
        return internalName.substring(0, Math.max(0, internalName.lastIndexOf('/')));
    }

    /**
     * Check if a closure needs the help of its outer class to use a member.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @param access      the access of the member
     * @param owner       the internal name of the class that declares the member
     * @return true for a protected member of another package in a closure
     */
    public static boolean isAccessorNeeded(
            ByteCodeCompiler compiler, ClassWriter classWriter, MemberAccess access, String owner) {
        return access == MemberAccess.PROTECTED && !isOuterClass(compiler, classWriter)
                && !getPackageName(owner).equals(getPackageName(
                compiler.getMemory().getCompilationContext().getLexicalClassInternalName()));
    }

    private static boolean isOuterClass(ByteCodeCompiler compiler, ClassWriter classWriter) {
        String outerClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        return outerClass == null || outerClass.equals(classWriter.getClassName());
    }

    @FunctionalInterface
    private interface AccessPart {
        void generate(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException;
    }
}
