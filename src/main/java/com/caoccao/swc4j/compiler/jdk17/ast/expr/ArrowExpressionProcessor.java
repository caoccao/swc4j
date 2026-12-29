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
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstArrowFunctionBody;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstArrayPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstObjectPat;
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
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.clazz.BridgeMethodProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.*;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.ScopedFunctionalInterfaceRegistry.SamMethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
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
    private int lambdaCounter = 0;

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
     * Analyze arrow type with optional target type context for parameter type inference.
     *
     * @param arrowExpr      the arrow expression
     * @param targetTypeInfo optional target type info for inferring parameter types
     * @return ArrowTypeInfo containing the resolved types
     */
    private ArrowTypeInfo analyzeArrowType(Swc4jAstArrowExpr arrowExpr, ReturnTypeInfo targetTypeInfo)
            throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> params = arrowExpr.getParams();
        CompilationContext context = compiler.getMemory().getCompilationContext();

        // Register type parameters from the arrow expression (e.g., <T>(x: T): T => x)
        // This enables type erasure when extracting parameter types
        boolean hasTypeParams = arrowExpr.getTypeParams().isPresent();
        if (hasTypeParams) {
            var typeParamDecl = arrowExpr.getTypeParams().get();
            TypeParameterScope typeScope = TypeParameterScope.fromDecl(typeParamDecl);
            context.pushTypeParameterScope(typeScope);
        }
        try {

            // Try to get parameter types from target functional interface
            List<String> targetParamTypes = null;
            if (targetTypeInfo != null && targetTypeInfo.descriptor() != null) {
                targetParamTypes = getTargetInterfaceParamTypes(targetTypeInfo.descriptor());
            }

            // Build parameter types
            List<String> paramTypes = new ArrayList<>();
            for (int i = 0; i < params.size(); i++) {
                ISwc4jAstPat param = params.get(i);
                String paramType = compiler.getTypeResolver().extractParameterType(param);
                // If parameter type is Object and we have target type info, try to infer from target
                if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(paramType) && targetParamTypes != null && i < targetParamTypes.size()) {
                    paramType = targetParamTypes.get(i);
                }
                paramTypes.add(paramType);
            }

            // Determine return type
            ReturnTypeInfo returnInfo = ArrowExprUtils.analyzeReturnType(compiler, arrowExpr, paramTypes);

            // The interface of the target wins, for example UnaryOperator for a generic arrow function
            var registry = compiler.getMemory().getScopedFunctionalInterfaceRegistry();
            SamMethodInfo samInfo = null;
            String interfaceName = null;
            if (targetTypeInfo != null && TypeConversionUtils.isObjectDescriptor(targetTypeInfo.descriptor())) {
                interfaceName = TypeConversionUtils.descriptorToInternalName(targetTypeInfo.descriptor());
                samInfo = registry.getSamMethodInfo(interfaceName);
            }
            if (samInfo == null) {
                interfaceName = getInterfaceName(paramTypes, returnInfo);
                samInfo = registry.getSamMethodInfo(interfaceName);
            }
            if (samInfo.paramTypes().size() < params.size()) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "The arrow function has "
                        + params.size() + " parameters, but " + interfaceName.replace('/', '.') + " passes "
                        + samInfo.paramTypes().size());
            }
            return createArrowTypeInfo(arrowExpr, interfaceName, samInfo, paramTypes, returnInfo);
        } finally {
            // Pop the type parameter scope on every exit path, including an exception
            if (hasTypeParams) {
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
                        capturedVariable.isHolder(), capturedVariable.originalType(), capturedVariable.isMutable()));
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
        return new ArrowTypeInfo(interfaceName, samInfo.methodName(), samInfo.methodDescriptor(), paramTypes,
                ReturnTypeInfo.of(getSourceCode(), arrowExpr, returnType),
                returnInfo.type() != ReturnType.VOID);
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
     * @param selfReferenceName the name of the variable, which refers to the function itself in its body, or null
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrowExpr arrowExpr,
            ReturnTypeInfo returnTypeInfo,
            String selfReferenceName) throws Swc4jByteCodeCompilerException {
        if (arrowExpr.isAsync()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Async arrow functions are not supported");
        }
        if (arrowExpr.isGenerator()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Generator arrow functions are not supported");
        }
        CompilationContext context = compiler.getMemory().getCompilationContext();
        // A function expression has a this of its own, which is not supported
        boolean hasLexicalThis = !Boolean.FALSE.equals(context.popCaptureThisOverride());
        String lambdaClassName = generateLambdaClassName();
        List<CapturedVariable> capturedVariables = analyzeCapturedVariables(arrowExpr, selfReferenceName);
        String thisClassName = context.getLexicalClassInternalName();
        boolean isStatic = !hasLexicalThis || context.isStaticContext() || thisClassName == null;
        if (!isStatic && ArrowExprUtils.referencesThis(arrowExpr.getBody())) {
            capturedVariables.add(0, new CapturedVariable("this", "captured$this", "L" + thisClassName + ";"));
        }
        ArrowTypeInfo typeInfo = analyzeArrowType(arrowExpr, returnTypeInfo);
        registerLambdaClass(lambdaClassName, typeInfo.interfaceName());
        generateLambdaClass(classWriter, lambdaClassName, arrowExpr, typeInfo, capturedVariables, isStatic, selfReferenceName);
        generateInstantiation(code, classWriter, lambdaClassName, capturedVariables);
    }

    private void generateInstantiation(
            CodeBuilder code,
            ClassWriter classWriter,
            String lambdaClassName,
            List<CapturedVariable> capturedVariables) {
        var cp = classWriter.getConstantPool();
        code.newInstance(cp.addClass(lambdaClassName));
        code.dup();
        for (CapturedVariable captured : capturedVariables) {
            if ("this".equals(captured.name())) {
                ThisUtils.loadThis(compiler, code, classWriter);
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
            String selfReferenceName) throws Swc4jByteCodeCompilerException {
        ClassWriter classWriter = new ClassWriter(lambdaClassName, ConstantJavaType.JAVA_LANG_OBJECT);
        classWriter.addInterface(typeInfo.interfaceName());
        // The body can use the private members of the class around it
        classWriter.joinNest(outerClassWriter);
        for (CapturedVariable captured : capturedVariables) {
            classWriter.addField(0x0012, captured.fieldName(), captured.type()); // ACC_PRIVATE | ACC_FINAL
        }
        generateLambdaMethod(classWriter, lambdaClassName, arrowExpr, typeInfo, capturedVariables, isStatic, selfReferenceName);
        try {
            generateLambdaConstructor(classWriter, lambdaClassName, capturedVariables, arrowExpr);
            bridgeMethodProcessor.generateOptionalMethods(classWriter, arrowExpr, typeInfo.interfaceName());
            compiler.getMemory().getByteCodeMap().put(lambdaClassName.replace('/', '.'), classWriter.toByteArray());
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr,
                    "Failed to generate lambda class: " + e.getMessage(), e);
        }
    }

    private String generateLambdaClassName() {
        String currentClass = compiler.getMemory().getCompilationContext().getCurrentClassInternalName();
        String prefix = (currentClass == null ? "" : currentClass) + "$Lambda$";
        String lambdaClassName;
        do {
            lambdaClassName = prefix + (++lambdaCounter);
        } while (compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(lambdaClassName) != null);
        return lambdaClassName;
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
            String selfReferenceName) throws Swc4jByteCodeCompilerException {
        CompilationContext outerContext = compiler.getMemory().getCompilationContext();
        String selfReferenceType = selfReferenceName == null
                ? null : outerContext.getInferredType(selfReferenceName, null);
        CompilationContext context = compiler.getMemory().pushCompilationContext(false);
        try {
            context.enterNestedFunction(outerContext, lambdaClassName, isStatic);
            context.pushTypeParameterScope(arrowExpr.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null));
            context.setSharedDeclarations(
                    BindingAnalyzer.findSharedDeclarations(arrowExpr.getParams(), arrowExpr.getBody()));
            for (CapturedVariable captured : capturedVariables) {
                context.getCapturedVariables().put(captured.name(), captured);
            }
            if (selfReferenceType != null) {
                // A recursive function is the value of its own variable
                context.getCapturedVariables().put(selfReferenceName,
                        new CapturedVariable(selfReferenceName, null, selfReferenceType));
            }
            CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
            generateParameters(code, classWriter, arrowExpr.getParams(), typeInfo);
            ISwc4jAstArrowFunctionBody arrowFunctionBody = arrowExpr.getBody();
            ReturnTypeInfo returnTypeInfo = typeInfo.returnTypeInfo();
            if (arrowFunctionBody instanceof Swc4jAstFunctionBody functionBody) {
                boolean isReturningUndefined = !typeInfo.hasValue() && returnTypeInfo.type() == ReturnType.OBJECT;
                context.setReturningUndefined(isReturningUndefined);
                compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody);
                MethodGenerationUtils.generateBody(compiler, code, classWriter, functionBody, returnTypeInfo);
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
            MethodGenerationUtils.addMethod(compiler, classWriter, code, 0x0001, typeInfo.methodName(),
                    typeInfo.methodDescriptor(), arrowExpr);
        } finally {
            compiler.getMemory().popCompilationContext();
        }
    }

    /**
     * Declare the parameters. The interface determines the types of the slots, which are converted to the
     * types of the parameters.
     */
    private void generateParameters(
            CodeBuilder code,
            ClassWriter classWriter,
            List<ISwc4jAstPat> params,
            ArrowTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        List<String> slotTypes = ScoreUtils.parseParameterDescriptors(typeInfo.methodDescriptor());
        int[] slots = new int[slotTypes.size()];
        for (int i = 0; i < slots.length; i++) {
            // A parameter that needs no conversion is in its slot already
            slots[i] = i < params.size() && slotTypes.get(i).equals(typeInfo.paramTypes().get(i))
                    ? compiler.getVariableAnalyzer().analyzeParameter(params.get(i), slotTypes.get(i))
                    : localVariableTable.allocateTemporary(slotTypes.get(i));
        }
        for (int i = 0; i < params.size() && i < slots.length; i++) {
            ISwc4jAstPat param = params.get(i);
            String type = typeInfo.paramTypes().get(i);
            if (!slotTypes.get(i).equals(type)) {
                int slot = compiler.getVariableAnalyzer().analyzeParameter(param, type);
                CodeGeneratorUtils.loadParameter(code, slots[i], slotTypes.get(i));
                ValueConversionUtils.convert(compiler, code, classWriter, param, slotTypes.get(i), type);
                CodeGeneratorUtils.storeVariable(code, slot, type);
                slots[i] = slot;
            }
        }
        for (int i = 0; i < params.size() && i < slots.length; i++) {
            ISwc4jAstPat param = params.get(i);
            String type = typeInfo.paramTypes().get(i);
            boolean isRest = param instanceof Swc4jAstRestPat && TypeConversionUtils.isArrayDescriptor(type);
            if (isRest || param instanceof Swc4jAstAssignPat && !TypeConversionUtils.isPrimitiveType(type)) {
                // An absent argument is null
                code.aload(slots[i]);
                List<Integer> presentBranches = List.of(code.getCurrentOffset());
                code.ifnonnull(0);
                if (param instanceof Swc4jAstAssignPat assignPat) {
                    compiler.getExpressionProcessor().generateValue(code, classWriter, assignPat.getRight(), type);
                } else {
                    code.iconst(0);
                    CodeGeneratorUtils.newArray(code, classWriter, TypeConversionUtils.getArrayElementType(type));
                }
                CodeGeneratorUtils.storeVariable(code, slots[i], type);
                CodeGeneratorUtils.patchBranches(code, presentBranches);
            }
            MethodGenerationUtils.wrapParameter(compiler, code, classWriter, param);
            ISwc4jAstPat pat = param instanceof Swc4jAstAssignPat assignPat ? assignPat.getLeft() : param;
            if (pat instanceof Swc4jAstArrayPat || pat instanceof Swc4jAstObjectPat) {
                CodeGeneratorUtils.loadParameter(code, slots[i], type);
                PatternExtractionUtils.generateExtraction(compiler, code, classWriter, pat, Swc4jAstVarDeclKind.Let);
            }
        }
    }

    private String getConsumerInterface(String paramType) {
        return switch (paramType) {
            case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.JAVA_UTIL_FUNCTION_INT_CONSUMER;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_CONSUMER;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_CONSUMER;
            default -> ConstantJavaType.JAVA_UTIL_FUNCTION_CONSUMER;
        };
    }

    private String getFunctionInterface(String paramType, ReturnTypeInfo returnInfo) {
        // Check for primitive specializations
        return switch (paramType) {
            case ConstantJavaType.ABBR_INTEGER -> {
                if (returnInfo.type() == ReturnType.INT) {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_INT_UNARY_OPERATOR;
                } else if (returnInfo.type() == ReturnType.BOOLEAN) {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_INT_PREDICATE;
                } else {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_INT_FUNCTION;
                }
            }
            case ConstantJavaType.ABBR_LONG -> {
                if (returnInfo.type() == ReturnType.LONG) {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_UNARY_OPERATOR;
                } else {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_FUNCTION;
                }
            }
            case ConstantJavaType.ABBR_DOUBLE -> {
                if (returnInfo.type() == ReturnType.DOUBLE) {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_UNARY_OPERATOR;
                } else {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_FUNCTION;
                }
            }
            default -> {
                if (returnInfo.type() == ReturnType.BOOLEAN) {
                    yield ConstantJavaType.JAVA_UTIL_FUNCTION_PREDICATE;
                }
                yield ConstantJavaType.JAVA_UTIL_FUNCTION_FUNCTION;
            }
        };
    }

    /**
     * Get the type of an arrow function without a type from its surroundings.
     *
     * @param arrowExpr the arrow function
     * @return the descriptor of the functional interface that the arrow function implements
     * @throws Swc4jByteCodeCompilerException if there is no interface for it
     */
    public String getInterfaceDescriptor(Swc4jAstArrowExpr arrowExpr) throws Swc4jByteCodeCompilerException {
        Map<Swc4jAstArrowExpr, String> descriptors = compiler.getMemory().getArrowDescriptors();
        String descriptor = descriptors.get(arrowExpr);
        if (descriptor == null) {
            descriptor = "L" + analyzeArrowType(arrowExpr, null).interfaceName() + ";";
            descriptors.put(arrowExpr, descriptor);
        }
        return descriptor;
    }

    /**
     * Get the interface for an arrow function without a type from its surroundings.
     */
    private String getInterfaceName(List<String> paramTypes, ReturnTypeInfo returnInfo)
            throws Swc4jByteCodeCompilerException {
        boolean isVoid = returnInfo.type() == ReturnType.VOID;
        // Java has no interface for more than two parameters, and an erased array would not be recognized as one
        if (paramTypes.size() > 2 || paramTypes.stream().anyMatch(TypeConversionUtils::isArrayDescriptor)) {
            return TypeConversionUtils.descriptorToInternalName(compiler.getTypeResolver().generateFunctionalInterface(
                    paramTypes, TypeConversionUtils.getReturnDescriptor(returnInfo)));
        }
        switch (paramTypes.size()) {
            case 0 -> {
                return isVoid ? ConstantJavaType.JAVA_LANG_RUNNABLE : getSupplierInterface(returnInfo);
            }
            case 1 -> {
                return isVoid ? getConsumerInterface(paramTypes.get(0)) : getFunctionInterface(paramTypes.get(0), returnInfo);
            }
            default -> {
                if (isVoid) {
                    return ConstantJavaType.JAVA_UTIL_FUNCTION_BI_CONSUMER;
                }
                String returnType = TypeConversionUtils.getReturnDescriptor(returnInfo);
                boolean isOperator = paramTypes.get(0).equals(returnType) && paramTypes.get(1).equals(returnType);
                return switch (returnInfo.type()) {
                    case INT -> isOperator ? ConstantJavaType.JAVA_UTIL_FUNCTION_INT_BINARY_OPERATOR
                            : ConstantJavaType.JAVA_UTIL_FUNCTION_BI_FUNCTION;
                    case LONG -> isOperator ? ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_BINARY_OPERATOR
                            : ConstantJavaType.JAVA_UTIL_FUNCTION_BI_FUNCTION;
                    case DOUBLE -> isOperator ? ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_BINARY_OPERATOR
                            : ConstantJavaType.JAVA_UTIL_FUNCTION_BI_FUNCTION;
                    case BOOLEAN -> ConstantJavaType.JAVA_UTIL_FUNCTION_BI_PREDICATE;
                    default -> ConstantJavaType.JAVA_UTIL_FUNCTION_BI_FUNCTION;
                };
            }
        }
    }

    private String getSupplierInterface(ReturnTypeInfo returnInfo) {
        return switch (returnInfo.type()) {
            case INT -> ConstantJavaType.JAVA_UTIL_FUNCTION_INT_SUPPLIER;
            case LONG -> ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_SUPPLIER;
            case DOUBLE -> ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_SUPPLIER;
            case BOOLEAN -> ConstantJavaType.JAVA_UTIL_FUNCTION_BOOLEAN_SUPPLIER;
            default -> ConstantJavaType.JAVA_UTIL_FUNCTION_SUPPLIER;
        };
    }

    /**
     * Get parameter types from a target functional interface descriptor.
     * This enables parameter type inference from context.
     * Uses reflection to dynamically resolve the SAM method parameters.
     *
     * @param interfaceDescriptor the interface type descriptor (e.g., "Ljava/util/function/IntUnaryOperator;")
     * @return list of parameter type descriptors, or null if unknown interface
     */
    private List<String> getTargetInterfaceParamTypes(String interfaceDescriptor) {
        return compiler.getMemory().getScopedFunctionalInterfaceRegistry().getParamTypes(interfaceDescriptor);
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
            String methodName,
            String methodDescriptor,
            List<String> paramTypes,
            ReturnTypeInfo returnTypeInfo,
            boolean hasValue) {
    }
}
