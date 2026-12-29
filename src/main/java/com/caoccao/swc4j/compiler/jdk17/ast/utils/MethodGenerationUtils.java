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

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.swc4j.ast.clazz.Swc4jAstParam;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.asm.MethodCode;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Finishes the methods of every kind: methods, constructors, static initializers, synthesized overloads,
 * and the methods of lambda classes.
 */
public final class MethodGenerationUtils {
    public static final int ACC_ABSTRACT = 0x0400;
    public static final int ACC_PUBLIC = 0x0001;
    public static final int ACC_STATIC = 0x0008;
    public static final int ACC_VARARGS = 0x0080;

    private MethodGenerationUtils() {
    }

    private static void addAbstractMethod(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            int accessFlags,
            String name,
            String descriptor,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        try {
            classWriter.addMethod(accessFlags, name, descriptor, null, 0, 0);
        } catch (IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast, e.getMessage(), e);
        }
    }

    /**
     * Finish a method and add it to its class. The local variables come from the current compilation context.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @param code        the code
     * @param accessFlags the access flags
     * @param name        the method name
     * @param descriptor  the method descriptor
     * @param ast         the AST node to report an error at, or null
     * @throws Swc4jByteCodeCompilerException if a return is missing or the method is not a valid one
     */
    public static void addMethod(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            CodeBuilder code,
            int accessFlags,
            String name,
            String descriptor,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        addMethod(compiler, classWriter, code, accessFlags, name, descriptor, ast,
                compiler.getMemory().getCompilationContext().getLocalVariableTable());
    }

    /**
     * Finish a method and add it to its class.
     *
     * @param compiler           the compiler
     * @param classWriter        the class writer
     * @param code               the code
     * @param accessFlags        the access flags
     * @param name               the method name
     * @param descriptor         the method descriptor
     * @param ast                the AST node to report an error at, or null
     * @param localVariableTable the local variables for a debugger, or null
     * @throws Swc4jByteCodeCompilerException if a return is missing or the method is not a valid one
     */
    public static void addMethod(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            CodeBuilder code,
            int accessFlags,
            String name,
            String descriptor,
            ISwc4jAst ast,
            LocalVariableTable localVariableTable) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        if (code.isEndReachable(cp)) {
            if (!descriptor.endsWith(")" + ConstantJavaType.ABBR_VOID)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast,
                        "Function '" + name + "' has to return a value on every path, but its end can be reached");
            }
            code.returnVoid();
        }
        boolean hasLocalVariables = compiler.getOptions().debug() && localVariableTable != null;
        try {
            MethodCode methodCode = code.build(
                    (accessFlags & ACC_STATIC) != 0,
                    classWriter.getClassName(),
                    name,
                    descriptor,
                    hasLocalVariables ? localVariableTable.getMaxLocals() : 0,
                    cp,
                    (internalName1, internalName2) ->
                            ClassHierarchyUtils.getCommonSuperClass(compiler, internalName1, internalName2));
            List<ClassWriter.LocalVariableEntry> localVariableEntries = new ArrayList<>();
            if (hasLocalVariables) {
                for (LocalVariable localVariable : localVariableTable.getAllVariables()) {
                    // The scope of a variable is the whole method
                    localVariableEntries.add(new ClassWriter.LocalVariableEntry(
                            0, methodCode.code().length, localVariable.name(), localVariable.type(), localVariable.index()));
                }
            }
            classWriter.addMethod(accessFlags, name, descriptor, methodCode, localVariableEntries);
        } catch (IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast,
                    "Failed to generate method '" + name + "': " + e.getMessage(), e);
        }
    }

    /**
     * Create a builder for the code of a method in the current compilation context.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @return the code builder
     */
    public static CodeBuilder createCodeBuilder(ByteCodeCompiler compiler, ClassWriter classWriter) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        String thisDescriptor = "L" + classWriter.getClassName() + ";";
        return new CodeBuilder(classWriter.getConstantPool(), index -> {
            String descriptor = localVariableTable.getTypeByIndex(index);
            // Only the receiver has a slot without a variable
            return descriptor == null && index == 0 ? thisDescriptor : descriptor;
        });
    }

    /**
     * Generate the statements of a function.
     *
     * @param compiler       the compiler
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param functionBody   the body, whose variables are analyzed already
     * @param returnTypeInfo the return type of the function
     * @throws Swc4jByteCodeCompilerException if a statement cannot be generated
     */
    public static void generateBody(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstFunctionBody functionBody,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        for (LocalVariable localVariable : localVariableTable.getHoistedVariables()) {
            VariableUtils.storeDefaultValue(code, classWriter, localVariable);
        }
        compiler.getStatementProcessor().generate(code, classWriter, functionBody.getStmts(), returnTypeInfo);
    }

    /**
     * Generate a method of a class or a standalone function, and the overloads for its default arguments.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @param function    the function
     * @param accessFlags the access flags without the one for variable arguments
     * @param name        the method name
     * @param declaredFunctions the functions of all methods that have the name, including this one
     * @param ast         the AST node to report an error at
     * @throws Swc4jByteCodeCompilerException if the function cannot be generated
     */
    public static void generateFunction(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            Swc4jAstFunction function,
            int accessFlags,
            String name,
            List<Swc4jAstFunction> declaredFunctions,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        // Type parameters are erased
        TypeParameterScope typeParameterScope = function.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        context.pushTypeParameterScope(typeParameterScope);
        try {
            List<ISwc4jAstPat> pats = function.getParams().stream().map(Swc4jAstParam::getPat).toList();
            boolean isStatic = (accessFlags & ACC_STATIC) != 0;
            compiler.getMemory().resetCompilationContext(isStatic);
            compiler.getVariableAnalyzer().analyzeParameters(function);
            if (function.getBody().isEmpty()) {
                ReturnTypeInfo returnTypeInfo = compiler.getTypeResolver().analyzeReturnType(function, null);
                addAbstractMethod(compiler, classWriter, accessFlags, name, getDescriptor(compiler, pats, returnTypeInfo), ast);
                return;
            }
            Swc4jAstFunctionBody functionBody = function.getBody().get();
            compiler.getMemory().resetCompilationContext(isStatic);
            context.setSharedDeclarations(BindingAnalyzer.findSharedDeclarations(function.getParams(), functionBody));
            compiler.getVariableAnalyzer().analyzeParameters(function);
            compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody);
            ReturnTypeInfo returnTypeInfo = compiler.getTypeResolver().analyzeReturnType(function, functionBody);
            String descriptor = getDescriptor(compiler, pats, returnTypeInfo);
            CodeBuilder code = createCodeBuilder(compiler, classWriter);
            for (ISwc4jAstPat pat : pats) {
                wrapParameter(compiler, code, classWriter, pat);
            }
            generateBody(compiler, code, classWriter, functionBody, returnTypeInfo);
            addMethod(compiler, classWriter, code, getAccessFlags(accessFlags, pats), name, descriptor, ast);
            generateOverloads(compiler, classWriter, pats, returnTypeInfo, accessFlags, name,
                    getParameterDescriptors(compiler, declaredFunctions), ast);
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
    }

    /**
     * Generate the overloads of a method or a constructor for its default arguments. An overload evaluates the
     * missing arguments and calls the method with all of them. If the program declares a method with the
     * parameters of an overload, there is no overload, so the declared method is called.
     *
     * @param compiler       the compiler
     * @param classWriter    the class writer
     * @param pats           the patterns of the parameters
     * @param returnTypeInfo the return type
     * @param accessFlags    the access flags without the one for variable arguments
     * @param name           the method name
     * @param declaredDescriptors the parameter descriptors of all methods that have the name
     * @param ast            the AST node to report an error at
     * @throws Swc4jByteCodeCompilerException if a default argument cannot be generated
     */
    public static void generateOverloads(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            List<ISwc4jAstPat> pats,
            ReturnTypeInfo returnTypeInfo,
            int accessFlags,
            String name,
            Set<String> declaredDescriptors,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String fullDescriptor = getDescriptor(compiler, pats, returnTypeInfo);
        String className = classWriter.getClassName();
        boolean isStatic = (accessFlags & ACC_STATIC) != 0;
        boolean hasDefaultValue = false;
        for (int count = 0; count < pats.size(); count++) {
            ISwc4jAstPat firstOmittedPat = pats.get(count);
            if (!compiler.getTypeResolver().hasDefaultValue(firstOmittedPat)) {
                if (hasDefaultValue) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), firstOmittedPat,
                            "Default parameters must come after all required parameters");
                }
                continue;
            }
            hasDefaultValue = true;
            String descriptor = getDescriptor(compiler, pats.subList(0, count), returnTypeInfo);
            if (declaredDescriptors.contains(descriptor.substring(0, descriptor.indexOf(')') + 1))) {
                continue;
            }
            compiler.getMemory().resetCompilationContext(isStatic);
            context.setSharedDeclarations(BindingAnalyzer.findSharedDeclarations(pats, null));
            CodeBuilder code = createCodeBuilder(compiler, classWriter);
            int[] slots = new int[pats.size()];
            for (int i = 0; i < pats.size(); i++) {
                // A default argument can refer to the parameters before it
                ISwc4jAstPat pat = pats.get(i);
                String type = compiler.getTypeResolver().extractParameterType(pat);
                if (i >= count) {
                    ISwc4jAstExpr defaultExpr = compiler.getTypeResolver().extractDefaultValue(pat);
                    if (defaultExpr == null) {
                        throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), pat,
                                "Default parameters must come after all required parameters");
                    }
                    compiler.getExpressionProcessor().generateValue(code, classWriter, defaultExpr, type);
                }
                slots[i] = compiler.getVariableAnalyzer().analyzeParameter(pat, type);
                if (i >= count) {
                    CodeGeneratorUtils.storeVariable(code, slots[i], type);
                }
                wrapParameter(compiler, code, classWriter, pat);
            }
            if (!isStatic) {
                code.aload(0);
            }
            for (int i = 0; i < pats.size(); i++) {
                CodeGeneratorUtils.loadParameter(
                        code, slots[i], compiler.getTypeResolver().extractParameterType(pats.get(i)));
            }
            int methodRef = classWriter.getConstantPool().addMethodRef(className, name, fullDescriptor);
            if (isStatic) {
                code.invokestatic(methodRef);
            } else if (ConstantJavaMethod.METHOD_INIT.equals(name)) {
                code.invokespecial(methodRef);
            } else {
                code.invokevirtual(methodRef);
            }
            CodeGeneratorUtils.generateReturn(code, returnTypeInfo);
            addMethod(compiler, classWriter, code, accessFlags, name, descriptor, ast);
        }
    }

    /**
     * Add the access flag for variable arguments if the last parameter is a rest parameter.
     *
     * @param accessFlags the access flags
     * @param pats        the patterns of the parameters
     * @return the access flags
     */
    public static int getAccessFlags(int accessFlags, List<ISwc4jAstPat> pats) {
        boolean isVarArgs = !pats.isEmpty() && pats.get(pats.size() - 1) instanceof Swc4jAstRestPat;
        return isVarArgs ? accessFlags | ACC_VARARGS : accessFlags;
    }

    /**
     * Get the descriptor of a method.
     *
     * @param compiler       the compiler
     * @param pats           the patterns of the parameters
     * @param returnTypeInfo the return type
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public static String getDescriptor(ByteCodeCompiler compiler, List<ISwc4jAstPat> pats, ReturnTypeInfo returnTypeInfo)
            throws Swc4jByteCodeCompilerException {
        StringBuilder descriptor = new StringBuilder("(");
        for (ISwc4jAstPat pat : pats) {
            descriptor.append(compiler.getTypeResolver().extractParameterType(pat));
        }
        return descriptor.append(')').append(TypeConversionUtils.getReturnDescriptor(returnTypeInfo)).toString();
    }

    private static Set<String> getParameterDescriptors(ByteCodeCompiler compiler, List<Swc4jAstFunction> functions)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        Set<String> descriptors = new HashSet<>();
        for (Swc4jAstFunction function : functions) {
            TypeParameterScope typeParameterScope = function.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
            context.pushTypeParameterScope(typeParameterScope);
            try {
                String descriptor = getDescriptor(compiler,
                        function.getParams().stream().map(Swc4jAstParam::getPat).toList(),
                        ReturnTypeInfo.of(getSourceCode(compiler), function, ConstantJavaType.ABBR_VOID));
                descriptors.add(descriptor.substring(0, descriptor.indexOf(')') + 1));
            } finally {
                if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                    context.popTypeParameterScope();
                }
            }
        }
        return descriptors;
    }

    private static String getSourceCode(ByteCodeCompiler compiler) {
        return compiler.getMemory().getScopedSourceCode().getSourceCode();
    }

    /**
     * Create the holder of a parameter if a nested function shares it.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param pat         the pattern of the parameter
     */
    public static void wrapParameter(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAstPat pat) {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        BindingAnalyzer.forEachDeclaration(pat, bindingIdent -> {
            LocalVariable localVariable = localVariableTable.getVariable(bindingIdent.getId().getSym());
            if (localVariable != null && localVariable.needsHolder()) {
                VariableUtils.wrapInHolder(code, classWriter, localVariable);
            }
        });
    }
}
