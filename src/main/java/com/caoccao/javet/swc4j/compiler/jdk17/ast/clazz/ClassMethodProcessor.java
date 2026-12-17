/*
 * Copyright (c) 2026. caoccao.com Sam Cao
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


package com.caoccao.javet.swc4j.compiler.jdk17.ast.clazz;

import com.caoccao.javet.swc4j.ast.clazz.Swc4jAstClassMethod;
import com.caoccao.javet.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.javet.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.javet.swc4j.ast.clazz.Swc4jAstParam;
import com.caoccao.javet.swc4j.ast.enums.Swc4jAstAccessibility;
import com.caoccao.javet.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.javet.swc4j.ast.interfaces.ISwc4jAstPropName;
import com.caoccao.javet.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.javet.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.javet.swc4j.compiler.asm.ClassWriter;
import com.caoccao.javet.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.javet.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.javet.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.javet.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.javet.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.javet.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.javet.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.javet.swc4j.compiler.memory.CompilationContext;
import com.caoccao.javet.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.javet.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;
import java.util.Optional;

/**
 * Processes class method declarations.
 */
public final class ClassMethodProcessor extends BaseAstProcessor<Swc4jAstClassMethod> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ClassMethodProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(CodeBuilder code, ClassWriter classWriter, Swc4jAstClassMethod classMethod, ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ISwc4jAstPropName key = classMethod.getKey();
        String methodName = CodeGeneratorUtils.getMethodName(key);
        Swc4jAstFunction function = classMethod.getFunction();

        // Handle abstract methods (no body)
        if (classMethod.isAbstract()) {
            generateAbstractMethod(classWriter, classMethod, methodName, function);
            return;
        }

        // Handle methods with bodies
        var bodyOpt = function.getBody();
        if (bodyOpt.isPresent()) {
            // Push type parameters scope for generic methods (type erasure)
            TypeParameterScope methodTypeParamScope = function.getTypeParams()
                    .map(TypeParameterScope::fromDecl)
                    .orElse(null);
            if (methodTypeParamScope != null) {
                compiler.getMemory().getCompilationContext().pushTypeParameterScope(methodTypeParamScope);
            }

            try {
                Swc4jAstFunctionBody functionBody = bodyOpt.get();

                // Reset compilation context for this method
                // Pass isStatic so that static methods use slot 0 for first parameter (no 'this')
                compiler.getMemory().resetCompilationContext(classMethod.isStatic());
                CompilationContext context = compiler.getMemory().getCompilationContext();

                // Analyze function parameters and allocate local variable slots
                compiler.getVariableAnalyzer().analyzeParameters(function);

                // Analyze variable declarations and infer types
                compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody);

                // Analyze mutable captures to determine which variables need holder objects
                compiler.getMutableCaptureAnalyzer().analyze(functionBody);

                // Determine return type from method body or explicit annotation
                returnTypeInfo = compiler.getTypeResolver().analyzeReturnType(function, functionBody);
                String descriptor = generateDescriptor(function, returnTypeInfo);
                code = generateCode(classWriter, functionBody, returnTypeInfo);

                int accessFlags = getAccessFlags(classMethod.getAccessibility());
                if (classMethod.isStatic()) {
                    accessFlags |= 0x0008; // ACC_STATIC
                }
                // Check if method has varargs (RestPat in last parameter)
                if (!function.getParams().isEmpty()) {
                    Swc4jAstParam lastParam = function.getParams().get(function.getParams().size() - 1);
                    if (lastParam.getPat() instanceof Swc4jAstRestPat) {
                        accessFlags |= 0x0080; // ACC_VARARGS
                    }
                }

                int maxLocals = context.getLocalVariableTable().getMaxLocals();
                boolean isStatic = (accessFlags & 0x0008) != 0;
                // Derive the operand stack depth from the emitted bytecode.
                int maxStack = Math.max(
                        Math.max(returnTypeInfo.maxStack(), returnTypeInfo.type().getMinStack()),
                        code.computeMaxStack(maxLocals, isStatic, classWriter.getClassName(), descriptor, classWriter.getConstantPool()));

                // Add debug information if enabled
                if (compiler.getOptions().debug()) {
                    List<ClassWriter.LineNumberEntry> lineNumbers = code.getLineNumbers();
                    List<ClassWriter.LocalVariableEntry> localVariableTable = new java.util.ArrayList<>();

                    // Build LocalVariableTable from compilation context
                    int codeLength = code.getCurrentOffset();
                    for (LocalVariable var : context.getLocalVariableTable().getAllVariables()) {
                        localVariableTable.add(new ClassWriter.LocalVariableEntry(
                                0, // startPc - variable scope starts at method beginning
                                codeLength, // length - variable scope covers entire method
                                var.name(),
                                var.type(),
                                var.index()
                        ));
                    }

                    // Generate stack map table for methods with branches (required for Java 7+)
                    var stackMapTable = code.generateStackMapTable(maxLocals, isStatic, classWriter.getClassName(), descriptor, classWriter.getConstantPool());
                    var exceptionTable = code.getExceptionTable().isEmpty() ? null : code.getExceptionTable();
                    classWriter.addMethod(accessFlags, methodName, descriptor, code.toByteArray(), maxStack, maxLocals,
                            lineNumbers, localVariableTable, stackMapTable, exceptionTable);
                } else {
                    var stackMapTable = code.generateStackMapTable(maxLocals, isStatic, classWriter.getClassName(), descriptor, classWriter.getConstantPool());
                    var exceptionTable = code.getExceptionTable().isEmpty() ? null : code.getExceptionTable();
                    classWriter.addMethod(accessFlags, methodName, descriptor, code.toByteArray(), maxStack, maxLocals,
                            null, null, stackMapTable, exceptionTable);
                }

                // Generate overloaded methods for default parameters
                generateDefaultParameterOverloads(classWriter, classMethod, methodName, function, returnTypeInfo, accessFlags);
            } catch (Swc4jByteCodeCompilerException e) {
                // Preserve the original location and message of the compiler error.
                throw e;
            } catch (Exception e) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), classMethod, "Failed to generate method: " + methodName, e);
            } finally {
                // Pop the method type parameter scope when done
                if (methodTypeParamScope != null) {
                    compiler.getMemory().getCompilationContext().popTypeParameterScope();
                }
            }
        }
    }

    private void generateAbstractMethod(
            ClassWriter classWriter,
            Swc4jAstClassMethod method,
            String methodName,
            Swc4jAstFunction function) throws Swc4jByteCodeCompilerException {
        // Push type parameters scope for generic methods (type erasure)
        TypeParameterScope methodTypeParamScope = function.getTypeParams()
                .map(TypeParameterScope::fromDecl)
                .orElse(null);
        if (methodTypeParamScope != null) {
            compiler.getMemory().getCompilationContext().pushTypeParameterScope(methodTypeParamScope);
        }

        try {
            // Reset compilation context to analyze parameters and return type
            compiler.getMemory().resetCompilationContext(method.isStatic());

            // Analyze function parameters
            compiler.getVariableAnalyzer().analyzeParameters(function);

            // Determine return type from explicit annotation
            ReturnTypeInfo returnTypeInfo = compiler.getTypeResolver().analyzeReturnType(function, null);
            String descriptor = generateDescriptor(function, returnTypeInfo);

            // ACC_ABSTRACT + access modifier (no ACC_STATIC for abstract methods, but they can be static in interfaces)
            int accessFlags = getAccessFlags(method.getAccessibility()) | 0x0400; // ACC_ABSTRACT
            if (method.isStatic()) {
                accessFlags |= 0x0008; // ACC_STATIC
            }

            // Abstract methods have no code (null)
            classWriter.addMethod(accessFlags, methodName, descriptor, null, 0, 0);
        } finally {
            // Pop the method type parameter scope when done
            if (methodTypeParamScope != null) {
                compiler.getMemory().getCompilationContext().popTypeParameterScope();
            }
        }
    }

    private CodeBuilder generateCode(
            ClassWriter classWriter,
            Swc4jAstFunctionBody functionBody,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        CodeBuilder code = new CodeBuilder();

        // Process statements in the method body
        compiler.getStatementProcessor().generate(code, classWriter, functionBody.getStmts(), returnTypeInfo);

        // Add implicit return for void methods if not already present
        if (returnTypeInfo != null && returnTypeInfo.type() == ReturnType.VOID) {
            // Check if the last bytecode is not already a terminal instruction
            byte[] bytecode = code.toByteArray();
            if (bytecode.length == 0 || !CodeGeneratorUtils.isTerminalBytecode(bytecode[bytecode.length - 1] & 0xFF)) {
                code.returnVoid();
            }
        }

        return code;
    }

    /**
     * Generates overloaded methods for parameters with default values.
     * For each default parameter, generates a method that calls the full method with the default value.
     */
    private void generateDefaultParameterOverloads(
            ClassWriter classWriter,
            Swc4jAstClassMethod method,
            String methodName,
            Swc4jAstFunction function,
            ReturnTypeInfo returnTypeInfo,
            int baseAccessFlags) throws Swc4jByteCodeCompilerException {
        List<Swc4jAstParam> params = function.getParams();
        validateDefaultParameterOrder(params);

        // Find the index of the first default parameter
        int firstDefaultIndex = -1;
        for (int i = 0; i < params.size(); i++) {
            if (compiler.getTypeResolver().hasDefaultValue(params.get(i).getPat())) {
                firstDefaultIndex = i;
                break;
            }
        }

        // No default parameters, nothing to generate
        if (firstDefaultIndex == -1) {
            return;
        }

        // Get full method descriptor for calling
        String fullDescriptor = generateDescriptor(function, returnTypeInfo);
        String internalClassName = compiler.getMemory().getCompilationContext().getCurrentClassInternalName();

        // Generate overloads for each valid parameter count
        // e.g., for add(a: int, b: int = 10, c: int = 20):
        // - add(int a) calls add(a, 10, 20)
        // - add(int a, int b) calls add(a, b, 20)
        for (int paramCount = firstDefaultIndex; paramCount < params.size(); paramCount++) {
            generateOverloadMethod(classWriter, method, methodName, function, returnTypeInfo,
                    baseAccessFlags, paramCount, fullDescriptor, internalClassName);
        }
    }

    /**
     * Generates a method descriptor string for the given function.
     *
     * @param function       the function to generate a descriptor for
     * @param returnTypeInfo the return type information
     * @return the method descriptor string
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    private String generateDescriptor(
            Swc4jAstFunction function,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        // Build parameter descriptors
        StringBuilder paramDescriptors = new StringBuilder();
        for (Swc4jAstParam param : function.getParams()) {
            String paramType = compiler.getTypeResolver().extractParameterType(param.getPat());
            paramDescriptors.append(paramType);
        }

        String returnDescriptor = TypeConversionUtils.getReturnDescriptor(returnTypeInfo);

        return "(" + paramDescriptors + ")" + returnDescriptor;
    }

    /**
     * Generates a single overload method that calls the full method with default values.
     */
    private void generateOverloadMethod(
            ClassWriter classWriter,
            Swc4jAstClassMethod method,
            String methodName,
            Swc4jAstFunction function,
            ReturnTypeInfo returnTypeInfo,
            int baseAccessFlags,
            int paramCount,
            String fullDescriptor,
            String internalClassName) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        List<Swc4jAstParam> params = function.getParams();
        boolean isStatic = method.isStatic();

        // Reset compilation context for this overload
        compiler.getMemory().resetCompilationContext(isStatic);

        // Build the overload descriptor (with fewer parameters)
        StringBuilder overloadParamDescriptors = new StringBuilder();
        for (int i = 0; i < paramCount; i++) {
            String paramType = compiler.getTypeResolver().extractParameterType(params.get(i).getPat());
            overloadParamDescriptors.append(paramType);
        }
        String returnDescriptor = TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        String overloadDescriptor = "(" + overloadParamDescriptors + ")" + returnDescriptor;

        // Generate bytecode for the overload
        CodeBuilder code = new CodeBuilder();

        // Load 'this' for instance methods
        int slot = 0;
        if (!isStatic) {
            code.aload(0);
            slot = 1;
        }

        // Load parameters that are provided
        for (int i = 0; i < paramCount; i++) {
            String paramType = compiler.getTypeResolver().extractParameterType(params.get(i).getPat());
            CodeGeneratorUtils.loadParameter(code, slot, paramType);
            slot += CodeGeneratorUtils.getSlotSize(paramType);
        }

        // Generate default values for remaining parameters
        for (int i = paramCount; i < params.size(); i++) {
            ISwc4jAstExpr defaultValue = compiler.getTypeResolver().extractDefaultValue(params.get(i).getPat());
            if (defaultValue != null) {
                // Create ReturnTypeInfo for the expected parameter type
                String paramType = compiler.getTypeResolver().extractParameterType(params.get(i).getPat());
                ReturnTypeInfo expectedType = CodeGeneratorUtils.createReturnTypeInfoFromDescriptor(paramType);
                compiler.getExpressionProcessor().generate(code, classWriter, defaultValue, expectedType);
            } else {
                // This shouldn't happen if firstDefaultIndex is correct
                throw new Swc4jByteCodeCompilerException(getSourceCode(), params.get(i),
                        "Expected default value for parameter at index " + i);
            }
        }

        // Call the full method
        int methodRef = cp.addMethodRef(internalClassName, methodName, fullDescriptor);
        if (isStatic) {
            code.invokestatic(methodRef);
        } else if (method.getAccessibility()
                .map(a -> a == Swc4jAstAccessibility.Private)
                .orElse(false)) {
            code.invokespecial(methodRef);
        } else {
            code.invokevirtual(methodRef);
        }

        // Return the result
        CodeGeneratorUtils.generateReturn(code, returnTypeInfo);

        // Calculate max locals for the overload
        int maxLocals = isStatic ? 0 : 1;
        for (int i = 0; i < paramCount; i++) {
            String paramType = compiler.getTypeResolver().extractParameterType(params.get(i).getPat());
            maxLocals += CodeGeneratorUtils.getSlotSize(paramType);
        }

        classWriter.addMethod(baseAccessFlags, methodName, overloadDescriptor, code.toByteArray(),
                code.computeMaxStack(maxLocals, isStatic, classWriter.getClassName(), overloadDescriptor, cp),
                maxLocals);
    }

    /**
     * Converts TypeScript/ES accessibility to JVM access flags.
     *
     * @param accessibility the accessibility modifier (Public, Protected, Private)
     * @return JVM access flags (ACC_PUBLIC=0x0001, ACC_PROTECTED=0x0004, ACC_PRIVATE=0x0002)
     */
    private int getAccessFlags(Optional<Swc4jAstAccessibility> accessibility) {
        if (accessibility.isEmpty()) {
            return 0x0001; // Default to ACC_PUBLIC
        }
        return switch (accessibility.get()) {
            case Public -> 0x0001;    // ACC_PUBLIC
            case Protected -> 0x0004; // ACC_PROTECTED
            case Private -> 0x0002;   // ACC_PRIVATE
        };
    }

    private void validateDefaultParameterOrder(List<Swc4jAstParam> params) throws Swc4jByteCodeCompilerException {
        boolean seenDefaultParameter = false;
        for (Swc4jAstParam param : params) {
            boolean hasDefault = compiler.getTypeResolver().hasDefaultValue(param.getPat());
            if (hasDefault) {
                seenDefaultParameter = true;
                continue;
            }
            if (seenDefaultParameter) {
                throw new Swc4jByteCodeCompilerException(
                        getSourceCode(),
                        param,
                        "Default parameters must come after all required parameters");
            }
        }
    }
}
