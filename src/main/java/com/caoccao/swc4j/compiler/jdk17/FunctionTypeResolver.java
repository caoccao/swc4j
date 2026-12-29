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
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ForwardingUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.ScopedFunctionalInterfaceRegistry;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.List;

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
    private static final String METHOD_ADAPT = "adapt";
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

    private ClassWriter createClass(String className, String interfaceName, ClassWriter outerClassWriter) {
        ClassWriter classWriter = new ClassWriter(className, ConstantJavaType.JAVA_LANG_OBJECT);
        classWriter.setAccessFlags(ACC_PUBLIC_FINAL_SUPER_SYNTHETIC);
        classWriter.addInterface(interfaceName);
        classWriter.joinNest(outerClassWriter);
        JavaTypeInfo typeInfo = new JavaTypeInfo(className, "", className);
        typeInfo.setDeclaredInTypeScript(true);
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
        return methods.isEmpty() ? null : new FunctionReference(innerExpr, owner, name, methods);
    }

    /**
     * Find the overload that can be called with the parameters of a functional interface. Additional parameters of
     * the interface are ignored.
     */
    private MemberResolver.ResolvedMethod findReferencedMethod(
            FunctionReference reference, ScopedFunctionalInterfaceRegistry.SamMethodInfo samInfo)
            throws Swc4jByteCodeCompilerException {
        for (int count = samInfo.paramTypes().size(); count >= 0; count--) {
            List<String> paramTypes = samInfo.paramTypes().subList(0, count);
            MemberResolver.ResolvedMethod method = compiler.getMemberResolver().findMethod(
                    reference.expr(), reference.owner(), reference.name(),
                    paramTypes.stream().map(Argument::ofType).toList(), null);
            if (method != null && method.methodInfo().isStatic() && ForwardingUtils.isForwardable(
                    compiler, paramTypes, samInfo.returnType(), method.methodInfo())) {
                return method;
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
     * @param fromType    the type descriptor of the value
     * @param toType      the type descriptor of the interface
     * @throws Swc4jByteCodeCompilerException if the adapter cannot be generated
     */
    public void generateAdaptation(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String fromType, String toType)
            throws Swc4jByteCodeCompilerException {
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
            generateMethod(adapterWriter, ast, toMethodInfo(getSamInfo(toType)), target, adapterCode -> {
                adapterCode.aload(0);
                adapterCode.getfield(adapterWriter.getConstantPool().addFieldRef(
                        adapterWriter.getClassName(), FIELD_FUNCTION, fromType));
            }, adapterCode -> CallUtils.generateInterfaceCall(adapterCode, adapterWriter,
                    TypeConversionUtils.descriptorToInternalName(fromType), target.methodName(), target.descriptor()));
            generateAdapterConstructor(adapterWriter, ast, fromType);
            generateAdaptMethod(adapterWriter, ast, fromType, toType);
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
     * Generate a method that implements a method of an interface by calling another method.
     */
    private void generateMethod(
            ClassWriter classWriter,
            ISwc4jAst ast,
            MethodInfo methodInfo,
            MethodInfo target,
            CodePart receiver,
            CodePart call) throws Swc4jByteCodeCompilerException {
        compiler.getMemory().pushCompilationContext(false);
        try {
            CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
            receiver.generate(code);
            ForwardingUtils.generateArguments(compiler, code, classWriter, ast,
                    ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()), target);
            call.generate(code);
            ForwardingUtils.generateReturn(
                    compiler, code, classWriter, ast, target.returnType(), methodInfo.returnType());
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
        String type = getSamInfo(targetType) == null ? getReferenceType(reference) : targetType;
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
            }, referenceCode -> CallUtils.generateInvocation(
                    compiler, referenceCode, referenceWriter, reference.expr(), method));
            CodeBuilder constructorCode = new CodeBuilder();
            constructorCode.aload(0);
            constructorCode.invokespecial(referenceWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
            constructorCode.returnVoid();
            MethodGenerationUtils.addMethod(compiler, referenceWriter, constructorCode, MethodGenerationUtils.ACC_PUBLIC,
                    ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V, reference.expr(), null);
            addClass(referenceWriter, reference.expr());
        }
        code.newInstance(classWriter.getConstantPool().addClass(className));
        code.dup();
        code.invokespecial(classWriter.getConstantPool().addMethodRef(
                className, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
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
        var registry = compiler.getMemory().getScopedFunctionalInterfaceRegistry();
        String methodDescriptor = "(" + String.join("", paramTypes) + ")" + returnType;
        String javaInterface = getJavaInterface(paramTypes, returnType);
        if (javaInterface != null
                && registry.getSamMethodInfo(javaInterface).methodDescriptor().equals(methodDescriptor)) {
            return "L" + javaInterface + ";";
        }
        var interfaceNames = compiler.getMemory().getFunctionInterfaceNames();
        String key = methodDescriptor + (isVarArgs ? "..." : "");
        String interfaceName = interfaceNames.get(key);
        if (interfaceName == null) {
            String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
            interfaceName = compiler.getMemory().getUniqueClassName(
                    currentClass == null ? "$Fn$" : currentClass + "/$Fn$");
            interfaceNames.put(key, interfaceName);
            JavaTypeInfo typeInfo = new JavaTypeInfo(interfaceName, "", interfaceName, JavaType.INTERFACE);
            typeInfo.setDeclaredInTypeScript(true);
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
            registry.register(interfaceName, METHOD_CALL, paramTypes, returnType, isVarArgs);
            if (javaInterface != null) {
                String name = interfaceName;
                generateMethod(interfaceWriter, null, toMethodInfo(registry.getSamMethodInfo(javaInterface)), methodInfo,
                        code -> code.aload(0),
                        code -> CallUtils.generateInterfaceCall(code, interfaceWriter, name, METHOD_CALL, methodDescriptor));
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
        return findReference(expr).methods().stream().filter(method -> !method.methodInfo().isDefaultOverload())
                .mapToInt(method -> ScoreUtils
                        .parseParameterDescriptors(method.methodInfo().descriptor()).size()).max().orElse(0);
    }

    /**
     * Get the functional interface with the types of the only overload of a function.
     *
     * @param reference the function
     * @return the type descriptor of the interface
     * @throws Swc4jByteCodeCompilerException if the function has several overloads
     */
    public String getReferenceType(FunctionReference reference) throws Swc4jByteCodeCompilerException {
        List<MethodInfo> methodInfos = reference.methods().stream().map(MemberResolver.ResolvedMethod::methodInfo)
                .filter(methodInfo -> !methodInfo.isDefaultOverload()).toList();
        if (methodInfos.size() != 1) {
            throw getException(reference.expr(), "The type of " + reference.name()
                    + " is ambiguous, because it has several overloads. Add a type annotation");
        }
        MethodInfo methodInfo = methodInfos.get(0);
        return getInterfaceDescriptor(
                ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()),
                methodInfo.returnType(), methodInfo.isVarArgs());
    }

    private ScopedFunctionalInterfaceRegistry.SamMethodInfo getSamInfo(String type) {
        return !TypeConversionUtils.isObjectDescriptor(type) ? null
                : compiler.getMemory().getScopedFunctionalInterfaceRegistry()
                .getSamMethodInfo(TypeConversionUtils.descriptorToInternalName(type));
    }

    /**
     * Check if a function value has to be adapted to another functional interface, and if this is possible.
     *
     * @param fromType the type descriptor of the value
     * @param toType   the type descriptor of the interface
     * @return true if both are functional interfaces with compatible types, but not subtypes of each other
     */
    public boolean isAdaptable(String fromType, String toType) {
        var fromInfo = getSamInfo(fromType);
        var toInfo = fromInfo == null ? null : getSamInfo(toType);
        return toInfo != null && !ClassHierarchyUtils.isAssignable(compiler, fromType, toType)
                && ForwardingUtils.isForwardable(
                compiler, toInfo.paramTypes(), toInfo.returnType(), toMethodInfo(fromInfo));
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
