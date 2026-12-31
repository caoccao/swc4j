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

package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCondExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.clazz.BridgeMethodProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ForwardingUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.ScopedFunctionalInterfaceRegistry;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

/**
 * Selects the functional interface of a function, and converts function values to other functional interfaces.
 * <p>
 * A function gets an interface of {@code java.util.function} if its types are the same. Otherwise, it gets a
 * generated interface with the exact types, which extends the most similar one, so that Java code can use the
 * function as well.
 */
public final class FunctionTypeResolver {
    private static final int ACC_PRIVATE_FINAL = 0x0012;
    private static final int ACC_PUBLIC_FINAL_SUPER_SYNTHETIC = 0x1031;
    private static final int ACC_PUBLIC_INTERFACE_ABSTRACT = 0x0601;
    private static final String FIELD_FUNCTION = "function";
    private static final String FIELD_INSTANCE = "INSTANCE";
    private static final String FUNCTION_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils";
    private static final String FUNCTION_VALUE = "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionValue";
    private static final String METHOD_ADAPT = JvmNameUtils.getInternalName("adapt");
    private static final String METHOD_CALL = "call";
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new function type resolver.
     *
     * @param compiler the compiler
     */
    public FunctionTypeResolver(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Get the interface of java.util.function that fits best.
     *
     * @return the internal name or null if there is none
     */
    private static String getJavaInterface(List<String> paramTypes, String returnType) {
        boolean isVoid = ConstantJavaType.ABBR_VOID.equals(returnType);
        if (paramTypes.size() > 2 || paramTypes.stream().anyMatch(TypeConversionUtils::isArrayDescriptor)) {
            return null;
        }
        if (paramTypes.isEmpty()) {
            return switch (returnType) {
                case ConstantJavaType.ABBR_VOID -> ConstantJavaType.JAVA_LANG_RUNNABLE;
                case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.JAVA_UTIL_FUNCTION_INT_SUPPLIER;
                case ConstantJavaType.ABBR_LONG -> ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_SUPPLIER;
                case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_SUPPLIER;
                case ConstantJavaType.ABBR_BOOLEAN -> ConstantJavaType.JAVA_UTIL_FUNCTION_BOOLEAN_SUPPLIER;
                default -> ConstantJavaType.JAVA_UTIL_FUNCTION_SUPPLIER;
            };
        }
        String paramType = paramTypes.get(0);
        boolean isOperator = paramType.equals(returnType);
        if (paramTypes.size() == 2) {
            if (isVoid) {
                return ConstantJavaType.JAVA_UTIL_FUNCTION_BI_CONSUMER;
            }
            return isOperator && paramTypes.get(1).equals(returnType) ? switch (returnType) {
                case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.JAVA_UTIL_FUNCTION_INT_BINARY_OPERATOR;
                case ConstantJavaType.ABBR_LONG -> ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_BINARY_OPERATOR;
                case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_BINARY_OPERATOR;
                case ConstantJavaType.ABBR_BOOLEAN -> ConstantJavaType.JAVA_UTIL_FUNCTION_BI_PREDICATE;
                default -> ConstantJavaType.JAVA_UTIL_FUNCTION_BI_FUNCTION;
            } : ConstantJavaType.ABBR_BOOLEAN.equals(returnType) ? ConstantJavaType.JAVA_UTIL_FUNCTION_BI_PREDICATE
                    : ConstantJavaType.JAVA_UTIL_FUNCTION_BI_FUNCTION;
        }
        boolean isBoolean = ConstantJavaType.ABBR_BOOLEAN.equals(returnType);
        return switch (paramType) {
            case ConstantJavaType.ABBR_INTEGER -> isVoid ? ConstantJavaType.JAVA_UTIL_FUNCTION_INT_CONSUMER
                    : isOperator ? ConstantJavaType.JAVA_UTIL_FUNCTION_INT_UNARY_OPERATOR
                    : isBoolean ? ConstantJavaType.JAVA_UTIL_FUNCTION_INT_PREDICATE
                    : ConstantJavaType.JAVA_UTIL_FUNCTION_INT_FUNCTION;
            case ConstantJavaType.ABBR_LONG -> isVoid ? ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_CONSUMER
                    : isOperator ? ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_UNARY_OPERATOR
                    : ConstantJavaType.JAVA_UTIL_FUNCTION_LONG_FUNCTION;
            case ConstantJavaType.ABBR_DOUBLE -> isVoid ? ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_CONSUMER
                    : isOperator ? ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_UNARY_OPERATOR
                    : ConstantJavaType.JAVA_UTIL_FUNCTION_DOUBLE_FUNCTION;
            default -> isVoid ? ConstantJavaType.JAVA_UTIL_FUNCTION_CONSUMER
                    : isBoolean ? ConstantJavaType.JAVA_UTIL_FUNCTION_PREDICATE
                    : ConstantJavaType.JAVA_UTIL_FUNCTION_FUNCTION;
        };
    }

    /**
     * Has a type a call signature of its own or of one of its parents.
     */
    private static boolean isCallable(JavaTypeInfo typeInfo) {
        return typeInfo.isFunction() || typeInfo.getParentTypeInfos().stream().anyMatch(FunctionTypeResolver::isCallable);
    }

    private static MethodInfo toMethodInfo(ScopedFunctionalInterfaceRegistry.SamMethodInfo samInfo) {
        return new MethodInfo(samInfo.methodName(), samInfo.methodDescriptor(), samInfo.returnType(),
                false, samInfo.isVarArgs(), true, MemberAccess.PUBLIC);
    }

    private void addClass(ClassWriter classWriter, ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        try {
            compiler.getMemory().addByteCode(classWriter.getClassName(), classWriter.toByteArray(), ast);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Failed to generate the class of a function: " + e.getMessage(), e);
        }
    }

    private void collectFunctionInterfaces(String internalName, Set<String> interfaces, Set<String> visited) {
        for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, internalName)) {
            if (visited.add(superType)) {
                if (isFunctionType("L" + superType + ";")) {
                    interfaces.add(superType);
                } else {
                    collectFunctionInterfaces(superType, interfaces, visited);
                }
            }
        }
    }

    private ClassWriter createClass(String className, String interfaceName, ClassWriter outerClassWriter) {
        ClassWriter classWriter = new ClassWriter(className, ConstantJavaType.JAVA_LANG_OBJECT);
        classWriter.setAccessFlags(ACC_PUBLIC_FINAL_SUPER_SYNTHETIC);
        classWriter.addInterface(interfaceName);
        classWriter.addInterface(FUNCTION_VALUE);
        classWriter.joinNest(outerClassWriter);
        JavaTypeInfo typeInfo = new JavaTypeInfo(className, "", className);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.setFunction(true);
        typeInfo.addParentTypeInfo(new JavaTypeInfo(interfaceName, "", interfaceName, JavaType.INTERFACE));
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(className, typeInfo);
        return classWriter;
    }

    /**
     * Find the function or the static method that an expression names without calling it.
     *
     * @param expr the expression
     * @return the reference or null if the expression is something else
     * @throws Swc4jByteCodeCompilerException if the class in the expression cannot be used
     */
    public FunctionReference findReference(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        String owner = null;
        String name = null;
        if (innerExpr instanceof Swc4jAstIdent ident) {
            name = ident.getSym();
            owner = compiler.getTypeResolver().getVariableType(name) == null
                    ? CallUtils.getFunctionOwner(compiler, name) : null;
        } else if (innerExpr instanceof Swc4jAstMemberExpr memberExpr) {
            name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
            owner = name == null ? null : ValueLocation.getClassReference(compiler, memberExpr.getObj());
            if (owner != null && ValueLocation.of(compiler, memberExpr) != null) {
                return null;
            }
        }
        if (owner == null) {
            return null;
        }
        List<MemberResolver.ResolvedMethod> methods = compiler.getMemberResolver().getMethods(owner, name).stream()
                .filter(method -> method.methodInfo().isStatic()).toList();
        if (methods.isEmpty()) {
            compiler.getMemberResolver().checkPendingMember(owner, name);
            return null;
        }
        return new FunctionReference(innerExpr, owner, name, methods);
    }

    /**
     * Find the overload that can be called with the parameters of a functional interface. Additional parameters of
     * the interface are ignored.
     */
    private MemberResolver.ResolvedMethod findReferencedMethod(
            FunctionReference reference, ScopedFunctionalInterfaceRegistry.SamMethodInfo samInfo)
            throws Swc4jByteCodeCompilerException {
        if (samInfo.isVarArgs()) {
            for (var candidate : reference.methods()) {
                var target = candidate.methodInfo();
                if (target.isDefaultOverload() || !target.isStatic()) {
                    continue;
                }
                if (acceptsRest(samInfo, target)) {
                    return candidate;
                }
            }
        }
        for (int count = samInfo.paramTypes().size(); count >= 0; count--) {
            List<String> paramTypes = samInfo.paramTypes().subList(0, count);
            MemberResolver.ResolvedMethod method = compiler.getMemberResolver().findMethod(
                    reference.expr(), reference.methods(), reference.name(),
                    paramTypes.stream().map(Argument::ofType).toList(), null);
            if (method != null && method.methodInfo().isStatic()
                    && (count == samInfo.paramTypes().size() || !method.methodInfo().isDefaultOverload())
                    && ForwardingUtils.isForwardable(compiler, paramTypes, samInfo.returnType(), method.methodInfo())) {
                var full = CallUtils.getFullMethod(compiler, method);
                return full.methodInfo().hasMaskedOverload() && !full.methodInfo().isVarArgs()
                        && full.methodInfo().signature().defaultParameters().stream().anyMatch(i ->
                        i < paramTypes.size() && !TypeConversionUtils.isPrimitiveType(paramTypes.get(i))) ? full : method;
            }
        }
        return null;
    }

    /**
     * Generate the method that creates an adapter, unless the value is null or implements the interface itself.
     */
    private void generateAdaptMethod(ClassWriter adapterWriter, ISwc4jAst ast, String fromType, String toType)
            throws Swc4jByteCodeCompilerException {
        var cp = adapterWriter.getConstantPool();
        int interfaceClass = cp.addClass(TypeConversionUtils.descriptorToInternalName(toType));
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        int nullBranch = code.getCurrentOffset();
        code.ifnull(0);
        code.aload(0);
        code.instanceof_(interfaceClass);
        int otherBranch = code.getCurrentOffset();
        code.ifeq(0);
        code.patchShort(nullBranch + 1, code.getCurrentOffset() - nullBranch);
        code.aload(0);
        code.checkcast(interfaceClass);
        code.areturn();
        code.patchShort(otherBranch + 1, code.getCurrentOffset() - otherBranch);
        code.newInstance(cp.addClass(adapterWriter.getClassName()));
        code.dup();
        code.aload(0);
        code.invokespecial(cp.addMethodRef(
                adapterWriter.getClassName(), ConstantJavaMethod.METHOD_INIT, "(" + fromType + ")V"));
        code.areturn();
        MethodGenerationUtils.addMethod(compiler, adapterWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC,
                METHOD_ADAPT, "(" + fromType + ")" + toType, ast, null);
    }

    /**
     * Convert a function value to another functional interface. The value is on the stack.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param valueType   the type descriptor of the value
     * @param toType      the type descriptor of the interface
     * @throws Swc4jByteCodeCompilerException if the adapter cannot be generated
     */
    public void generateAdaptation(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String valueType, String toType)
            throws Swc4jByteCodeCompilerException {
        String fromType = getFunctionInterface(valueType);
        String interfaceName = TypeConversionUtils.descriptorToInternalName(toType);
        String key = fromType + toType + getPackageName();
        String className = compiler.getMemory().getFunctionAdapterNames().get(key);
        String descriptor = "(" + fromType + ")" + toType;
        if (className == null) {
            className = compiler.getMemory().getUniqueClassName(getClassPrefix() + "$Adapter$");
            compiler.getMemory().getFunctionAdapterNames().put(key, className);
            ClassWriter adapterWriter = createClass(className, interfaceName, classWriter);
            adapterWriter.addField(ACC_PRIVATE_FINAL, FIELD_FUNCTION, fromType);
            MethodInfo target = toMethodInfo(getSamInfo(fromType));
            boolean isOmissionPossible = !getSamInfo(toType).paramTypes().stream()
                    .allMatch(TypeConversionUtils::isPrimitiveType);
            generateMethod(adapterWriter, ast, toMethodInfo(getSamInfo(toType)), target, adapterCode -> {
                adapterCode.aload(0);
                adapterCode.getfield(adapterWriter.getConstantPool().addFieldRef(
                        adapterWriter.getClassName(), FIELD_FUNCTION, fromType));
                if (isOmissionPossible) {
                    // The function decides about the arguments that the caller omits
                    adapterCode.dup();
                    ForwardingUtils.generateOmittedArguments(adapterCode, adapterWriter);
                    adapterCode.invokestatic(adapterWriter.getConstantPool().addMethodRef(
                            FUNCTION_API_UTILS, "omitArguments", "(Ljava/lang/Object;Ljava/util/BitSet;)V"));
                }
            }, (adapterCode, methodInfo) -> CallUtils.generateInterfaceCall(adapterCode, adapterWriter,
                    TypeConversionUtils.descriptorToInternalName(fromType),
                    methodInfo.methodName(), methodInfo.descriptor()));
            generateAdapterConstructor(adapterWriter, ast, fromType);
            generateIdentityMethods(adapterWriter, ast, adapterCode -> {
                adapterCode.aload(0);
                adapterCode.getfield(adapterWriter.getConstantPool().addFieldRef(
                        adapterWriter.getClassName(), FIELD_FUNCTION, fromType));
                adapterCode.invokestatic(adapterWriter.getConstantPool().addMethodRef(FUNCTION_API_UTILS, "getIdentity",
                        ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
            });
            generateAdaptMethod(adapterWriter, ast, fromType, toType);
            new BridgeMethodProcessor(compiler).generateOptionalMethods(adapterWriter, ast, interfaceName);
            addClass(adapterWriter, ast);
        }
        code.invokestatic(classWriter.getConstantPool().addMethodRef(className, METHOD_ADAPT, descriptor));
    }

    private void generateAdapterConstructor(ClassWriter adapterWriter, ISwc4jAst ast, String fromType)
            throws Swc4jByteCodeCompilerException {
        var cp = adapterWriter.getConstantPool();
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.invokespecial(cp.addMethodRef(
                ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        code.aload(0);
        code.aload(1);
        code.putfield(cp.addFieldRef(adapterWriter.getClassName(), FIELD_FUNCTION, fromType));
        code.returnVoid();
        MethodGenerationUtils.addMethod(compiler, adapterWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                ConstantJavaMethod.METHOD_INIT, "(" + fromType + ")V", ast, null);
    }

    /**
     * Generate the methods that make all values of the same function equal.
     */
    private void generateIdentityMethods(ClassWriter classWriter, ISwc4jAst ast, CodePart identity)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        CodeBuilder code = new CodeBuilder();
        identity.generate(code);
        code.areturn();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                "swc4j$getFunctionIdentity", ConstantJavaDescriptor.__LJAVA_LANG_OBJECT, ast, null);
        code = new CodeBuilder();
        code.aload(0);
        code.aload(1);
        code.invokestatic(cp.addMethodRef(FUNCTION_API_UTILS, "isSame", "(Ljava/lang/Object;Ljava/lang/Object;)Z"));
        code.ireturn();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                ConstantJavaMethod.METHOD_EQUALS, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z, ast, null);
        code = new CodeBuilder();
        identity.generate(code);
        code.invokevirtual(cp.addMethodRef(
                ConstantJavaType.JAVA_LANG_OBJECT, "hashCode", ConstantJavaDescriptor.__I));
        code.ireturn();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                "hashCode", ConstantJavaDescriptor.__I, ast, null);
    }

    private void generateInstanceField(ClassWriter classWriter, ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String type = "L" + classWriter.getClassName() + ";";
        classWriter.addField(MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC
                | MethodGenerationUtils.ACC_FINAL, FIELD_INSTANCE, type);
        CodeBuilder code = new CodeBuilder();
        code.newInstance(cp.addClass(classWriter.getClassName()));
        code.dup();
        code.invokespecial(cp.addMethodRef(
                classWriter.getClassName(), ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        code.putstatic(cp.addFieldRef(classWriter.getClassName(), FIELD_INSTANCE, type));
        code.returnVoid();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_STATIC,
                "<clinit>", ConstantJavaDescriptor.__V, ast, null);
    }

    /**
     * Generate a method that implements a method of an interface by calling another method.
     */
    private void generateMethod(
            ClassWriter classWriter,
            ISwc4jAst ast,
            MethodInfo methodInfo,
            MethodInfo target,
            CodePart receiver,
            CallPart call) throws Swc4jByteCodeCompilerException {
        compiler.getMemory().pushCompilationContext(false);
        try {
            CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
            receiver.generate(code);
            ForwardingUtils.generateCall(compiler, code, classWriter, ast, methodInfo, target,
                    calledMethod -> call.generate(code, calledMethod));
            MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                    methodInfo.methodName(), methodInfo.descriptor(), ast, null);
        } finally {
            compiler.getMemory().popCompilationContext();
        }
    }

    /**
     * Create a function value that calls a function or a static method.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param reference   the function
     * @param targetType  the expected type descriptor or null
     * @throws Swc4jByteCodeCompilerException if no overload fits
     */
    public void generateReference(
            CodeBuilder code, ClassWriter classWriter, FunctionReference reference, String targetType)
            throws Swc4jByteCodeCompilerException {
        String type = getSamInfo(targetType) == null ? getReferenceType(reference).type() : targetType;
        ScopedFunctionalInterfaceRegistry.SamMethodInfo samInfo = getSamInfo(type);
        MemberResolver.ResolvedMethod method = findReferencedMethod(reference, samInfo);
        if (method == null) {
            throw getException(reference.expr(), "No overload of " + reference.name() + " can be used as "
                    + TypeConversionUtils.descriptorToTypeName(type));
        }
        MethodInfo methodInfo = method.methodInfo();
        String key = method.owner() + "." + methodInfo.methodName() + methodInfo.descriptor() + type
                + (methodInfo.access() == MemberAccess.PUBLIC ? getPackageName() : getClassPrefix());
        String className = compiler.getMemory().getFunctionAdapterNames().get(key);
        if (className == null) {
            className = compiler.getMemory().getUniqueClassName(getClassPrefix() + "$Reference$");
            compiler.getMemory().getFunctionAdapterNames().put(key, className);
            ClassWriter referenceWriter = createClass(
                    className, TypeConversionUtils.descriptorToInternalName(type), classWriter);
            generateMethod(referenceWriter, reference.expr(), toMethodInfo(samInfo), methodInfo, referenceCode -> {
            }, (referenceCode, calledMethod) -> CallUtils.generateInvocation(
                    compiler, referenceCode, referenceWriter, reference.expr(),
                    new MemberResolver.ResolvedMethod(method.owner(), calledMethod, method.isInterface())));
            CodeBuilder constructorCode = new CodeBuilder();
            constructorCode.aload(0);
            constructorCode.invokespecial(referenceWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
            constructorCode.returnVoid();
            MethodGenerationUtils.addMethod(compiler, referenceWriter, constructorCode, MethodGenerationUtils.ACC_PUBLIC,
                    ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V, reference.expr(), null);
            String identity = method.owner() + "." + methodInfo.methodName();
            generateIdentityMethods(referenceWriter, reference.expr(),
                    referenceCode -> referenceCode.ldc(referenceWriter.getConstantPool().addString(identity)));
            generateInstanceField(referenceWriter, reference.expr());
            new BridgeMethodProcessor(compiler).generateOptionalMethods(
                    referenceWriter, reference.expr(), TypeConversionUtils.descriptorToInternalName(type));
            addClass(referenceWriter, reference.expr());
        }
        // A function is one object, so every use of its name has the same value
        code.getstatic(classWriter.getConstantPool().addFieldRef(className, FIELD_INSTANCE, "L" + className + ";"));
    }

    private String getClassPrefix() {
        String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        return currentClass == null ? "" : currentClass;
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the functional interface of a function type, or the only functional interface that a class implements.
     */
    private String getFunctionInterface(String type) {
        if (!TypeConversionUtils.isObjectDescriptor(type) || getSamInfo(type) != null) {
            return type;
        }
        Set<String> interfaces = new LinkedHashSet<>();
        collectFunctionInterfaces(TypeConversionUtils.descriptorToInternalName(type), interfaces, new HashSet<>());
        return interfaces.size() == 1 ? "L" + interfaces.iterator().next() + ";" : type;
    }

    /**
     * Get the type of a function with the signature of a method.
     *
     * @param methodInfo the method
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType getFunctionType(MethodInfo methodInfo) throws Swc4jByteCodeCompilerException {
        return getFunctionType(methodInfo, -1);
    }

    private GenericTypeInfo.ElementType getFunctionType(MethodInfo methodInfo, int required) throws Swc4jByteCodeCompilerException {
        List<String> types = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<GenericTypeInfo.ElementType> paramTypes = new ArrayList<>();
        for (int i = 0; i < types.size(); i++) {
            paramTypes.add(new GenericTypeInfo.ElementType(
                    types.get(i), methodInfo.signature().getParameterTypeInfo(i)));
        }
        return new GenericTypeInfo.ElementType(
                getInterfaceDescriptor(types, methodInfo.returnType(), methodInfo.isVarArgs(), required),
                GenericTypeInfo.ofFunction(paramTypes, methodInfo.getReturnElementType()).withRequiredParameterCount(required));
    }

    /**
     * Get the types of the parameters and of the result of a function type.
     *
     * @param functionType the function type or an interface with one abstract method
     * @return the information or null if only the descriptors are known
     */
    public GenericTypeInfo getFunctionTypeInfo(GenericTypeInfo.ElementType functionType) {
        if (functionType.isKind(GenericTypeInfo.Kind.FUNCTION)) {
            return functionType.genericTypeInfo();
        }
        ScopedFunctionalInterfaceRegistry.SamMethodInfo samInfo = getSamInfo(functionType.type());
        if (samInfo == null) {
            return null;
        }
        String internalName = TypeConversionUtils.descriptorToInternalName(functionType.type());
        List<MemberResolver.ResolvedMethod> methods = new ArrayList<>(
                compiler.getMemberResolver().getMethodsByJvmName(internalName, samInfo.methodName()));
        if (methods.isEmpty()) {
            // A functional interface of Java
            methods.addAll(compiler.getMemberResolver().getMethods(internalName, samInfo.methodName()));
        }
        for (MemberResolver.ResolvedMethod method : methods) {
            MethodInfo methodInfo = method.methodInfo();
            if (methodInfo.isAbstract() && methodInfo.descriptor().equals(samInfo.methodDescriptor())) {
                List<GenericTypeInfo.ElementType> paramTypes = new ArrayList<>();
                for (int i = 0; i < samInfo.paramTypes().size(); i++) {
                    paramTypes.add(new GenericTypeInfo.ElementType(
                            samInfo.paramTypes().get(i), methodInfo.signature().getParameterTypeInfo(i)));
                }
                return GenericTypeInfo.ofFunction(paramTypes, methodInfo.getReturnElementType())
                        .substitute(compiler.getMemberResolver().getTypeArguments(functionType, method.owner()));
            }
        }
        return null;
    }

    /**
     * Get the functional interface with the given types.
     *
     * @param paramTypes the parameter type descriptors
     * @param returnType the return type descriptor
     * @param isVarArgs  true if the last parameter is a rest parameter
     * @return the type descriptor of the interface
     * @throws Swc4jByteCodeCompilerException if the interface cannot be generated
     */
    public String getInterfaceDescriptor(List<String> paramTypes, String returnType, boolean isVarArgs)
            throws Swc4jByteCodeCompilerException {
        return getInterfaceDescriptor(paramTypes, returnType, isVarArgs, paramTypes.size());
    }

    /** Keep optional and required parameters distinct even when their JVM descriptors coincide. */
    public String getInterfaceDescriptor(List<String> paramTypes, String returnType, boolean isVarArgs, int required)
            throws Swc4jByteCodeCompilerException {
        boolean optional = required >= 0 && required < paramTypes.size() - (isVarArgs ? 1 : 0);
        var registry = compiler.getMemory().getScopedFunctionalInterfaceRegistry();
        String methodDescriptor = "(" + String.join("", paramTypes) + ")" + returnType;
        String javaInterface = getJavaInterface(paramTypes, returnType);
        if (!optional && javaInterface != null
                && registry.getSamMethodInfo(javaInterface).methodDescriptor().equals(methodDescriptor)) {
            return "L" + javaInterface + ";";
        }
        var interfaceNames = compiler.getMemory().getFunctionInterfaceNames();
        String key = methodDescriptor + (isVarArgs ? "..." : "") + (optional ? "?" + required : "");
        String interfaceName = interfaceNames.get(key);
        if (interfaceName == null) {
            String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
            interfaceName = compiler.getMemory().getUniqueClassName(
                    currentClass == null ? "$Fn$" : currentClass + "/$Fn$");
            interfaceNames.put(key, interfaceName);
            JavaTypeInfo typeInfo = new JavaTypeInfo(interfaceName, "", interfaceName, JavaType.INTERFACE);
            typeInfo.setDeclaredInTypeScript(true);
            typeInfo.setFunction(true);
            MethodInfo methodInfo = new MethodInfo(
                    METHOD_CALL, methodDescriptor, returnType, false, isVarArgs, true, MemberAccess.PUBLIC);
            typeInfo.addMethod(METHOD_CALL, methodInfo);
            ClassWriter interfaceWriter = new ClassWriter(interfaceName, ConstantJavaType.JAVA_LANG_OBJECT);
            interfaceWriter.setAccessFlags(ACC_PUBLIC_INTERFACE_ABSTRACT);
            interfaceWriter.addAbstractMethod(MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_ABSTRACT
                    | (isVarArgs ? MethodGenerationUtils.ACC_VARARGS : 0), METHOD_CALL, methodDescriptor);
            if (javaInterface != null) {
                typeInfo.addParentTypeInfo(new JavaTypeInfo(javaInterface, "", javaInterface, JavaType.INTERFACE));
                interfaceWriter.addInterface(javaInterface);
            }
            compiler.getMemory().getScopedJavaTypeRegistry().registerClass(interfaceName, typeInfo);
            registry.register(interfaceName, METHOD_CALL, paramTypes, returnType, isVarArgs, optional ? required : paramTypes.size());
            if (javaInterface != null) {
                String name = interfaceName;
                generateMethod(interfaceWriter, null, toMethodInfo(registry.getSamMethodInfo(javaInterface)), methodInfo,
                        code -> code.aload(0),
                        (code, calledMethod) -> CallUtils.generateInterfaceCall(
                                code, interfaceWriter, name, METHOD_CALL, methodDescriptor));
            }
            addClass(interfaceWriter, null);
        }
        return "L" + interfaceName + ";";
    }

    private String getPackageName() {
        String classPrefix = getClassPrefix();
        return classPrefix.substring(0, Math.max(0, classPrefix.lastIndexOf('/')));
    }

    /**
     * Get the number of parameters of a function literal or a function that an expression names.
     *
     * @param expr the expression
     * @return the number of parameters
     * @throws Swc4jByteCodeCompilerException if the function cannot be resolved
     */
    public int getParameterCount(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            return arrowExpr.getParams().size();
        }
        if (expr instanceof Swc4jAstFnExpr fnExpr) {
            return fnExpr.getFunction().getParams().size();
        }
        if (expr instanceof Swc4jAstCondExpr condition) {
            return Math.max(getParameterCount(AstUtils.stripParentheses(condition.getCons())),
                    getParameterCount(AstUtils.stripParentheses(condition.getAlt())));
        }
        return findReference(expr).methods().stream().filter(method -> !method.methodInfo().isDefaultOverload())
                .mapToInt(method -> ScoreUtils
                        .parseParameterDescriptors(method.methodInfo().descriptor()).size()).max().orElse(0);
    }

    /**
     * Get the type of a reference if the target type is not known.
     *
     * @param reference the reference
     * @return the type
     * @throws Swc4jByteCodeCompilerException if the name has several overloads
     */
    public GenericTypeInfo.ElementType getReferenceType(FunctionReference reference)
            throws Swc4jByteCodeCompilerException {
        List<MethodInfo> methodInfos = reference.methods().stream().map(MemberResolver.ResolvedMethod::methodInfo)
                .filter(methodInfo -> !methodInfo.isDefaultOverload()).toList();
        if (methodInfos.size() != 1) {
            throw getException(reference.expr(), "The type of " + reference.name()
                    + " is ambiguous, because it has several overloads. Add a type annotation");
        }
        MethodInfo methodInfo = methodInfos.get(0);
        List<String> types = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        int requiredCount = reference.methods().stream().map(MemberResolver.ResolvedMethod::methodInfo)
                .filter(otherMethodInfo -> methodInfo.descriptor().equals(otherMethodInfo.signature().fullDescriptor()))
                .mapToInt(otherMethodInfo -> ScoreUtils.parseParameterDescriptors(otherMethodInfo.descriptor()).size())
                .min().orElse(types.size());
        requiredCount = Math.min(requiredCount, types.size() - (methodInfo.isVarArgs() ? 1 : 0));
        for (int index : methodInfo.signature().defaultParameters()) {
            // An omitted argument has to be distinguishable from every value
            types.set(index, TypeConversionUtils.getWrapperType(types.get(index)));
        }
        return getFunctionType(methodInfo.withDescriptor(
                "(" + String.join("", types) + ")" + methodInfo.returnType()), requiredCount);
    }

    /**
     * Check an annotated callback parameter against the argument supplied at the call site.
     *
     * @param ast the callback or the annotated parameter
     * @param value the value type supplied by the caller
     * @param parameter the declared parameter including its nested types
     * @throws Swc4jByteCodeCompilerException if the conversion would narrow or reject the argument
     */
    public void checkCallbackParameter(ISwc4jAst ast, GenericTypeInfo.ElementType value, GenericTypeInfo.ElementType parameter)
            throws Swc4jByteCodeCompilerException {
        String source = value.type();
        String target = parameter.type();
        var adapter = compiler.getInterfaceAdapterResolver();
        if (adapter.narrowsNumber(value, parameter)) {
            if (source.equals(target)) {
                throw getException(ast, "The callback parameter narrows a numeric type inside "
                        + TypeConversionUtils.descriptorToTypeName(target));
            }
            throw getException(ast, "The callback parameter of type " + TypeConversionUtils.descriptorToTypeName(target)
                    + " cannot accept " + TypeConversionUtils.descriptorToTypeName(source));
        }
        if (parameter.isKind(GenericTypeInfo.Kind.RECORD)
                && LiteralTypeUtils.isFittingType(compiler, value, parameter)) {
            return;
        }
        if (source != null && ClassHierarchyUtils.isAssignable(compiler, source, ConstantJavaType.LJAVA_UTIL_MAP)
                && adapter.isAdaptable(source, target) && adapter.findMissingMember(value.genericTypeInfo(), target) == null) {
            return;
        }
        if (source != null && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(source)
                && !ConstantJavaType.LJAVA_LANG_NUMBER.equals(source)
                && !compiler.getMemberResolver().isConvertible(source, target)
                && !compiler.getMemberResolver().isNumericWidening(source, target)
                && !compiler.getInterfaceAdapterResolver().isStructurallyConvertible(source, target)) {
            throw getException(ast, "The callback parameter of type " + TypeConversionUtils.descriptorToTypeName(target)
                    + " cannot accept " + TypeConversionUtils.descriptorToTypeName(source));
        }
    }

    private ScopedFunctionalInterfaceRegistry.SamMethodInfo getSamInfo(String type) {
        return !TypeConversionUtils.isObjectDescriptor(type) ? null
                : compiler.getMemory().getScopedFunctionalInterfaceRegistry()
                .getSamMethodInfo(TypeConversionUtils.descriptorToInternalName(type));
    }

    /**
     * Can a value of a function type be converted to another function type. An instance of a class that implements one
     * functional interface can be used as a function, too.
     *
     * @param fromType the type of the value
     * @param toType   the functional interface
     * @return true : yes, false : no
     */
    public boolean isAdaptable(String fromType, String toType) {
        var toInfo = getSamInfo(toType);
        var fromInfo = toInfo == null ? null : getSamInfo(getFunctionInterface(fromType));
        return fromInfo != null && !ClassHierarchyUtils.isAssignable(compiler, fromType, toType)
                && (toInfo.isVarArgs() && acceptsRest(toInfo, toMethodInfo(fromInfo))
                || ForwardingUtils.isForwardable(compiler, toInfo.paramTypes(), toInfo.returnType(), toMethodInfo(fromInfo))
                || canOmitTrailingParameters(fromInfo, toInfo));
    }

    private boolean canOmitTrailingParameters(ScopedFunctionalInterfaceRegistry.SamMethodInfo from,
                                              ScopedFunctionalInterfaceRegistry.SamMethodInfo to) {
        int count = to.paramTypes().size();
        if (from.required() < 0 || count < from.required() || count >= from.paramTypes().size() || from.isVarArgs()) {
            return false;
        }
        var omitted = from.paramTypes().subList(count, from.paramTypes().size());
        var parameters = new ArrayList<>(to.paramTypes());
        parameters.addAll(omitted);
        return omitted.stream().noneMatch(TypeConversionUtils::isPrimitiveType)
                && ForwardingUtils.isForwardable(compiler, parameters, to.returnType(), toMethodInfo(from));
    }

    /** Test the same expanded argument sequence that the forwarding method will unpack. */
    private boolean acceptsRest(ScopedFunctionalInterfaceRegistry.SamMethodInfo sam, MethodInfo target) {
        int fixed = sam.paramTypes().size() - 1;
        String element = TypeConversionUtils.getArrayElementType(sam.paramTypes().get(fixed));
        List<String> expanded = new ArrayList<>(sam.paramTypes().subList(0, fixed));
        int count = ScoreUtils.parseParameterDescriptors(target.descriptor()).size();
        while (expanded.size() < count || target.isVarArgs() && expanded.size() == fixed) {
            expanded.add(element);
        }
        return ForwardingUtils.isForwardable(compiler, expanded, sam.returnType(), target);
    }

    /**
     * Check if two types are functional interfaces, of which none is a subtype of the other.
     *
     * @param fromType the first type descriptor
     * @param toType   the second type descriptor
     * @return true if no function can be converted by a cast
     */
    public boolean isDifferentFunction(String fromType, String toType) {
        return getSamInfo(fromType) != null && getSamInfo(toType) != null
                && !ClassHierarchyUtils.isAssignable(compiler, fromType, toType)
                && !ClassHierarchyUtils.isAssignable(compiler, toType, fromType);
    }

    /**
     * Check if a function literal or a function that an expression names can get a functional interface as its type.
     *
     * @param expr          the expression
     * @param interfaceType the type descriptor of the interface
     * @return true if the function can be converted
     * @throws Swc4jByteCodeCompilerException if the function cannot be resolved
     */
    public boolean isFunctionConvertible(ISwc4jAstExpr expr, String interfaceType)
            throws Swc4jByteCodeCompilerException {
        FunctionReference reference = findReference(expr);
        return reference == null || findReferencedMethod(reference, getSamInfo(interfaceType)) != null;
    }

    /**
     * Is a type a function type, which is an interface with one abstract method that was declared for functions.
     *
     * @param type the type descriptor
     * @return true : yes, false : no
     */
    public boolean isFunctionType(String type) {
        if (getSamInfo(type) == null) {
            return false;
        }
        String internalName = TypeConversionUtils.descriptorToInternalName(type);
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            return true;
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.'));
        return clazz != null && clazz.isAnnotationPresent(FunctionalInterface.class);
    }

    /**
     * Is a type the type of a function that can only be called. An interface of the program can also be the type of an
     * object with one method.
     *
     * @param type the type descriptor
     * @return true : yes, false : no
     */
    public boolean isPureFunctionType(String type) {
        JavaTypeInfo typeInfo = !TypeConversionUtils.isObjectDescriptor(type) ? null
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(type));
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() ? isCallable(typeInfo) : isFunctionType(type);
    }

    @FunctionalInterface
    private interface CallPart {
        void generate(CodeBuilder code, MethodInfo methodInfo) throws Swc4jByteCodeCompilerException;
    }

    @FunctionalInterface
    private interface CodePart {
        void generate(CodeBuilder code) throws Swc4jByteCodeCompilerException;
    }

    /**
     * A function or a static method that an expression names without calling it.
     *
     * @param expr    the expression
     * @param owner   the internal name of the class that has the method
     * @param name    the name of the function
     * @param methods the overloads
     */
    public record FunctionReference(
            ISwc4jAstExpr expr, String owner, String name, List<MemberResolver.ResolvedMethod> methods) {
    }
}
