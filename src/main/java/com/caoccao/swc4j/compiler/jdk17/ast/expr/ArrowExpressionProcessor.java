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

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstArrowFunctionBody;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.swc4j.compiler.jdk17.VariableAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.clazz.BridgeMethodProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.*;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.ScopedFunctionalInterfaceRegistry.SamMethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Generates bytecode for arrow expressions by creating anonymous inner classes.
 * <p>
 * Arrow expressions like {@code (x: int) => x * 2} are compiled to anonymous inner classes
 * that implement a functional interface (e.g., java.util.function.IntUnaryOperator).
 */
public final class ArrowExpressionProcessor extends BaseAstProcessor<Swc4jAstArrowExpr> {
    private final BridgeMethodProcessor bridgeMethodProcessor;

    /**
     * Constructs a new ArrowExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public ArrowExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
        bridgeMethodProcessor = new BridgeMethodProcessor(compiler);
    }

    private static String getConstructorDescriptor(List<CapturedVariable> capturedVariables) {
        StringBuilder descriptor = new StringBuilder("(");
        for (CapturedVariable captured : capturedVariables) {
            descriptor.append(captured.type());
        }
        return descriptor.append(")V").toString();
    }

    /**
     * Find the interface that an arrow function implements, and the types of its parameters and its result.
     *
     * @param arrowExpr      the arrow function
     * @param targetTypeInfo the expected type or null
     */
    private ArrowTypeInfo analyzeArrowType(Swc4jAstArrowExpr arrowExpr, ReturnTypeInfo targetTypeInfo)
            throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> params = arrowExpr.getParams();
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope =
                arrowExpr.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        context.pushTypeParameterScope(typeParameterScope);
        try {
            String targetType = targetTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(targetTypeInfo);
            var registry = compiler.getMemory().getScopedFunctionalInterfaceRegistry();
            List<String> targetParamTypes = registry.getParamTypes(targetType);
            List<String> elementTypes = compiler.getMemory().getCallbackParameterTypes().get(arrowExpr);
            List<String> paramTypes = new ArrayList<>();
            List<String> interfaceParamTypes = new ArrayList<>();
            for (int i = 0; i < params.size(); i++) {
                String paramType = compiler.getTypeResolver().extractParameterType(params.get(i));
                if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(paramType)) {
                    // The context knows the type of a parameter without an annotation
                    if (elementTypes != null && i < elementTypes.size() && elementTypes.get(i) != null) {
                        paramType = elementTypes.get(i);
                    } else if (targetParamTypes != null && i < targetParamTypes.size()) {
                        paramType = targetParamTypes.get(i);
                    }
                }
                paramTypes.add(paramType);
                // null stands for a missing argument, so a primitive parameter with a default value is boxed
                interfaceParamTypes.add(params.get(i) instanceof Swc4jAstAssignPat
                        ? TypeConversionUtils.getWrapperType(paramType) : paramType);
            }
            ReturnTypeInfo returnInfo = ArrowExprUtils.analyzeReturnType(compiler, arrowExpr, paramTypes);
            String interfaceType = targetParamTypes != null ? targetType
                    : compiler.getFunctionTypeResolver().getInterfaceDescriptor(
                    interfaceParamTypes, TypeConversionUtils.getReturnDescriptor(returnInfo),
                    !params.isEmpty() && params.get(params.size() - 1) instanceof Swc4jAstRestPat);
            String interfaceName = TypeConversionUtils.descriptorToInternalName(interfaceType);
            SamMethodInfo samInfo = registry.getSamMethodInfo(interfaceName);
            // A parameter that the interface does not pass has no value
            if (samInfo.paramTypes().size() < params.size()) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "The arrow function has "
                        + params.size() + " parameters, but " + interfaceName.replace('/', '.') + " passes "
                        + samInfo.paramTypes().size());
            }
            return createArrowTypeInfo(arrowExpr, interfaceName, samInfo, paramTypes, returnInfo);
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
    }

    /**
     * Find the variables that an arrow function takes from its surroundings.
     *
     * @param arrowExpr         the arrow function
     * @param selfReferenceName the name of the variable that the arrow function is the value of, or null
     * @return the captured variables, whose slots or fields the instantiation loads by name
     */
    private List<CapturedVariable> analyzeCapturedVariables(Swc4jAstArrowExpr arrowExpr, String selfReferenceName) {
        List<CapturedVariable> capturedVariables = new ArrayList<>();
        for (String name : BindingAnalyzer.findFreeNames(arrowExpr.getParams(), arrowExpr.getBody())) {
            CapturedVariable capturedVariable = VariableUtils.resolveCapture(compiler, null, null, name);
            if (capturedVariable != null && !name.equals(selfReferenceName)) {
                capturedVariables.add(new CapturedVariable(name, "captured$" + name, capturedVariable.type(),
                        capturedVariable.isHolder(), capturedVariable.originalType(), capturedVariable.isMutable(),
                        capturedVariable.details()));
            }
        }
        return capturedVariables;
    }

    /**
     * Create the type of an arrow function. The result of the interface method is the contract for the body.
     */
    private ArrowTypeInfo createArrowTypeInfo(
            Swc4jAstArrowExpr arrowExpr,
            String interfaceName,
            SamMethodInfo samInfo,
            List<String> paramTypes,
            ReturnTypeInfo returnInfo) throws Swc4jByteCodeCompilerException {
        String returnType = samInfo.returnType();
        if (arrowExpr.getReturnType().isPresent() && returnInfo.type() != ReturnType.VOID
                && !TypeConversionUtils.isPrimitiveType(returnType) && !ConstantJavaType.ABBR_VOID.equals(returnType)) {
            // The erased result keeps the annotated type, for example Long for a long that is returned as Object
            String annotatedType = TypeConversionUtils.getWrapperType(TypeConversionUtils.getReturnDescriptor(returnInfo));
            if (ClassHierarchyUtils.isAssignable(compiler, annotatedType, returnType)) {
                returnType = annotatedType;
            }
        }
        return new ArrowTypeInfo(interfaceName, samInfo, paramTypes,
                ReturnTypeInfo.of(getSourceCode(), arrowExpr, returnType, returnInfo.genericTypeInfo()),
                returnInfo.type() != ReturnType.VOID);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generate(code, classWriter, arrowExpr, returnTypeInfo, null, null);
    }

    /**
     * Generate an arrow function that is the value of a variable.
     *
     * @param code              the code builder
     * @param classWriter       the class writer
     * @param arrowExpr         the arrow function
     * @param returnTypeInfo    the type of the variable, or null
     * @param selfReferenceName the name that refers to the function itself in its body, or null
     * @param selfReferenceType the type descriptor of the name, or null for the type of the function
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            ReturnTypeInfo returnTypeInfo,
            String selfReferenceName,
            String selfReferenceType) throws Swc4jByteCodeCompilerException {
        if (arrowExpr.isAsync()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Async arrow functions are not supported");
        }
        if (arrowExpr.isGenerator()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Generator arrow functions are not supported");
        }
        CompilationContext context = compiler.getMemory().getCompilationContext();
        // A function expression has a this of its own, which is not supported
        boolean hasLexicalThis = !Boolean.FALSE.equals(context.popCaptureThisOverride());
        String currentClass = context.getCurrentClassInternalName();
        String lambdaClassName = compiler.getMemory().getUniqueClassName(
                (currentClass == null ? "" : currentClass) + "$Lambda$");
        List<CapturedVariable> capturedVariables = analyzeCapturedVariables(arrowExpr, selfReferenceName);
        String thisClassName = context.getLexicalClassInternalName();
        boolean isStatic = !hasLexicalThis || context.isStaticContext() || thisClassName == null;
        if (!isStatic && (ArrowExprUtils.referencesThis(arrowExpr.getBody())
                || arrowExpr.getParams().stream().anyMatch(ArrowExprUtils::referencesThis))) {
            capturedVariables.add(0, new CapturedVariable("this", "captured$this", "L" + thisClassName + ";"));
        }
        ArrowTypeInfo typeInfo = analyzeArrowType(arrowExpr, returnTypeInfo);
        registerLambdaClass(lambdaClassName, typeInfo.interfaceName());
        CapturedVariable selfReference = selfReferenceName == null ? null : new CapturedVariable(selfReferenceName, null,
                selfReferenceType == null ? "L" + typeInfo.interfaceName() + ";" : selfReferenceType);
        generateLambdaClass(classWriter, lambdaClassName, arrowExpr, typeInfo, capturedVariables, isStatic, selfReference);
        generateInstantiation(code, classWriter, arrowExpr, lambdaClassName, capturedVariables);
    }

    private void generateInstantiation(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            String lambdaClassName,
            List<CapturedVariable> capturedVariables) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        code.newInstance(cp.addClass(lambdaClassName));
        code.dup();
        for (CapturedVariable captured : capturedVariables) {
            if ("this".equals(captured.name())) {
                ThisUtils.loadThis(compiler, code, classWriter, arrowExpr);
            } else {
                VariableUtils.resolveCapture(compiler, code, classWriter, captured.name());
            }
        }
        code.invokespecial(cp.addMethodRef(
                lambdaClassName, ConstantJavaMethod.METHOD_INIT, getConstructorDescriptor(capturedVariables)));
    }

    private void generateLambdaClass(
            ClassWriter outerClassWriter,
            String lambdaClassName,
            Swc4jAstArrowExpr arrowExpr,
            ArrowTypeInfo typeInfo,
            List<CapturedVariable> capturedVariables,
            boolean isStatic,
            CapturedVariable selfReference) throws Swc4jByteCodeCompilerException {
        ClassWriter classWriter = new ClassWriter(lambdaClassName, ConstantJavaType.JAVA_LANG_OBJECT);
        classWriter.addInterface(typeInfo.interfaceName());
        // The body can use the private members of the class around it
        classWriter.joinNest(outerClassWriter);
        for (CapturedVariable captured : capturedVariables) {
            classWriter.addField(0x0012, captured.fieldName(), captured.type()); // ACC_PRIVATE | ACC_FINAL
        }
        generateLambdaMethod(classWriter, lambdaClassName, arrowExpr, typeInfo, capturedVariables, isStatic, selfReference);
        try {
            generateLambdaConstructor(classWriter, lambdaClassName, capturedVariables, arrowExpr);
            bridgeMethodProcessor.generateOptionalMethods(classWriter, arrowExpr, typeInfo.interfaceName());
            compiler.getMemory().addByteCode(lambdaClassName, classWriter.toByteArray(), arrowExpr);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr,
                    "Failed to generate lambda class: " + e.getMessage(), e);
        }
    }

    private void generateLambdaConstructor(
            ClassWriter classWriter,
            String lambdaClassName,
            List<CapturedVariable> capturedVariables,
            Swc4jAstArrowExpr arrowExpr) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        int slot = 1;
        for (CapturedVariable captured : capturedVariables) {
            code.aload(0);
            CodeGeneratorUtils.loadParameter(code, slot, captured.type());
            code.putfield(cp.addFieldRef(lambdaClassName, captured.fieldName(), captured.type()));
            slot += CodeGeneratorUtils.getSlotSize(captured.type());
        }
        code.returnVoid();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, 0x0001, ConstantJavaMethod.METHOD_INIT,
                getConstructorDescriptor(capturedVariables), arrowExpr, null);
    }

    private void generateLambdaMethod(
            ClassWriter classWriter,
            String lambdaClassName,
            Swc4jAstArrowExpr arrowExpr,
            ArrowTypeInfo typeInfo,
            List<CapturedVariable> capturedVariables,
            boolean isStatic,
            CapturedVariable selfReference) throws Swc4jByteCodeCompilerException {
        CompilationContext outerContext = compiler.getMemory().getCompilationContext();
        CompilationContext context = compiler.getMemory().pushCompilationContext(false);
        try {
            context.enterNestedFunction(outerContext, lambdaClassName, isStatic);
            context.pushTypeParameterScope(arrowExpr.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null));
            context.setSharedDeclarations(
                    BindingAnalyzer.findSharedDeclarations(arrowExpr.getParams(), arrowExpr.getBody()));
            for (CapturedVariable captured : capturedVariables) {
                context.getCapturedVariables().put(captured.name(), captured);
            }
            if (selfReference != null) {
                // A recursive function is the value of its own name
                context.getCapturedVariables().put(selfReference.name(), selfReference);
            }
            CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
            generateParameters(code, classWriter, arrowExpr.getParams(), typeInfo);
            ISwc4jAstArrowFunctionBody arrowFunctionBody = arrowExpr.getBody();
            ReturnTypeInfo returnTypeInfo = typeInfo.returnTypeInfo();
            if (arrowFunctionBody instanceof Swc4jAstFunctionBody functionBody) {
                boolean isReturningUndefined = !typeInfo.hasValue() && returnTypeInfo.type() == ReturnType.OBJECT;
                context.setReturningUndefined(isReturningUndefined);
                compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody.getStmts());
                MethodGenerationUtils.generateBody(compiler, code, classWriter, functionBody.getStmts(), returnTypeInfo);
                if (isReturningUndefined && code.isReachable()) {
                    code.aconst_null(); // The function returns undefined
                    code.areturn();
                }
            } else if (arrowFunctionBody instanceof ISwc4jAstExpr expr) {
                if (returnTypeInfo.type() == ReturnType.VOID) {
                    compiler.getExpressionProcessor().generateDiscarded(code, classWriter, expr);
                } else {
                    compiler.getExpressionProcessor().generate(code, classWriter, expr, returnTypeInfo);
                }
                CodeGeneratorUtils.generateReturn(code, returnTypeInfo);
            }
            MethodGenerationUtils.addMethod(compiler, classWriter, code, 0x0001, typeInfo.samInfo().methodName(),
                    typeInfo.samInfo().methodDescriptor(), arrowExpr);
        } finally {
            compiler.getMemory().popCompilationContext();
        }
    }

    /**
     * Give the parameters of the arrow function their declared types, which can be more specific than the types
     * in the interface.
     */
    private void generateParameters(
            CodeBuilder code,
            ClassWriter classWriter,
            List<ISwc4jAstPat> params,
            ArrowTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        VariableAnalyzer variableAnalyzer = compiler.getVariableAnalyzer();
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        List<String> slotTypes = typeInfo.samInfo().paramTypes();
        int[] slots = new int[slotTypes.size()];
        for (int i = 0; i < slots.length; i++) {
            slots[i] = i < params.size() && slotTypes.get(i).equals(typeInfo.paramTypes().get(i))
                    ? variableAnalyzer.analyzeParameter(params.get(i), slotTypes.get(i))
                    : localVariableTable.allocateTemporary(slotTypes.get(i));
        }
        localVariableTable.setParameters();
        int[] variableSlots = slots.clone();
        for (int i = 0; i < params.size(); i++) {
            String type = typeInfo.paramTypes().get(i);
            if (!slotTypes.get(i).equals(type)) {
                variableSlots[i] = variableAnalyzer.analyzeParameter(params.get(i), type);
            }
        }
        for (int i = 0; i < params.size(); i++) {
            ISwc4jAstPat param = params.get(i);
            String slotType = slotTypes.get(i);
            String type = typeInfo.paramTypes().get(i);
            boolean isRest = param instanceof Swc4jAstRestPat && TypeConversionUtils.isArrayDescriptor(type);
            boolean canBeMissing = !TypeConversionUtils.isPrimitiveType(slotType)
                    && (isRest || param instanceof Swc4jAstAssignPat);
            boolean isConverted = variableSlots[i] != slots[i];
            List<Integer> missingBranches = List.of();
            List<Integer> endBranches = List.of();
            if (canBeMissing) {
                code.aload(slots[i]);
                missingBranches = List.of(code.getCurrentOffset());
                code.ifnull(0);
            }
            if (isConverted) {
                CodeGeneratorUtils.loadParameter(code, slots[i], slotType);
                ValueConversionUtils.convertElement(compiler, code, classWriter, param, slotType, type);
                CodeGeneratorUtils.storeVariable(code, variableSlots[i], type);
            }
            if (canBeMissing) {
                endBranches = CodeGeneratorUtils.generateGoto(code);
                CodeGeneratorUtils.patchBranches(code, missingBranches);
                if (param instanceof Swc4jAstAssignPat assignPat) {
                    compiler.getExpressionProcessor().generateValue(code, classWriter, assignPat.getRight(), type,
                            compiler.getTypeResolver().extractGenericTypeInfo(
                                    compiler.getTypeResolver().getTypeAnn(assignPat.getLeft())));
                } else {
                    code.iconst(0);
                    CodeGeneratorUtils.newArray(code, classWriter, TypeConversionUtils.getArrayElementType(type));
                }
                CodeGeneratorUtils.storeVariable(code, variableSlots[i], type);
                CodeGeneratorUtils.patchBranches(code, endBranches);
            }
            MethodGenerationUtils.generateParameterNames(compiler, code, classWriter, param, type, variableSlots[i]);
        }
    }

    /**
     * Get the functional interface of an arrow function without a target type.
     *
     * @param arrowExpr the arrow function
     * @return the type descriptor of the interface
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public String getInterfaceDescriptor(Swc4jAstArrowExpr arrowExpr) throws Swc4jByteCodeCompilerException {
        // An enclosing arrow function asks again for each of its own type inferences
        Map<Swc4jAstArrowExpr, String> descriptors = compiler.getMemory().getArrowDescriptors();
        String descriptor = descriptors.get(arrowExpr);
        if (descriptor == null) {
            descriptor = "L" + analyzeArrowType(arrowExpr, null).interfaceName() + ";";
            descriptors.put(arrowExpr, descriptor);
        }
        return descriptor;
    }

    /**
     * Register a lambda class, so that its super types are known.
     */
    private void registerLambdaClass(String lambdaClassName, String interfaceName) {
        JavaTypeInfo typeInfo = new JavaTypeInfo(lambdaClassName, "", lambdaClassName);
        typeInfo.setDeclaredInTypeScript(true);
        int lastSlash = interfaceName.lastIndexOf('/');
        typeInfo.addParentTypeInfo(new JavaTypeInfo(
                interfaceName.substring(lastSlash + 1),
                interfaceName.substring(0, Math.max(0, lastSlash)).replace('/', '.'),
                interfaceName, JavaType.INTERFACE));
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(lambdaClassName, typeInfo);
    }

    /**
     * Record for arrow function type information.
     */
    private record ArrowTypeInfo(
            String interfaceName,
            SamMethodInfo samInfo,
            List<String> paramTypes,
            ReturnTypeInfo returnTypeInfo,
            boolean hasValue) {
    }
}
