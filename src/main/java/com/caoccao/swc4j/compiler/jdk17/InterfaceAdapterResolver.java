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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.*;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ForwardingUtils;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.*;

/**
 * Uses an object as an interface that its class does not implement.
 * <p>
 * An object fits an interface in TypeScript if it has the members of the interface. The JVM needs a class that implements
 * the interface, so the compiler generates an adapter that reads and calls the members of the object at runtime.
 */
public final class InterfaceAdapterResolver {
    private static final int ACC_PRIVATE_FINAL = 0x0012;
    private static final int ACC_PUBLIC_FINAL_SUPER_SYNTHETIC = 0x1031;
    private static final String ADAPTED_VALUE = "com/caoccao/swc4j/compiler/jdk17/ast/utils/AdaptedValue";
    private static final String FIELD_OBJECT = "object";
    private static final String FUNCTION_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils";
    private static final String METHOD_ADAPT = JvmNameUtils.getInternalName("adapt");
    private static final String OBJECT_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils";
    /**
     * The pairs of types that are being compared. Two types that refer to themselves fit if their other members do.
     */
    private final Set<List<String>> comparedTypes = new HashSet<>();
    private final ByteCodeCompiler compiler;
    private List<PendingAdapter> pendingAdapters;

    /**
     * Instantiates a new interface adapter resolver.
     *
     * @param compiler the compiler
     */
    public InterfaceAdapterResolver(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /** Inference can request an adapter before its interface has any members. */
    void beginCollection() {
        pendingAdapters = new ArrayList<>();
    }

    /** Emit each requested adapter once all its inherited signatures are available. */
    void endCollection(boolean complete) throws Swc4jByteCodeCompilerException {
        List<PendingAdapter> adapters = pendingAdapters;
        pendingAdapters = null;
        if (complete) {
            for (PendingAdapter adapter : adapters) {
                generateClass(adapter.name, adapter.writer, adapter.ast, adapter.type);
            }
        }
    }

    /**
     * Collect the methods of a Java interface that an implementation has to have.
     */
    private void collectJavaMembers(String internalName, Map<String, Member> members) {
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.'));
        for (Method method : clazz == null ? new Method[0] : clazz.getMethods()) {
            if (Modifier.isAbstract(method.getModifiers()) && !FunctionApiUtils.isObjectMethod(method)) {
                MethodInfo methodInfo = MemberResolver.toMethodInfo(method);
                members.putIfAbsent(methodInfo.methodName() + methodInfo.descriptor(),
                        new Member(method.getName(), methodInfo, false, false, internalName));
            }
        }
    }

    private void collectMembers(String internalName, Map<String, Member> members, Set<String> visitedTypes) {
        JavaTypeInfo typeInfo = getDeclaredType("L" + internalName + ";");
        if (typeInfo == null || !visitedTypes.add(internalName)) {
            return;
        }
        Map<MethodInfo, String> accessors = new IdentityHashMap<>();
        typeInfo.getProperties().forEach((name, propertyInfo) -> {
            for (MethodInfo methodInfo : Arrays.asList(propertyInfo.getter(), propertyInfo.setter())) {
                if (methodInfo != null) {
                    accessors.put(methodInfo, name);
                }
            }
        });
        typeInfo.getMethods().forEach((name, methodInfos) -> methodInfos.stream().filter(MethodInfo::isAbstract).forEach(
                methodInfo -> members.putIfAbsent(methodInfo.methodName() + methodInfo.descriptor(), new Member(
                        accessors.getOrDefault(methodInfo, name), methodInfo, accessors.containsKey(methodInfo),
                        typeInfo.isOptionalMethod(methodInfo)))));
        // An overload for omitted arguments is not the full method with null
        typeInfo.getMethods().forEach((name, methodInfos) -> methodInfos.stream().filter(MethodInfo::isDefaultOverload)
                .forEach(methodInfo -> members.putIfAbsent(methodInfo.methodName() + methodInfo.descriptor(),
                        new Member(name, methodInfo, false, true))));
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            if (parentTypeInfo.isDeclaredInTypeScript()) {
                collectMembers(parentTypeInfo.getInternalName(), members, visitedTypes);
            } else {
                collectJavaMembers(parentTypeInfo.getInternalName(), members);
            }
        }
    }

    /**
     * Find a member of an interface that a class does not have, so that its instances do not fit the interface.
     *
     * @param fromType the class
     * @param toType   the interface
     * @return the name of the member or null if the instances fit
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String findMissingMember(String fromType, String toType) throws Swc4jByteCodeCompilerException {
        return findMissingMember(fromType, toType, new HashSet<>());
    }

    private String findMissingMember(String fromType, String toType, Set<List<String>> visitedTypes)
            throws Swc4jByteCodeCompilerException {
        if (!visitedTypes.add(List.of(fromType, toType)) || isLengthInterface(toType) && isWithLength(fromType)) {
            // Two types that refer to themselves fit if their other members do
            return null;
        }
        String owner = TypeConversionUtils.descriptorToInternalName(fromType);
        for (Member member : getMembers(toType).values()) {
            MethodInfo methodInfo = member.methodInfo;
            List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
            boolean isFound;
            if (JavaTypeInfo.INDEX_PROPERTY.equals(member.name)) {
                isFound = compiler.getMemberResolver().findIndexTypeInfo(owner) != null;
            } else if (member.isAccessor) {
                GenericTypeInfo.ElementType type = compiler.getTypeResolver()
                        .getMemberType(new GenericTypeInfo.ElementType(fromType, null), member.name);
                isFound = type != null && isFitting(type.type(), paramTypes.isEmpty()
                        ? methodInfo.returnType() : paramTypes.get(0), visitedTypes)
                        || type == null && (!paramTypes.isEmpty() || isMethodOfFunctionType(owner, member));
            } else {
                GenericTypeInfo.ElementType type = compiler.getTypeResolver().getMemberType(
                        new GenericTypeInfo.ElementType(fromType, null), member.name);
                isFound = type != null && isCallable(type, methodInfo);
                for (MemberResolver.ResolvedMethod candidate
                        : compiler.getMemberResolver().getMethods(owner, member.name)) {
                    isFound |= isFittingMethod(candidate.methodInfo(), methodInfo, visitedTypes)
                            && (member.javaOwner == null || fitsJavaContract(toType, member.javaOwner, methodInfo, candidate.methodInfo()));
                }
            }
            if (!isFound && (!member.isOptional || !member.isAccessor
                    && compiler.getTypeResolver().getMemberTypes(
                    new GenericTypeInfo.ElementType(fromType, null), true).containsKey(member.name))) {
                return member.name;
            }
        }
        return null;
    }

    /**
     * Find a member of an interface that an object literal without a declared type does not have.
     *
     * @param genericTypeInfo the type of the literal or null if it is not known
     * @param toType          the interface
     * @return the name of the member or null if all members are present or can be present
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String findMissingMember(GenericTypeInfo genericTypeInfo, String toType) throws Swc4jByteCodeCompilerException {
        Map<String, GenericTypeInfo.ElementType> types =
                genericTypeInfo == null ? null : genericTypeInfo.getComparedMembers();
        for (Member member : types == null ? List.<Member>of() : getMembers(toType).values()) {
            GenericTypeInfo.ElementType type = types.get(member.name);
            if (JavaTypeInfo.INDEX_PROPERTY.equals(member.name) || member.isOptional && type == null) {
                continue;
            }
            if (type == null || !isFitting(type, member)) {
                return member.name;
            }
        }
        return null;
    }

    /**
     * Find a member of an object whose known type does not fit the interface. A missing member is undefined.
     *
     * @param genericTypeInfo the type of the object or null if it is not known
     * @param toType          the interface
     * @return the name of the member or null if there is none
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String findUnfittingMember(GenericTypeInfo genericTypeInfo, String toType)
            throws Swc4jByteCodeCompilerException {
        Map<String, GenericTypeInfo.ElementType> types =
                genericTypeInfo == null ? null : genericTypeInfo.getComparedMembers();
        for (Member member : types == null ? List.<Member>of() : getMembers(toType).values()) {
            GenericTypeInfo.ElementType type = types.get(member.name);
            if (type != null && !JavaTypeInfo.INDEX_PROPERTY.equals(member.name) && !isFitting(type, member)) {
                return member.name;
            }
        }
        return null;
    }

    private void generateAdaptMethod(ClassWriter adapterWriter, ISwc4jAst ast, String toType)
            throws Swc4jByteCodeCompilerException {
        var cp = adapterWriter.getConstantPool();
        int interfaceClass = cp.addClass(TypeConversionUtils.descriptorToInternalName(toType));
        String className = adapterWriter.getClassName();
        CodeBuilder code = new CodeBuilder();
        List<Integer> castBranches = new ArrayList<>();
        code.aload(0);
        castBranches.add(code.getCurrentOffset());
        code.ifnull(0);
        code.aload(0);
        code.instanceof_(interfaceClass);
        castBranches.add(code.getCurrentOffset());
        code.ifne(0);
        code.aload(0);
        code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "unwrap",
                ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
        code.astore(0);
        code.aload(0);
        code.instanceof_(interfaceClass);
        castBranches.add(code.getCurrentOffset());
        code.ifne(0);
        if (!isObjectInterface(toType)) {
            code.aload(0);
            code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, isLengthInterface(toType) ? "hasLength" : "isAdaptable",
                    ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z));
            // The cast reports a value without members
            castBranches.add(code.getCurrentOffset());
            code.ifeq(0);
        }
        code.aload(0);
        code.ldc(interfaceClass);
        code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "checkMembers", "(Ljava/lang/Object;Ljava/lang/Class;)V"));
        code.newInstance(cp.addClass(className));
        code.dup();
        code.aload(0);
        code.invokespecial(cp.addMethodRef(className, ConstantJavaMethod.METHOD_INIT, "(Ljava/lang/Object;)V"));
        code.areturn();
        CodeGeneratorUtils.patchBranches(code, castBranches);
        code.aload(0);
        code.checkcast(interfaceClass);
        code.areturn();
        MethodGenerationUtils.addMethod(compiler, adapterWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC,
                METHOD_ADAPT, "(Ljava/lang/Object;)" + toType, ast, null);
    }

    /**
     * Convert the object on the stack to an interface. An object that implements the interface stays the same.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the expression for messages
     * @param toType      the interface
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateAdaptation(CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String toType)
            throws Swc4jByteCodeCompilerException {
        String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        String prefix = currentClass == null ? "" : currentClass;
        String key = "object " + toType + prefix.substring(0, Math.max(0, prefix.lastIndexOf('/')));
        String className = compiler.getMemory().getFunctionAdapterNames().get(key);
        if (className == null) {
            className = compiler.getMemory().getUniqueClassName(prefix + "$Adapter$");
            compiler.getMemory().getFunctionAdapterNames().put(key, className);
            if (pendingAdapters == null) {
                generateClass(className, classWriter, ast, toType);
            } else {
                pendingAdapters.add(new PendingAdapter(className, classWriter, ast, toType));
            }
        }
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                className, METHOD_ADAPT, "(Ljava/lang/Object;)" + toType));
    }

    private void generateClass(String className, ClassWriter outerClassWriter, ISwc4jAst ast, String toType)
            throws Swc4jByteCodeCompilerException {
        String interfaceName = TypeConversionUtils.descriptorToInternalName(toType);
        ClassWriter adapterWriter = new ClassWriter(className, ConstantJavaType.JAVA_LANG_OBJECT);
        adapterWriter.setAccessFlags(ACC_PUBLIC_FINAL_SUPER_SYNTHETIC);
        adapterWriter.addInterface(interfaceName);
        adapterWriter.addInterface(ADAPTED_VALUE);
        adapterWriter.joinNest(outerClassWriter);
        adapterWriter.addField(ACC_PRIVATE_FINAL, FIELD_OBJECT, ConstantJavaType.LJAVA_LANG_OBJECT);
        JavaTypeInfo typeInfo = new JavaTypeInfo(className, "", className);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.addParentTypeInfo(new JavaTypeInfo(interfaceName, "", interfaceName, JavaType.INTERFACE));
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(className, typeInfo);
        compiler.getMemory().pushCompilationContext(false);
        try {
            for (Member member : getMembers(toType).values()) {
                generateMember(adapterWriter, ast, member, compiler.getFunctionTypeResolver().isPureFunctionType(toType));
            }
        } finally {
            compiler.getMemory().popCompilationContext();
        }
        var cp = adapterWriter.getConstantPool();
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.invokespecial(cp.addMethodRef(
                ConstantJavaType.JAVA_LANG_OBJECT, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        code.aload(0);
        code.aload(1);
        code.putfield(cp.addFieldRef(className, FIELD_OBJECT, ConstantJavaType.LJAVA_LANG_OBJECT));
        code.returnVoid();
        MethodGenerationUtils.addMethod(compiler, adapterWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                ConstantJavaMethod.METHOD_INIT, "(Ljava/lang/Object;)V", ast, null);
        generateAdaptMethod(adapterWriter, ast, toType);
        generateObjectMethod(
                adapterWriter, ast, "swc4j$getAdaptedValue", ConstantJavaDescriptor.__LJAVA_LANG_OBJECT, null, null);
        generateObjectMethod(adapterWriter, ast, ConstantJavaMethod.METHOD_EQUALS,
                ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z,
                OBJECT_API_UTILS, "equalsAdapted");
        generateObjectMethod(adapterWriter, ast, "hashCode", ConstantJavaDescriptor.__I,
                ConstantJavaType.JAVA_UTIL_OBJECTS, "hashCode");
        generateObjectMethod(adapterWriter, ast, ConstantJavaMethod.METHOD_TO_STRING,
                ConstantJavaDescriptor.__LJAVA_LANG_STRING, OBJECT_API_UTILS, "toText");
        try {
            compiler.getMemory().addByteCode(className, adapterWriter.toByteArray(), ast);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Failed to generate the class of an adapter: " + e.getMessage(), e);
        }
    }

    private void generateMember(ClassWriter adapterWriter, ISwc4jAst ast, Member member, boolean isFunction)
            throws Swc4jByteCodeCompilerException {
        var cp = adapterWriter.getConstantPool();
        MethodInfo methodInfo = member.methodInfo;
        String returnType = methodInfo.returnType();
        boolean isIndexed = JavaTypeInfo.INDEX_PROPERTY.equals(member.name);
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        compiler.getMemory().resetCompilationContext(false);
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, adapterWriter);
        int[] slots = paramTypes.stream().mapToInt(localVariableTable::allocateTemporary).toArray();
        int omissions = -1;
        if (isFunction && !member.isAccessor) {
            omissions = localVariableTable.allocateTemporary("Ljava/util/BitSet;");
            ForwardingUtils.generateOmittedArguments(code, adapterWriter);
            code.astore(omissions);
        }
        code.aload(0);
        code.getfield(cp.addFieldRef(
                adapterWriter.getClassName(), FIELD_OBJECT, ConstantJavaType.LJAVA_LANG_OBJECT));
        if (!isIndexed) {
            code.ldc(cp.addString(member.name));
        }
        if (!member.isAccessor) {
            CodeGeneratorUtils.loadInt(code, adapterWriter, slots.length);
            CodeGeneratorUtils.newArray(code, adapterWriter, ConstantJavaType.LJAVA_LANG_OBJECT);
        }
        for (int i = 0; i < slots.length; i++) {
            if (!member.isAccessor) {
                code.dup();
                CodeGeneratorUtils.loadInt(code, adapterWriter, i);
            }
            CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
            ValueConversionUtils.convert(compiler, code, adapterWriter, ast, paramTypes.get(i),
                    ConstantJavaType.LJAVA_LANG_OBJECT);
            if (!member.isAccessor) {
                if (!TypeConversionUtils.isPrimitiveType(paramTypes.get(i))
                        && !methodInfo.signature().nullableDefaults().contains(i)) {
                    // The type of the parameter does not contain null, so null stands for undefined
                    code.dup();
                    List<Integer> presentBranches = List.of(code.getCurrentOffset());
                    code.ifnonnull(0);
                    if (omissions >= 0) {
                        ForwardingUtils.generateOmissionCheck(code, adapterWriter, omissions, i);
                        int present = code.getCurrentOffset();
                        code.ifeq(0);
                        presentBranches = List.of(presentBranches.get(0), present);
                    }
                    code.pop();
                    code.getstatic(cp.addFieldRef(FUNCTION_API_UTILS, "OMITTED", ConstantJavaType.LJAVA_LANG_OBJECT));
                    CodeGeneratorUtils.patchBranches(code, presentBranches);
                }
                code.aastore();
            }
        }
        boolean isVoid = ConstantJavaType.ABBR_VOID.equals(returnType);
        if (!member.isAccessor) {
            if (isFunction && methodInfo.isVarArgs()) {
                code.invokestatic(cp.addMethodRef(FUNCTION_API_UTILS, "expandRest",
                        "([Ljava/lang/Object;)[Ljava/lang/Object;"));
            }
            code.ldc(cp.addString(methodInfo.descriptor()));
            code.invokestatic(cp.addMethodRef(FUNCTION_API_UTILS, "callMember",
                    "(Ljava/lang/Object;Ljava/lang/String;[Ljava/lang/Object;Ljava/lang/String;)Ljava/lang/Object;"));
        } else if (isVoid) {
            code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "setMember",
                    "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V"));
        } else {
            code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "getMember",
                    "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"));
        }
        if (isVoid) {
            code.discardTo(0);
        } else {
            ValueConversionUtils.convertElement(compiler, code, adapterWriter, ast, returnType);
        }
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(returnType));
        MethodGenerationUtils.addMethod(compiler, adapterWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | (methodInfo.isVarArgs() ? MethodGenerationUtils.ACC_VARARGS : 0),
                methodInfo.methodName(), methodInfo.descriptor(), ast);
    }

    private void generateObjectMethod(
            ClassWriter adapterWriter, ISwc4jAst ast, String name, String descriptor, String helperOwner, String helperName)
            throws Swc4jByteCodeCompilerException {
        var cp = adapterWriter.getConstantPool();
        String returnType = descriptor.substring(descriptor.indexOf(')') + 1);
        boolean hasParameter = !descriptor.startsWith("()");
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.getfield(cp.addFieldRef(
                adapterWriter.getClassName(), FIELD_OBJECT, ConstantJavaType.LJAVA_LANG_OBJECT));
        if (hasParameter) {
            code.aload(1);
        }
        if (helperOwner != null) {
            code.invokestatic(cp.addMethodRef(helperOwner, helperName, "(Ljava/lang/Object;"
                    + (hasParameter ? ConstantJavaType.LJAVA_LANG_OBJECT : "") + ")" + returnType));
        }
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(returnType));
        MethodGenerationUtils.addMethod(
                compiler, adapterWriter, code, MethodGenerationUtils.ACC_PUBLIC, name, descriptor, ast, null);
    }

    private JavaTypeInfo getDeclaredType(String type) {
        JavaTypeInfo typeInfo = !TypeConversionUtils.isObjectDescriptor(type) ? null
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(type));
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() ? typeInfo : null;
    }

    private Map<String, Member> getMembers(String type) {
        Map<String, Member> members = new LinkedHashMap<>();
        String internalName = TypeConversionUtils.descriptorToInternalName(type);
        collectMembers(internalName, members, new HashSet<>());
        var samInfo = compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(internalName);
        if (samInfo != null) {
            // A Java interface with one method
            members.putIfAbsent(samInfo.methodName() + samInfo.methodDescriptor(), new Member(
                    samInfo.methodName(), new MethodInfo(samInfo.methodName(), samInfo.methodDescriptor(),
                    samInfo.returnType(), false, samInfo.isVarArgs()), false, false));
        }
        // The adapter provides Object methods even when the interface redeclares them.
        members.values().removeIf(member -> member.methodInfo.isObjectMethod());
        return members;
    }

    /**
     * Can a value be used as an interface that its class does not implement.
     *
     * @param fromType the type of the value
     * @param toType   the type to convert to
     * @return true : yes, false : no
     */
    public boolean isAdaptable(String fromType, String toType) {
        JavaTypeInfo toInfo = getDeclaredType(toType);
        boolean isInterface = toInfo != null && toInfo.isInterface();
        if (isObjectInterface(toType)) {
            return true;
        }
        if (isInterface && isWithLength(fromType)) {
            return isLengthInterface(toType);
        }
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType)) {
            return isInterface || compiler.getFunctionTypeResolver().isFunctionType(toType);
        }
        JavaTypeInfo fromInfo = getDeclaredType(fromType);
        if (isInterface && compiler.getFunctionTypeResolver().isFunctionType(fromType)) {
            // A function is no object with other members
            return fromInfo == null && !compiler.getFunctionTypeResolver().isFunctionType(toType)
                    && !ClassHierarchyUtils.isAssignable(compiler, toType, fromType);
        }
        return isInterface && (fromInfo != null && !fromInfo.isEnum() || fromInfo == null
                && ClassHierarchyUtils.isAssignable(compiler, fromType, ConstantJavaType.LJAVA_UTIL_MAP));
    }

    /**
     * Can the value of a property be called, or is its type only known at runtime.
     */
    private boolean isCallable(GenericTypeInfo.ElementType type, MethodInfo method) {
        var function = compiler.getFunctionTypeResolver().getFunctionTypeInfo(type);
        if (function != null) {
            var parameters = function.getParameterTypes();
            var arguments = ScoreUtils.parseParameterDescriptors(method.descriptor());
            for (int i = 0; i < Math.min(arguments.size(), parameters.size()); i++) {
                if (narrowsNumber(arguments.get(i), method.signature().getParameterTypeInfo(i),
                        parameters.get(i).type(), parameters.get(i).genericTypeInfo())) {
                    return false;
                }
            }
        }
        return compiler.getFunctionTypeResolver().isFunctionType(type.type())
                || ArithmeticUtils.isErased(compiler, type.type())
                && !ConstantJavaType.LJAVA_LANG_NUMBER.equals(type.type()) && (type.genericTypeInfo() == null
                || type.genericTypeInfo().getMembers() == null && type.genericTypeInfo().getLiterals() == null);
    }

    /**
     * Can a value be converted to a type, possibly as an object with the same members.
     */
    private boolean isFitting(String fromType, String toType, Set<List<String>> visitedTypes)
            throws Swc4jByteCodeCompilerException {
        return compiler.getMemberResolver().isConvertible(fromType, toType)
                || isAdaptable(fromType, toType) && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType)
                && (getDeclaredType(fromType) == null || findMissingMember(fromType, toType, visitedTypes) == null);
    }

    /**
     * Can the value of a property be used as a member of an interface.
     */
    private boolean isFitting(GenericTypeInfo.ElementType type, Member member) throws Swc4jByteCodeCompilerException {
        if (!member.isAccessor) {
            return isCallable(type, member.methodInfo);
        }
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(member.methodInfo.descriptor());
        String memberType = paramTypes.isEmpty() ? member.methodInfo.returnType() : paramTypes.get(0);
        return ArithmeticUtils.isErased(compiler, type.type()) && !ConstantJavaType.LJAVA_LANG_NUMBER.equals(type.type())
                || ArithmeticUtils.isErased(compiler, memberType)
                || ConstantJavaType.LJAVA_LANG_NUMBER.equals(type.type()) && TypeConversionUtils.isNumericPrimitive(
                TypeConversionUtils.getPrimitiveType(memberType))
                || isFitting(type.type(), memberType, new HashSet<>())
                || ValueConversionUtils.isArrayConversion(compiler, type.type(), memberType);
    }

    /** Compare parameter shapes in the caller's direction and results in the implementation's direction. */
    public boolean fitsNestedContract(String receiver, String owner, MethodInfo contract, MethodInfo candidate) {
        var substitutions = receiver == null ? Map.<Object, GenericTypeInfo.ElementType>of()
                : compiler.getMemberResolver().getTypeArguments(
                new GenericTypeInfo.ElementType("L" + receiver + ";", null), owner);
        var expected = ScoreUtils.parseParameterDescriptors(contract.descriptor());
        var actual = ScoreUtils.parseParameterDescriptors(candidate.descriptor());
        for (int i = 0; i < Math.min(expected.size(), actual.size()); i++) {
            var source = new GenericTypeInfo.ElementType(expected.get(i), contract.signature().getParameterTypeInfo(i))
                    .substitute(substitutions);
            var target = new GenericTypeInfo.ElementType(actual.get(i), candidate.signature().getParameterTypeInfo(i));
            if (source.genericTypeInfo() != null && target.genericTypeInfo() != null
                    && (narrowsNumber(source, target) || !LiteralTypeUtils.isFittingType(compiler, source, target))) {
                return false;
            }
        }
        var result = contract.getReturnElementType().substitute(substitutions);
        var value = candidate.getReturnElementType();
        return value.genericTypeInfo() == null || result.genericTypeInfo() == null
                || LiteralTypeUtils.isFittingType(compiler, value, result);
    }

    /** Check Java type variables against the inherited arguments before adapting the erased method. */
    public boolean fitsJavaContract(String receiver, String owner, MethodInfo contract, MethodInfo candidate)
            throws Swc4jByteCodeCompilerException {
        var substitutions = compiler.getMemberResolver().getTypeArguments(
                new GenericTypeInfo.ElementType(receiver, null), owner);
        if (substitutions.isEmpty()) {
            return true;
        }
        var result = contract.getReturnElementType().substitute(substitutions);
        if (!result.type().equals(contract.returnType()) && !isFitting(candidate.returnType(), result.type(), new HashSet<>())) {
            return false;
        }
        var types = ScoreUtils.parseParameterDescriptors(contract.descriptor());
        var actual = ScoreUtils.parseParameterDescriptors(candidate.descriptor());
        for (int i = 0; i < Math.min(types.size(), actual.size()); i++) {
            var parameter = new GenericTypeInfo.ElementType(types.get(i), contract.signature().getParameterTypeInfo(i));
            String expected = parameter.substitute(substitutions).type();
            if (!expected.equals(types.get(i)) && !isFitting(expected, actual.get(i), new HashSet<>())) {
                return false;
            }
        }
        return true;
    }

    private boolean narrowsNumber(String source, GenericTypeInfo sourceInfo, String target, GenericTypeInfo targetInfo) {
        return narrowsNumber(new GenericTypeInfo.ElementType(source, sourceInfo),
                new GenericTypeInfo.ElementType(target, targetInfo));
    }

    /** Check numbers before the member or its nested types are erased by the JVM. */
    public boolean narrowsNumber(GenericTypeInfo.ElementType from, GenericTypeInfo.ElementType to) {
        return narrowsNumber(from, to, new HashSet<>());
    }

    private boolean narrowsNumber(GenericTypeInfo.ElementType from, GenericTypeInfo.ElementType to,
                                  Set<List<GenericTypeInfo.ElementType>> seen) {
        if (from == null || to == null || from.type() == null || to.type() == null
                || from.equals(to) || GenericTypeInfo.repeatsObjects(from, to, seen) || !seen.add(List.of(from, to))) {
            return false;
        }
        var source = from.genericTypeInfo();
        var target = to.genericTypeInfo();
        if (from.isKind(GenericTypeInfo.Kind.UNION)) {
            return source.getElementTypes().stream().anyMatch(part -> narrowsNumber(part, to, seen));
        }
        if (to.isKind(GenericTypeInfo.Kind.UNION)) {
            return target.getElementTypes().stream().noneMatch(part -> LiteralTypeUtils.isFittingType(compiler, from, part))
                    && target.getElementTypes().stream().anyMatch(part -> narrowsNumber(from, part, seen));
        }
        if (TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(from.type()))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(to.type()))) {
            return !compiler.getMemberResolver().isNumericWidening(from.type(), to.type());
        }
        if (source != null && target != null) {
            if (source.isArray() && target.isArray() || source.isRecord() && target.isRecord()) {
                return narrowsNumber(source.getElementType(), target.getElementType(), seen);
            }
            if (source.getReturnType() != null && target.getReturnType() != null) {
                return narrowsNumber(source.getReturnType(), target.getReturnType(), seen);
            }
            if (source.getMembers() != null && target.getMembers() != null) {
                for (var entry : target.getMembers().entrySet()) {
                    if (narrowsNumber(source.getMembers().get(entry.getKey()), entry.getValue(), new HashSet<>(seen))) {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    /** Check the argument types even if both methods have the same erased descriptor. */
    public boolean narrowsParameters(MethodInfo method, MethodInfo implementation) {
        var parameters = ScoreUtils.parseParameterDescriptors(method.descriptor());
        var targets = ScoreUtils.parseParameterDescriptors(implementation.descriptor());
        for (int i = 0; i < Math.min(parameters.size(), targets.size()); i++) {
            if (narrowsNumber(parameters.get(i), method.signature().getParameterTypeInfo(i),
                    targets.get(i), implementation.signature().getParameterTypeInfo(i))) {
                return true;
            }
        }
        return false;
    }

    private boolean isFittingMethod(MethodInfo candidate, MethodInfo methodInfo, Set<List<String>> visitedTypes)
            throws Swc4jByteCodeCompilerException {
        if (candidate.isStatic() || candidate.access() != MemberAccess.PUBLIC) {
            return false;
        }
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<String> candidateTypes = ScoreUtils.parseParameterDescriptors(candidate.descriptor());
        if (narrowsParameters(methodInfo, candidate) || !fitsNestedContract(null, null, methodInfo, candidate)) {
            return false;
        }
        if (ForwardingUtils.isForwardable(compiler, paramTypes, methodInfo.returnType(), candidate)) {
            return true;
        }
        if (candidate.isVarArgs() || candidateTypes.size() > paramTypes.size()
                || candidate.isDefaultOverload() && candidateTypes.size() < paramTypes.size()) {
            return false;
        }
        for (int i = 0; i < candidateTypes.size(); i++) {
            if (!isFitting(paramTypes.get(i), candidateTypes.get(i), visitedTypes)
                    && !isFitting(candidateTypes.get(i), paramTypes.get(i), visitedTypes)) {
                return false;
            }
        }
        return ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())
                || !ConstantJavaType.ABBR_VOID.equals(candidate.returnType())
                && isFitting(candidate.returnType(), methodInfo.returnType(), visitedTypes);
    }

    /** Whether all required members are provided by Object, even on boxed primitives. */
    public boolean isObjectInterface(String type) {
        var info = getDeclaredType(type);
        return info != null && info.isInterface() && !info.isFunction()
                && info.getMethods().values().stream().flatMap(List::stream).anyMatch(MethodInfo::isObjectMethod)
                && getMembers(type).values().stream().allMatch(Member::isOptional);
    }

    /**
     * Is length the only member that an object of an interface needs, so that strings and lists fit, too.
     */
    private boolean isLengthInterface(String type) {
        List<Member> members = getDeclaredType(type) == null ? List.of()
                : getMembers(type).values().stream().filter(member -> !member.isOptional).toList();
        return !members.isEmpty() && members.stream().allMatch(member -> {
            String returnType = member.methodInfo.returnType();
            return member.isAccessor && ConstantJavaMethod.METHOD_LENGTH.equals(member.name)
                    && (ConstantJavaType.ABBR_VOID.equals(returnType) || ArithmeticUtils.isErased(compiler, returnType)
                    || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(returnType)));
        });
    }

    /**
     * Does a class have a method that can be the value of a property with a function type.
     */
    private boolean isMethodOfFunctionType(String owner, Member member) {
        String type = member.methodInfo.returnType();
        var samInfo = !compiler.getFunctionTypeResolver().isFunctionType(type) ? null
                : compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(
                TypeConversionUtils.descriptorToInternalName(type));
        return samInfo != null && compiler.getMemberResolver().getMethods(owner, member.name).stream()
                .map(MemberResolver.ResolvedMethod::methodInfo).anyMatch(methodInfo -> !methodInfo.isStatic()
                        && methodInfo.access() == MemberAccess.PUBLIC && ForwardingUtils.isForwardable(
                        compiler, samInfo.paramTypes(), samInfo.returnType(), methodInfo));
    }

    /**
     * Has a class all members of an interface that it does not implement.
     *
     * @param fromType the class
     * @param toType   the interface
     * @return true : yes, false : no
     */
    public boolean isStructurallyConvertible(String fromType, String toType) {
        if (getDeclaredType(fromType) == null || getDeclaredType(toType) == null || !isAdaptable(fromType, toType)) {
            return false;
        }
        List<String> types = List.of(fromType, toType);
        if (!comparedTypes.add(types)) {
            return true;
        }
        try {
            return findMissingMember(fromType, toType) == null;
        } catch (Swc4jByteCodeCompilerException e) {
            return false;
        } finally {
            comparedTypes.remove(types);
        }
    }

    private boolean isWithLength(String type) {
        return ConstantJavaType.LJAVA_LANG_STRING.equals(type)
                || ConstantJavaType.LJAVA_LANG_STRING.equals(ValueConversionUtils.getEnumValueType(compiler, type))
                || TypeConversionUtils.isArrayDescriptor(type)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST);
    }

    private record PendingAdapter(String name, ClassWriter writer, ISwc4jAst ast, String type) {
    }

    private record Member(String name, MethodInfo methodInfo, boolean isAccessor, boolean isOptional, String javaOwner) {
        Member(String name, MethodInfo methodInfo, boolean isAccessor, boolean isOptional) {
            this(name, methodInfo, isAccessor, isOptional, null);
        }
    }
}
