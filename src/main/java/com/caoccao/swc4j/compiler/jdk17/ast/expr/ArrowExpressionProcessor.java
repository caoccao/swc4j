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
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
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
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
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
import java.util.HashMap;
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
    private ThisObject thisObject;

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

    private ArrowTypeInfo analyzeArrowType(Swc4jAstArrowExpr arrowExpr, ReturnTypeInfo targetTypeInfo)
            throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> params = arrowExpr.getParams();
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope =
                arrowExpr.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        context.pushTypeParameterScope(typeParameterScope);
        try {
            String targetType =
                    targetTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(targetTypeInfo);
            var registry = compiler.getMemory().getScopedFunctionalInterfaceRegistry();
            List<String> targetParamTypes = registry.getParamTypes(targetType);
            GenericTypeInfo functionTypeInfo = getFunctionTypeInfo(arrowExpr, targetType, targetTypeInfo);
            List<GenericTypeInfo.ElementType> paramTypes = new ArrayList<>();
            List<String> interfaceParamTypes = new ArrayList<>();
            for (int i = 0; i < params.size(); i++) {
                ISwc4jAstPat param = params.get(i);
                GenericTypeInfo.ElementType paramType =
                        compiler.getTypeResolver().extractParameterElementType(param);
                boolean isAnnotated = compiler.getTypeResolver().getTypeAnn(
                        param instanceof Swc4jAstAssignPat assignPat ? assignPat.getLeft() : param).isPresent();
                if (!isAnnotated && !(param instanceof Swc4jAstRestPat)) {
                    paramType = getContextualType(paramType, functionTypeInfo, targetParamTypes, i);
                }
                paramTypes.add(paramType);
                // An omitted argument has to be distinguishable from every value
                interfaceParamTypes.add(param instanceof Swc4jAstAssignPat
                        ? TypeConversionUtils.getWrapperType(paramType.type()) : paramType.type());
            }
            ReturnTypeInfo returnInfo = ArrowExprUtils.analyzeReturnType(compiler, arrowExpr, paramTypes);
            String interfaceType = targetParamTypes != null ? targetType
                    : compiler.getFunctionTypeResolver().getInterfaceDescriptor(
                    interfaceParamTypes, TypeConversionUtils.getReturnDescriptor(returnInfo),
                    !params.isEmpty() && params.get(params.size() - 1) instanceof Swc4jAstRestPat);
            String interfaceName = TypeConversionUtils.descriptorToInternalName(interfaceType);
            SamMethodInfo samInfo = registry.getSamMethodInfo(interfaceName);
            if (samInfo.paramTypes().size() < params.size()) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "The arrow function has "
                        + params.size() + " parameters, but " + interfaceName.replace('/', '.') + " passes "
                        + samInfo.paramTypes().size());
            }
            return createArrowTypeInfo(arrowExpr, interfaceName, samInfo, paramTypes, returnInfo,
                    functionTypeInfo == null ? null : functionTypeInfo.getReturnType());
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

    private ArrowTypeInfo createArrowTypeInfo(
            Swc4jAstArrowExpr arrowExpr,
            String interfaceName,
            SamMethodInfo samInfo,
            List<GenericTypeInfo.ElementType> paramTypes,
            ReturnTypeInfo returnInfo,
            GenericTypeInfo.ElementType targetReturnType) throws Swc4jByteCodeCompilerException {
        String returnType = samInfo.returnType();
        GenericTypeInfo returnTypeInfo = returnInfo.genericTypeInfo();
        boolean isReference = !TypeConversionUtils.isPrimitiveType(returnType) && !ConstantJavaType.ABBR_VOID.equals(returnType);
        if (arrowExpr.getReturnType().isPresent()) {
            if (isReference && returnInfo.type() != ReturnType.VOID) {
                // The declared type decides how the values are converted
                String annotatedType =
                        TypeConversionUtils.getWrapperType(TypeConversionUtils.getReturnDescriptor(returnInfo));
                if (ClassHierarchyUtils.isAssignable(compiler, annotatedType, returnType)) {
                    returnType = annotatedType;
                }
            }
        } else if (targetReturnType != null && !ConstantJavaType.ABBR_VOID.equals(targetReturnType.type())
                && !targetReturnType.equals(GenericTypeInfo.ElementType.OBJECT)) {
            // The place where the function is used decides how the values are converted
            returnTypeInfo = targetReturnType.genericTypeInfo();
            if (isReference && ClassHierarchyUtils.isAssignable(compiler, targetReturnType.getBoxedType(), returnType)) {
                returnType = targetReturnType.getBoxedType();
            }
        }
        return new ArrowTypeInfo(interfaceName, samInfo, paramTypes,
                ReturnTypeInfo.of(getSourceCode(), arrowExpr, returnType, returnTypeInfo),
                returnInfo.type() != ReturnType.VOID,
                new GenericTypeInfo.ElementType(TypeConversionUtils.getReturnDescriptor(returnInfo),
                        returnInfo.genericTypeInfo()));
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generate(code, classWriter, arrowExpr, returnTypeInfo, null);
    }

    /**
     * Generate an arrow function that is the value of a variable.
     *
     * @param code              the code builder
     * @param classWriter       the class writer
     * @param arrowExpr         the arrow function
     * @param returnTypeInfo    the type of the variable, or null
     * @param selfReferenceVariable the name that refers to the function itself in its body and its type, which is null for
     *                              the type of the function, or null
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            ReturnTypeInfo returnTypeInfo,
            CapturedVariable selfReferenceVariable) throws Swc4jByteCodeCompilerException {
        if (arrowExpr.isAsync()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Async arrow functions are not supported");
        }
        if (arrowExpr.isGenerator()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Generator arrow functions are not supported");
        }
        // The functions in the body belong to the body
        ThisObject currentThisObject = thisObject;
        thisObject = null;
        CompilationContext context = compiler.getMemory().getCompilationContext();
        if (currentThisObject != null) {
            CompilationContext.LexicalClass outerClass =
                    context.replaceLexicalClass(new CompilationContext.LexicalClass(currentThisObject.className, false));
            try {
                generate(code, classWriter, arrowExpr, returnTypeInfo, selfReferenceVariable, currentThisObject);
            } finally {
                context.replaceLexicalClass(outerClass);
            }
            return;
        }
        generate(code, classWriter, arrowExpr, returnTypeInfo, selfReferenceVariable, null);
    }

    private void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            ReturnTypeInfo returnTypeInfo,
            CapturedVariable selfReferenceVariable,
            ThisObject currentThisObject) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        // A function expression has a this of its own, which is only known in an object literal
        boolean hasLexicalThis = !Boolean.FALSE.equals(context.popCaptureThisOverride());
        String currentClass = context.getCurrentClassInternalName();
        List<CapturedVariable> capturedVariables = analyzeCapturedVariables(
                arrowExpr, selfReferenceVariable == null ? null : selfReferenceVariable.name());
        String thisClassName = context.getLexicalClassInternalName();
        boolean isStatic = !hasLexicalThis || context.isStaticContext() || thisClassName == null;
        if (!isStatic && (ArrowExprUtils.referencesThis(arrowExpr.getBody())
                || arrowExpr.getParams().stream().anyMatch(ArrowExprUtils::referencesThis))) {
            capturedVariables.add(0, new CapturedVariable("this", "captured$this", "L" + thisClassName + ";"));
        }
        ArrowTypeInfo typeInfo = analyzeArrowType(arrowExpr, returnTypeInfo);
        CapturedVariable selfReference = selfReferenceVariable == null || selfReferenceVariable.type() != null
                ? selfReferenceVariable : new CapturedVariable(
                selfReferenceVariable.name(), null, "L" + typeInfo.interfaceName() + ";");
        Map<CapturedVariable, GenericTypeInfo.ElementType> narrowedTypes = getNarrowedTypes(capturedVariables);
        LambdaKey key = new LambdaKey(arrowExpr.getBody(), typeInfo, List.copyOf(capturedVariables), narrowedTypes,
                selfReference, isStatic, thisClassName);
        String lambdaClassName = context.getFunctionClassNames().get(key);
        if (lambdaClassName == null) {
            lambdaClassName = compiler.getMemory().getUniqueClassName(
                    (currentClass == null ? "" : currentClass) + "$Lambda$");
            registerLambdaClass(lambdaClassName, typeInfo.interfaceName());
            generateLambdaClass(classWriter, lambdaClassName, arrowExpr, typeInfo, capturedVariables, narrowedTypes,
                    isStatic, selfReference);
            context.getFunctionClassNames().put(key, lambdaClassName);
        }
        generateInstantiation(code, classWriter, arrowExpr, lambdaClassName, capturedVariables, currentThisObject);
    }

    private void generateInstantiation(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            String lambdaClassName,
            List<CapturedVariable> capturedVariables,
            ThisObject currentThisObject) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        code.newInstance(cp.addClass(lambdaClassName));
        code.dup();
        for (CapturedVariable captured : capturedVariables) {
            if ("this".equals(captured.name()) && currentThisObject != null) {
                code.aload(currentThisObject.slot);
            } else if ("this".equals(captured.name())) {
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
            Map<CapturedVariable, GenericTypeInfo.ElementType> narrowedTypes,
            boolean isStatic,
            CapturedVariable selfReference) throws Swc4jByteCodeCompilerException {
        ClassWriter classWriter = new ClassWriter(lambdaClassName, ConstantJavaType.JAVA_LANG_OBJECT);
        classWriter.addInterface(typeInfo.interfaceName());
        classWriter.addInterface("com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionValue");
        // The body can use the private members of the class around it
        classWriter.joinNest(outerClassWriter);
        for (CapturedVariable captured : capturedVariables) {
            classWriter.addField(0x0012, captured.fieldName(), captured.type()); // ACC_PRIVATE | ACC_FINAL
        }
        generateLambdaMethod(classWriter, lambdaClassName, arrowExpr, typeInfo, capturedVariables, narrowedTypes,
                isStatic, selfReference);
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
            Map<CapturedVariable, GenericTypeInfo.ElementType> narrowedTypes,
            boolean isStatic,
            CapturedVariable selfReference) throws Swc4jByteCodeCompilerException {
        CompilationContext outerContext = compiler.getMemory().getCompilationContext();
        CompilationContext context = compiler.getMemory().pushCompilationContext(false);
        try {
            context.enterNestedFunction(outerContext, lambdaClassName, isStatic);
            ArrowExprUtils.enterNarrowedTypes(context, narrowedTypes);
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
            // The interface returns an object, but the function has no value
            boolean isReturningUndefined = !typeInfo.hasValue()
                    && (returnTypeInfo.type() == ReturnType.OBJECT || returnTypeInfo.type() == ReturnType.STRING);
            if (arrowFunctionBody instanceof Swc4jAstFunctionBody functionBody) {
                context.setReturningUndefined(isReturningUndefined);
                compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody.getStmts());
                MethodGenerationUtils.generateBody(compiler, code, classWriter, functionBody.getStmts(), returnTypeInfo);
                if (isReturningUndefined && code.isReachable()) {
                    code.aconst_null(); // The function returns undefined
                    code.areturn();
                }
            } else if (arrowFunctionBody instanceof ISwc4jAstExpr expr) {
                if (isReturningUndefined || returnTypeInfo.type() == ReturnType.VOID) {
                    compiler.getExpressionProcessor().generateDiscarded(code, classWriter, expr);
                    if (isReturningUndefined && code.isReachable()) {
                        code.aconst_null();
                    }
                } else {
                    compiler.getExpressionProcessor().generate(code, classWriter, expr, returnTypeInfo);
                }
                if (code.isReachable()) {
                    CodeGeneratorUtils.generateReturn(code, returnTypeInfo);
                }
            }
            MethodGenerationUtils.addMethod(compiler, classWriter, code, 0x0001, typeInfo.samInfo().methodName(),
                    typeInfo.samInfo().methodDescriptor(), arrowExpr);
        } finally {
            compiler.getMemory().popCompilationContext();
        }
    }

    /**
     * Generate a method of an object literal, in whose body {@code this} is the object.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param arrowExpr      the function
     * @param returnTypeInfo the type of the function
     * @param thisClassName  the internal name of the class of the object
     * @param thisSlot       the slot of the variable that holds the object
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateMethod(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            ReturnTypeInfo returnTypeInfo,
            String thisClassName,
            int thisSlot) throws Swc4jByteCodeCompilerException {
        ThisObject outerThisObject = thisObject;
        thisObject = new ThisObject(thisClassName, thisSlot);
        try {
            generate(code, classWriter, arrowExpr, returnTypeInfo, null);
        } finally {
            thisObject = outerThisObject;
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
        // The slots of the parameters are consecutive, so converted values and holders follow all of them
        int[] slots = slotTypes.stream().mapToInt(localVariableTable::allocateTemporary).toArray();
        localVariableTable.setParameters();
        int[] variableSlots = slots.clone();
        for (int i = 0; i < params.size(); i++) {
            GenericTypeInfo.ElementType type = typeInfo.paramTypes().get(i);
            if (!slotTypes.get(i).equals(type.type())) {
                variableSlots[i] = localVariableTable.allocateTemporary(type.type());
            }
            variableAnalyzer.analyzeParameter(params.get(i), type, variableSlots[i]);
        }
        for (int i = 0; i < params.size(); i++) {
            ISwc4jAstPat param = params.get(i);
            String slotType = slotTypes.get(i);
            GenericTypeInfo.ElementType paramType = typeInfo.paramTypes().get(i);
            String type = paramType.type();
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
            MethodGenerationUtils.generateParameterNames(
                    compiler, code, classWriter, param, paramType, variableSlots[i]);
        }
    }

    /**
     * Get the type of a parameter without an annotation from the place where the function is used.
     */
    private GenericTypeInfo.ElementType getContextualType(
            GenericTypeInfo.ElementType paramType,
            GenericTypeInfo functionTypeInfo,
            List<String> targetParamTypes,
            int index) {
        List<GenericTypeInfo.ElementType> types = functionTypeInfo == null ? null : functionTypeInfo.getParameterTypes();
        String slotType = targetParamTypes == null || index >= targetParamTypes.size() ? null : targetParamTypes.get(index);
        if (types != null && index < types.size() && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(types.get(index).type())
                && !ConstantJavaType.ABBR_VOID.equals(types.get(index).type())) {
            GenericTypeInfo.ElementType type = types.get(index);
            // The argument can be null if it is passed as an object
            return slotType == null || TypeConversionUtils.isPrimitiveType(slotType) ? type
                    : new GenericTypeInfo.ElementType(type.getBoxedType(), type.genericTypeInfo());
        }
        GenericTypeInfo typeInfo = types == null || index >= types.size() ? null : types.get(index).genericTypeInfo();
        return slotType == null ? new GenericTypeInfo.ElementType(paramType.type(), typeInfo)
                : new GenericTypeInfo.ElementType(slotType, typeInfo);
    }

    private GenericTypeInfo getFunctionTypeInfo(
            Swc4jAstArrowExpr arrowExpr, String targetType, ReturnTypeInfo targetTypeInfo) {
        GenericTypeInfo callbackType = compiler.getMemory().getCallbackTypes().get(arrowExpr);
        return callbackType != null ? callbackType : targetType == null ? null
                : compiler.getFunctionTypeResolver().getFunctionTypeInfo(
                new GenericTypeInfo.ElementType(targetType, targetTypeInfo.genericTypeInfo()));
    }

    /**
     * Gets the descriptor of the functional interface that an arrow function implements if nothing else is known.
     *
     * @param arrowExpr the arrow expression
     * @return the interface descriptor
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String getInterfaceDescriptor(Swc4jAstArrowExpr arrowExpr) throws Swc4jByteCodeCompilerException {
        return compiler.getTypeResolver().inferTypeFromExpr(arrowExpr);
    }

    /**
     * Get the types that the checks around the function prove for the captured variables.
     */
    private Map<CapturedVariable, GenericTypeInfo.ElementType> getNarrowedTypes(
            List<CapturedVariable> capturedVariables) {
        Map<CapturedVariable, GenericTypeInfo.ElementType> narrowedTypes = new HashMap<>();
        for (CapturedVariable captured : capturedVariables) {
            GenericTypeInfo.ElementType narrowedType = VariableUtils.getNarrowedType(compiler, captured.name());
            if (narrowedType != null) {
                narrowedTypes.put(captured, narrowedType);
            }
        }
        return narrowedTypes;
    }

    /**
     * Infer the function type of an arrow function if nothing else is known.
     *
     * @param arrowExpr the arrow expression
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstArrowExpr arrowExpr)
            throws Swc4jByteCodeCompilerException {
        ArrowTypeInfo typeInfo = analyzeArrowType(arrowExpr, null);
        return new GenericTypeInfo.ElementType("L" + typeInfo.interfaceName() + ";",
                GenericTypeInfo.ofFunction(typeInfo.paramTypes(), typeInfo.valueType()));
    }

    /**
     * Infer the type of the result of a function that is passed as an argument.
     *
     * @param expr         the function
     * @param functionType the type of the parameter
     * @return the type or null if the expression is no arrow function and no function expression
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferReturnType(ISwc4jAstExpr expr, GenericTypeInfo.ElementType functionType)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        Swc4jAstArrowExpr arrowExpr = innerExpr instanceof Swc4jAstFnExpr fnExpr
                ? compiler.getFunctionExpressionProcessor().toArrowExpr(fnExpr)
                : innerExpr instanceof Swc4jAstArrowExpr innerArrowExpr ? innerArrowExpr : null;
        return arrowExpr == null ? null : analyzeArrowType(arrowExpr, ReturnTypeInfo.of(
                getSourceCode(), expr, functionType.type(), functionType.genericTypeInfo())).valueType();
    }

    /**
     * Register a lambda class, so that its super types are known.
     */
    private void registerLambdaClass(String lambdaClassName, String interfaceName) {
        JavaTypeInfo typeInfo = new JavaTypeInfo(lambdaClassName, "", lambdaClassName);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.setFunction(true);
        int lastSlash = interfaceName.lastIndexOf('/');
        typeInfo.addParentTypeInfo(new JavaTypeInfo(
                interfaceName.substring(lastSlash + 1),
                interfaceName.substring(0, Math.max(0, lastSlash)).replace('/', '.'),
                interfaceName, JavaType.INTERFACE));
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(lambdaClassName, typeInfo);
    }

    /**
     * The object that {@code this} stands for in a method of an object literal.
     */
    private record ThisObject(String className, int slot) {
    }

    /**
     * Everything that the content of the class of a function depends on. The body stands for the function, because a
     * function expression becomes a new arrow function each time.
     */
    private record LambdaKey(
            ISwc4jAstArrowFunctionBody body,
            ArrowTypeInfo typeInfo,
            List<CapturedVariable> capturedVariables,
            Map<CapturedVariable, GenericTypeInfo.ElementType> narrowedTypes,
            CapturedVariable selfReference,
            boolean isStatic,
            String thisClassName) {
    }

    /**
     * The types of an arrow function.
     */
    private record ArrowTypeInfo(
            String interfaceName,
            SamMethodInfo samInfo,
            List<GenericTypeInfo.ElementType> paramTypes,
            ReturnTypeInfo returnTypeInfo,
            boolean hasValue,
            GenericTypeInfo.ElementType valueType) {
    }
}
