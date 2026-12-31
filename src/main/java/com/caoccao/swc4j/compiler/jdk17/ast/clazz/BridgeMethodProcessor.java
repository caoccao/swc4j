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

package com.caoccao.swc4j.compiler.jdk17.ast.clazz;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.*;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.*;
import java.util.stream.IntStream;
import java.util.stream.Stream;

/**
 * Connects the inherited methods of a class with its own ones.
 * <p>
 * TypeScript overrides a method if the types are compatible, for example with a more specific return type or with
 * fewer parameters. The JVM requires the same descriptor, so a bridge method with the inherited descriptor calls the
 * method of the class. A property of an interface is a getter and a setter for the JVM, which a field of the class
 * implements. If nothing implements an abstract method, the class is not valid.
 */
public final class BridgeMethodProcessor {
    private static final int ACC_BRIDGE_SYNTHETIC = 0x1040;
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new bridge method processor.
     *
     * @param compiler the compiler
     */
    public BridgeMethodProcessor(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private static void addSourceName(
            ClassWriter classWriter, MethodInfo methodInfo, String name, String propertyName, boolean isOptional) {
        classWriter.addNullableParameters(methodInfo.methodName(), methodInfo.descriptor(), methodInfo.signature().nullableDefaults());
        int parameterCount = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).size();
        if (propertyName != null) {
            classWriter.addSourceName(methodInfo.methodName(), parameterCount,
                    JavaTypeInfo.INDEX_PROPERTY.equals(propertyName) ? ClassWriter.SourceNameKind.INDEX
                            : ClassWriter.SourceNameKind.ACCESSOR, propertyName, isOptional);
        } else if (isOptional || !JvmNameUtils.encode(name).equals(methodInfo.methodName())) {
            classWriter.addSourceName(
                    methodInfo.methodName(), parameterCount, ClassWriter.SourceNameKind.METHOD, name, isOptional);
        }
    }

    /**
     * Tell the runtime the names that the methods of a class or an interface have in the source code.
     *
     * @param classWriter the class writer
     * @param typeInfo    the class or the interface, whose accessors are the ones that it declares
     */
    public static void addSourceNames(ClassWriter classWriter, JavaTypeInfo typeInfo) {
        Set<MethodInfo> accessors = Collections.newSetFromMap(new IdentityHashMap<>());
        typeInfo.getProperties().forEach((name, propertyInfo) -> {
            for (MethodInfo accessor : Arrays.asList(propertyInfo.getter(), propertyInfo.setter())) {
                if (accessor != null && !accessor.isStatic()) {
                    accessors.add(accessor);
                    addSourceName(classWriter, accessor, name, name, typeInfo.isOptionalMethod(accessor));
                }
            }
        });
        typeInfo.getMethods().forEach((name, methodInfos) -> methodInfos.stream()
                .filter(methodInfo -> !accessors.contains(methodInfo) && !methodInfo.isStatic())
                .forEach(methodInfo -> addSourceName(
                        classWriter, methodInfo, name, null, typeInfo.isOptionalMethod(methodInfo))));
    }

    /**
     * Generate the overload of a method for its omitted parameters, which are null.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @param ast         the declaration for messages
     * @param methodInfo  the overload
     * @param isVarArgs   true if the last parameter of the full method is a rest parameter
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateDefaultOverload(
            ByteCodeCompiler compiler, ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo, boolean isVarArgs)
            throws Swc4jByteCodeCompilerException {
        generateDefaultOverload(compiler, classWriter, ast, methodInfo, isVarArgs, null);
    }

    private static void generateDefaultOverload(
            ByteCodeCompiler compiler, ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo, boolean isVarArgs,
            MemberResolver.ResolvedField field) throws Swc4jByteCodeCompilerException {
        String fullDescriptor = methodInfo.signature().fullDescriptor();
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<String> fullParamTypes = ScoreUtils.parseParameterDescriptors(fullDescriptor);
        CodeBuilder code = new CodeBuilder();
        if (field != null) {
            var cp = classWriter.getConstantPool();
            code.aload(0);
            code.getfield(cp.addFieldRef(field.owner(), field.fieldInfo().name(), field.fieldInfo().descriptor()));
            CodeGeneratorUtils.loadInt(code, classWriter, paramTypes.size());
            CodeGeneratorUtils.loadInt(code, classWriter, fullParamTypes.size());
            code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/FunctionApiUtils",
                    "omitTrailingArguments", "(Ljava/lang/Object;II)V"));
        }
        code.aload(0);
        int slot = 1;
        for (int i = 0; i < fullParamTypes.size(); i++) {
            String type = fullParamTypes.get(i);
            if (i < paramTypes.size()) {
                CodeGeneratorUtils.loadParameter(code, slot, type);
                slot += CodeGeneratorUtils.getSlotSize(type);
            } else if (isVarArgs && i == fullParamTypes.size() - 1) {
                code.iconst(0);
                CodeGeneratorUtils.newArray(code, classWriter, TypeConversionUtils.getArrayElementType(type));
            } else {
                code.aconst_null();
            }
        }
        if (classWriter.isInterface()) {
            CallUtils.generateInterfaceCall(
                    code, classWriter, classWriter.getClassName(), methodInfo.methodName(), fullDescriptor);
        } else {
            code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                    classWriter.getClassName(), methodInfo.methodName(), fullDescriptor));
        }
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_SYNTHETIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast, null);
    }

    /**
     * Generate the code that throws a TypeError.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param message     the message
     */
    public static void generateTypeError(CodeBuilder code, ClassWriter classWriter, String message) {
        var cp = classWriter.getConstantPool();
        String errorClass = "com/caoccao/swc4j/exceptions/JsTypeError";
        code.newInstance(cp.addClass(errorClass));
        code.dup();
        code.ldc(cp.addString(message));
        code.invokespecial(cp.addMethodRef(errorClass, ConstantJavaMethod.METHOD_INIT, "(Ljava/lang/String;)V"));
        code.athrow();
    }

    private static String getKey(MethodInfo methodInfo) {
        return methodInfo.methodName() + methodInfo.descriptor();
    }

    /**
     * Get the property name of an accessor, e.g. {@code name} for {@code getName} and {@code setName}.
     */
    private static String getPropertyName(String accessorName) {
        int prefixLength = accessorName.startsWith("get") || accessorName.startsWith("set") ? 3
                : accessorName.startsWith("is") ? 2 : 0;
        return prefixLength == 0 || accessorName.length() == prefixLength ? accessorName
                : Character.toLowerCase(accessorName.charAt(prefixLength)) + accessorName.substring(prefixLength + 1);
    }

    /**
     * Does an overload for omitted arguments belong to a method with a rest parameter.
     *
     * @param typeInfo   the interface
     * @param name       the name in the source code
     * @param methodInfo the overload
     * @return true : yes, false : no
     */
    public static boolean hasRestParameter(JavaTypeInfo typeInfo, String name, MethodInfo methodInfo) {
        return typeInfo.getMethodOverloads(name).stream().anyMatch(fullMethodInfo -> fullMethodInfo.isVarArgs()
                && fullMethodInfo.descriptor().equals(methodInfo.signature().fullDescriptor()));
    }

    /**
     * Are two methods of different interfaces with the same descriptor different members of an object.
     */
    private static boolean isAmbiguous(InheritedMethod method, InheritedMethod otherMethod) {
        return method.methodInfo.isAbstract() && otherMethod.methodInfo.isAbstract()
                && !Objects.equals(method.propertyName, otherMethod.propertyName)
                && (method.propertyName != null || otherMethod.propertyName != null);
    }

    /**
     * Check that a class does not override a final method of a Java class.
     */
    private void checkFinalMethods(ISwc4jAst ast, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        Set<String> declaredMethods = new HashSet<>();
        typeInfo.getMethods().values().stream().flatMap(List::stream)
                .filter(methodInfo -> !methodInfo.isStatic()).forEach(methodInfo -> declaredMethods.add(getKey(methodInfo)));
        for (String superClass = ClassHierarchyUtils.getSuperClass(compiler, typeInfo.getInternalName());
             superClass != null; superClass = ClassHierarchyUtils.getSuperClass(compiler, superClass)) {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(superClass.replace('/', '.'));
            for (Method method : clazz == null ? new Method[0] : clazz.getDeclaredMethods()) {
                if (Modifier.isFinal(method.getModifiers()) && !Modifier.isPrivate(method.getModifiers())
                        && !Modifier.isStatic(method.getModifiers())
                        && declaredMethods.contains(getKey(MemberResolver.toMethodInfo(method)))) {
                    throw getException(ast, "Class " + typeInfo.getAlias() + " cannot override the final method "
                            + method.getName() + " of " + clazz.getName());
                }
            }
        }
    }

    /**
     * Check that a method that overrides another one can replace it: it is not static, its access is not weaker, and its
     * result fits.
     */
    private void checkOverrides(ISwc4jAst ast, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        for (Map.Entry<String, List<MethodInfo>> entry : typeInfo.getMethods().entrySet()) {
            for (MethodInfo methodInfo : entry.getValue()) {
                if (methodInfo.isDefaultOverload()
                        || methodInfo.access() == MemberAccess.PRIVATE && entry.getKey().startsWith("#")
                        || ConstantJavaMethod.METHOD_INIT.equals(methodInfo.methodName())) {
                    continue;
                }
                for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, typeInfo.getInternalName())) {
                    for (MemberResolver.ResolvedMethod method : compiler.getMemberResolver().getMethodsByJvmName(
                            superType, methodInfo.methodName())) {
                        String message = getOverrideProblem(methodInfo, method.methodInfo());
                        if (message == null && methodInfo.getParameterDescriptor().equals(method.methodInfo().getParameterDescriptor())
                                && !method.methodInfo().isDefaultOverload() && !compiler.getInterfaceAdapterResolver()
                                .fitsNestedContract(typeInfo.getInternalName(), method.owner(), method.methodInfo(), methodInfo)) {
                            message = "its parameter or result types do not match the inherited signature";
                        }
                        if (message != null) {
                            throw getException(ast, "The method " + entry.getKey() + " of " + typeInfo.getAlias()
                                    + " cannot override the method of " + method.owner().replace('/', '.') + ", because "
                                    + message);
                        }
                    }
                }
            }
        }
    }

    /**
     * Collect the instance methods that a class can override, those of the class itself first.
     */
    private void collectMethods(ISwc4jAst ast, String owner, Map<String, InheritedMethod> methods, Set<String> visited)
            throws Swc4jByteCodeCompilerException {
        if (!visited.add(owner)) {
            return;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            Map<MethodInfo, String> propertyNames = new HashMap<>();
            typeInfo.getProperties().forEach((name, propertyInfo) -> {
                propertyNames.put(propertyInfo.getter(), name);
                propertyNames.put(propertyInfo.setter(), name);
            });
            for (Map.Entry<String, List<MethodInfo>> entry : typeInfo.getMethods().entrySet()) {
                for (MethodInfo methodInfo : entry.getValue()) {
                    if (!methodInfo.isStatic() && methodInfo.access() != MemberAccess.PRIVATE
                            && !ConstantJavaMethod.METHOD_INIT.equals(methodInfo.methodName())) {
                        InheritedMethod method = new InheritedMethod(owner, entry.getKey(), methodInfo,
                                propertyNames.get(methodInfo), typeInfo.isOptionalMethod(methodInfo), false);
                        InheritedMethod otherMethod = methods.putIfAbsent(getKey(methodInfo), method);
                        if (otherMethod != null && otherMethod.isOptional && !method.isOptional && methodInfo.isAbstract()) {
                            methods.put(getKey(methodInfo), method);
                        }
                        if (otherMethod != null && typeInfo.isInterface() && isAmbiguous(method, otherMethod)) {
                            // The interfaces were compiled at different times
                            throw getException(ast, "The members " + method.name + " of " + owner.replace('/', '.')
                                    + " and " + otherMethod.name + " of " + otherMethod.owner.replace('/', '.')
                                    + " have the same method " + TypeConversionUtils.toMethodText(
                                    methodInfo.methodName(), methodInfo.descriptor())
                                    + ", so a class cannot implement both interfaces");
                        }
                    }
                }
            }
        } else {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
            for (Method method : clazz == null ? new Method[0] : clazz.getDeclaredMethods()) {
                int modifiers = method.getModifiers();
                if (!Modifier.isStatic(modifiers) && !method.isBridge()
                        && (Modifier.isPublic(modifiers) || Modifier.isProtected(modifiers))
                        && !(clazz.isInterface() && FunctionApiUtils.isObjectMethod(method))) {
                    methods.putIfAbsent(getKey(MemberResolver.toMethodInfo(method)), new InheritedMethod(
                            owner, method.getName(), MemberResolver.toMethodInfo(method), null, false,
                            Modifier.isFinal(modifiers)));
                }
            }
        }
        for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, owner)) {
            collectMethods(ast, superType, methods, visited);
        }
        if (!ClassHierarchyUtils.isInterface(compiler, owner)) {
            collectMethods(ast, ConstantJavaType.JAVA_LANG_OBJECT, methods, visited);
        }
    }

    private CodeBuilder createCodeBuilder(ClassWriter classWriter) {
        compiler.getMemory().resetCompilationContext(false);
        return MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
    }

    /**
     * Find the public field that contains a function which implements a method.
     */
    private MemberResolver.ResolvedField findFunctionField(
            JavaTypeInfo typeInfo, String name, MethodInfo methodInfo) {
        MemberResolver.ResolvedField field = compiler.getMemberResolver().findField(typeInfo.getInternalName(), name);
        if (field == null || field.fieldInfo().isStatic() || field.fieldInfo().access() != MemberAccess.PUBLIC) {
            return null;
        }
        MethodInfo functionInfo = getFunctionInfo(field.fieldInfo().descriptor());
        if (functionInfo == null) {
            return null;
        }
        var arguments = new ArrayList<>(ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()));
        var parameters = ScoreUtils.parseParameterDescriptors(functionInfo.descriptor());
        var signature = field.fieldInfo().genericTypeInfo();
        if (!functionInfo.isVarArgs() && arguments.size() < parameters.size() && signature != null
                && signature.getRequiredParameterCount() >= 0 && arguments.size() >= signature.getRequiredParameterCount()
                && parameters.subList(arguments.size(), parameters.size()).stream().noneMatch(TypeConversionUtils::isPrimitiveType)) {
            arguments.addAll(parameters.subList(arguments.size(), parameters.size()));
        }
        return ForwardingUtils.isForwardable(compiler, arguments, methodInfo.returnType(), functionInfo) ? field : null;
    }

    /**
     * Find the method that implements an inherited one. The method that uses the most parameters wins.
     */
    private Optional<MethodInfo> findImplementation(MethodInfo methodInfo, Stream<MethodInfo> candidates) {
        return candidates.filter(candidate -> isImplementation(candidate, methodInfo)).max(Comparator.comparingInt(
                candidate -> ScoreUtils.parseParameterDescriptors(candidate.descriptor()).size()));
    }

    private MemberResolver.ResolvedField findPropertyField(JavaTypeInfo typeInfo, MethodInfo methodInfo) {
        for (JavaTypeInfo owner = typeInfo; owner != null && owner.isDeclaredInTypeScript(); ) {
            for (Map.Entry<String, FieldInfo> entry : owner.getFields().entrySet()) {
                FieldInfo fieldInfo = entry.getValue();
                boolean isGetter = methodInfo.descriptor().startsWith("()")
                        && Set.of(JvmNameUtils.getGetterName(entry.getKey(), false),
                                "is" + JvmNameUtils.getGetterName(entry.getKey(), false).substring(3), fieldInfo.name())
                        .contains(methodInfo.methodName())
                        && compiler.getMemberResolver().isConvertible(fieldInfo.descriptor(), methodInfo.returnType());
                boolean isSetter = ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())
                        && methodInfo.methodName().equals(JvmNameUtils.getSetterName(entry.getKey()))
                        && ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).size() == 1;
                boolean isAccessible = fieldInfo.access() == MemberAccess.PUBLIC
                        || fieldInfo.access() != MemberAccess.PRIVATE && methodInfo.access() != MemberAccess.PUBLIC;
                if ((isGetter || isSetter) && !fieldInfo.isStatic() && isAccessible) {
                    return new MemberResolver.ResolvedField(owner.getInternalName(), fieldInfo);
                }
            }
            String superClass = ClassHierarchyUtils.getSuperClass(compiler, owner.getInternalName());
            owner = superClass == null
                    ? null : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(superClass);
        }
        return null;
    }

    /**
     * Find the public field with the name of a property.
     */
    private MemberResolver.ResolvedField findPropertyField(JavaTypeInfo typeInfo, InheritedMethod method) {
        MemberResolver.ResolvedField field = method.propertyName == null ? null
                : compiler.getMemberResolver().findField(typeInfo.getInternalName(), method.propertyName);
        if (field == null || field.fieldInfo().isStatic()
                || field.fieldInfo().access() == MemberAccess.PRIVATE
                || field.fieldInfo().access() != MemberAccess.PUBLIC && method.methodInfo.access() == MemberAccess.PUBLIC) {
            return null;
        }
        String type = field.fieldInfo().descriptor();
        return ConstantJavaType.ABBR_VOID.equals(method.methodInfo.returnType())
                || compiler.getMemberResolver().isConvertible(type, method.methodInfo.returnType())
                || compiler.getInterfaceAdapterResolver().isAdaptable(type, method.methodInfo.returnType()) ? field : null;
    }

    /**
     * Generate the methods that connect the inherited methods with those of a class.
     *
     * @param classWriter the class writer
     * @param ast         the class for messages
     * @param isAbstract  true if the class does not have to implement all methods
     * @param typeInfo    the type info of the class
     * @throws Swc4jByteCodeCompilerException if a method is not implemented
     */
    public void generate(ClassWriter classWriter, ISwc4jAst ast, boolean isAbstract, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        generate(classWriter, ast, isAbstract, false, typeInfo);
    }

    /**
     * Generate the methods that connect the inherited methods with those of a class.
     *
     * @param classWriter       the class writer
     * @param ast               the class for messages
     * @param isAbstract        true if the class does not have to implement all methods
     * @param isAssertedLiteral true for an object literal with a type assertion, which does not need all methods
     * @param typeInfo          the type info of the class
     * @throws Swc4jByteCodeCompilerException if a method is not implemented
     */
    public void generate(
            ClassWriter classWriter,
            ISwc4jAst ast,
            boolean isAbstract,
            boolean isAssertedLiteral,
            JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        String internalName = typeInfo.getInternalName();
        checkFinalMethods(ast, typeInfo);
        checkOverrides(ast, typeInfo);
        generateErrorAccessors(classWriter, ast, typeInfo);
        Map<String, InheritedMethod> methods = new LinkedHashMap<>();
        collectMethods(ast, internalName, methods, new HashSet<>());
        Map<String, String> optionalFieldTypes = new HashMap<>();
        // A method with the same descriptor overrides exactly this inherited one
        Set<String> inheritedKeys = new HashSet<>();
        Map<String, InheritedMethod> inheritedMethods = new LinkedHashMap<>();
        for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, internalName)) {
            collectMethods(ast, superType, inheritedMethods, new HashSet<>(Set.of(internalName)));
        }
        collectMethods(ast, ConstantJavaType.JAVA_LANG_OBJECT, inheritedMethods, new HashSet<>(Set.of(internalName)));
        // An abstract contract is not a second concrete overload of the superclass.
        inheritedMethods.values().stream().filter(method -> !method.methodInfo.isDefaultOverload() && !method.methodInfo.isAbstract())
                .forEach(method -> inheritedKeys.add(getKey(method.methodInfo)));
        for (Map.Entry<String, InheritedMethod> entry : methods.entrySet()) {
            InheritedMethod method = entry.getValue();
            MethodInfo methodInfo = method.methodInfo;
            addSourceName(classWriter, methodInfo, method.name, method.propertyName, false);
            // The body of a method with shared defaults lives in the masked entry. Override that
            // entry even when JVM dispatch already handles the ordinary descriptor.
            InheritedMethod base = inheritedMethods.get(entry.getKey());
            if (method.owner.equals(internalName) && !methodInfo.isAbstract() && !methodInfo.isStatic()
                    && !methodInfo.isDefaultOverload() && !methodInfo.hasMaskedOverload() && base != null
                    && !base.methodInfo.isAbstract() && !base.methodInfo.isDefaultOverload()) {
                generateMaskedBridgeMethod(classWriter, ast, base.methodInfo, methodInfo);
            }
            if (method.owner.equals(internalName) || method.isFinal) {
                continue;
            }
            if (methodInfo.isDefaultOverload() && generateDefaultOverload(classWriter, ast, typeInfo, method)) {
                continue;
            }
            if (!methodInfo.isAbstract()) {
                // The class has another implementation only if it declares one
                Optional<MethodInfo> override = findImplementation(methodInfo,
                        typeInfo.getMethods().values().stream().flatMap(List::stream)
                                .filter(candidate -> candidate.methodName().equals(methodInfo.methodName())
                                        && !candidate.isDefaultOverload() && !inheritedKeys.contains(getKey(candidate))));
                if (override.isPresent()) {
                    generateBridgeMethod(classWriter, ast, methodInfo, override.get());
                    generateMaskedBridgeMethod(classWriter, ast, methodInfo, override.get());
                }
                continue;
            }
            if (JavaTypeInfo.INDEX_PROPERTY.equals(method.propertyName)
                    && compiler.getMemberResolver().findIndexTypeInfo(internalName) != null) {
                generateIndexAccessor(classWriter, ast, methodInfo);
                continue;
            }
            MemberResolver.ResolvedField propertyField = findPropertyField(typeInfo, method);
            if (propertyField != null) {
                var field = propertyField.fieldInfo();
                var expected = methodInfo.getReturnElementType().substitute(compiler.getMemberResolver().getTypeArguments(
                        new GenericTypeInfo.ElementType("L" + internalName + ";", null), method.owner));
                var actual = new GenericTypeInfo.ElementType(field.descriptor(), field.genericTypeInfo());
                if (!ConstantJavaType.ABBR_VOID.equals(expected.type())
                        && !LiteralTypeUtils.isFittingType(compiler, actual, expected)) {
                    throw getException(ast, "Field " + field.name() + " does not match the property of " + method.owner);
                }
                generateAccessor(classWriter, ast, methodInfo, propertyField);
                continue;
            }
            Optional<MethodInfo> accessor = getPropertyImplementation(internalName, method);
            // Without a property, a method with the name of the accessor implements it
            List<MethodInfo> implementations = accessor.map(List::of).orElseGet(
                    () -> method.isOptional && method.propertyName != null ? List.of() : Stream.of(method.name, getPropertyName(method.name))
                            .flatMap(name -> getImplementations(internalName, name).stream()).toList());
            if (implementations.stream().anyMatch(candidate -> getKey(candidate).equals(getKey(methodInfo)))) {
                continue;
            }
            Optional<MethodInfo> implementation = findImplementation(methodInfo, implementations.stream());
            MemberResolver.ResolvedField field;
            if (implementation.isPresent() && !compiler.getInterfaceAdapterResolver()
                    .fitsJavaContract("L" + internalName + ";", method.owner, methodInfo, implementation.get())) {
                throw getException(ast, "Method " + method.name + " does not match the specialized interface " + method.owner);
            }
            if (implementation.isPresent()) {
                generateBridgeMethod(classWriter, ast, methodInfo, implementation.get());
            } else if ((field = findFunctionField(typeInfo, method.name, methodInfo)) != null) {
                // A field with the name of the method contains the method and not the value of a property
                generateFunctionCall(classWriter, ast, methodInfo, field);
            } else if ((field = findPropertyField(typeInfo, methodInfo)) != null) {
                generateAccessor(classWriter, ast, methodInfo, field);
            } else if (method.propertyName != null && isFunctionProperty(internalName, method)) {
                generateMethodValue(classWriter, ast, method);
            } else if (!isAbstract && isReadOnlyProperty(internalName, method)) {
                // The property can be optional, but the class has it
                generateErrorMethod(classWriter, ast, methodInfo, "Cannot set property " + method.propertyName + " of "
                        + TypeConversionUtils.descriptorToTypeName("L" + internalName + ";") + " which has only a getter");
            } else if (methodInfo.isObjectMethod() && ClassHierarchyUtils.isInterface(compiler, method.owner)) {
                // Inherit Object's implementation only after looking for a declared implementation or bridge.
                continue;
            } else if (method.isOptional && method.propertyName != null) {
                generateOptionalProperty(classWriter, ast, method, optionalFieldTypes);
            } else if (method.isOptional && implementations.stream().anyMatch(candidate ->
                    compiler.getInterfaceAdapterResolver().narrowsParameters(methodInfo, candidate))) {
                throw getException(ast, "The implementation of " + method.name + " narrows a numeric argument");
            } else if (method.isOptional) {
                // The runtime knows by the synthetic method that the object does not have the member
                generateErrorMethod(classWriter, ast, methodInfo, method.name + " is not a function");
            } else if (!isAbstract && isAssertedLiteral) {
                generateErrorMethod(classWriter, ast, methodInfo, method.name + " is not a function");
            } else if (!isAbstract) {
                throw getException(ast, "Class " + internalName.replace('/', '.')
                        + " is not abstract and does not implement "
                        + TypeConversionUtils.toMethodText(methodInfo.methodName(), methodInfo.descriptor())
                        + " of " + method.owner.replace('/', '.'));
            }
        }
    }

    private void generateAccessor(
            ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo, MemberResolver.ResolvedField field)
            throws Swc4jByteCodeCompilerException {
        FieldInfo fieldInfo = field.fieldInfo();
        MemberResolver.ResolvedField storedField = field.getStoredField();
        String storedType = storedField.fieldInfo().descriptor();
        int fieldRef = classWriter.getConstantPool().addFieldRef(
                storedField.owner(), storedField.fieldInfo().name(), storedType);
        CodeBuilder code = createCodeBuilder(classWriter);
        code.aload(0);
        if (ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())) {
            String type = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).get(0);
            if (fieldInfo.isReadonly() || storedField.fieldInfo().isReadonly()) {
                generateErrorMethod(classWriter, ast, methodInfo,
                        "Cannot assign to read only property " + JvmNameUtils.decode(fieldInfo.name()) + " of "
                                + classWriter.getClassName().replace('/', '.'));
                return;
            }
            if (TypeConversionUtils.isPrimitiveType(storedType) && !TypeConversionUtils.isPrimitiveType(type)) {
                // The property of the interface is optional, but the field always has a value
                code.aload(1);
                List<Integer> presentBranches = List.of(code.getCurrentOffset());
                code.ifnonnull(0);
                generateTypeError(code, classWriter, "Cannot assign undefined to the property "
                        + JvmNameUtils.decode(fieldInfo.name()) + " of " + classWriter.getClassName().replace('/', '.')
                        + ", because its type is " + TypeConversionUtils.descriptorToTypeName(storedType));
                CodeGeneratorUtils.patchBranches(code, presentBranches);
            }
            CodeGeneratorUtils.loadParameter(code, 1, type);
            String primitive = TypeConversionUtils.getPrimitiveType(storedType);
            if (TypeConversionUtils.isNumericPrimitive(primitive) && !ArithmeticUtils.isFloatingPoint(primitive)
                    && !type.equals(storedType) && !compiler.getMemberResolver().isNumericWidening(type, storedType)) {
                ValueConversionUtils.convert(compiler, code, classWriter, ast, type, ConstantJavaType.LJAVA_LANG_OBJECT);
                var cp = classWriter.getConstantPool();
                code.ldc(cp.addString(JvmNameUtils.decode(fieldInfo.name())));
                code.ldc(cp.addClass(TypeConversionUtils.descriptorToInternalName(TypeConversionUtils.getWrapperType(primitive))));
                code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils",
                        "checkedWrite", "(Ljava/lang/Object;Ljava/lang/String;Ljava/lang/Class;)Ljava/lang/Object;"));
                ValueConversionUtils.convert(compiler, code, classWriter, ast, ConstantJavaType.LJAVA_LANG_OBJECT, storedType);
            } else {
                ValueConversionUtils.convert(compiler, code, classWriter, ast, type, fieldInfo.descriptor());
                ValueConversionUtils.convert(compiler, code, classWriter, ast, fieldInfo.descriptor(), storedType);
            }
            code.putfield(fieldRef);
            code.returnVoid();
        } else {
            code.getfield(fieldRef);
            if (TypeConversionUtils.isPrimitiveType(methodInfo.returnType())
                    && !TypeConversionUtils.isPrimitiveType(storedType)) {
                // A property that an object literal with a type assertion omits has no value yet
                code.dup();
                List<Integer> presentBranches = List.of(code.getCurrentOffset());
                code.ifnonnull(0);
                CodeGeneratorUtils.loadDefaultValue(code, methodInfo.returnType());
                CodeGeneratorUtils.generateReturn(code, compiler.getTypeResolver()
                        .createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
                CodeGeneratorUtils.patchBranches(code, presentBranches);
            }
            ForwardingUtils.generateReturn(
                    compiler, code, classWriter, ast, storedType, methodInfo.returnType());
        }
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast);
    }

    private void generateBridgeMethod(
            ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo, MethodInfo implementation)
            throws Swc4jByteCodeCompilerException {
        CodeBuilder code = createCodeBuilder(classWriter);
        code.aload(0);
        ForwardingUtils.generateCall(compiler, code, classWriter, ast, methodInfo, implementation,
                target -> code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                        classWriter.getClassName(), target.methodName(), target.descriptor())));
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                methodInfo.access().getAccessFlag() | ACC_BRIDGE_SYNTHETIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast);
    }

    /**
     * Generate the overload of a method for omitted arguments if the class inherits several ones or if it has another method
     * for this case.
     *
     * @return false if the inherited overload is the right one
     */
    private boolean generateDefaultOverload(
            ClassWriter classWriter, ISwc4jAst ast, JavaTypeInfo typeInfo, InheritedMethod method)
            throws Swc4jByteCodeCompilerException {
        if (ClassHierarchyUtils.isInterface(compiler, method.owner)) {
            MethodInfo overload = method.methodInfo;
            if (!classWriter.isInterface() && !classWriter.hasMethod(overload.methodName(), overload.descriptor())) {
                // Forward the short signature directly, before the interface fills omitted arguments with null.
                Optional<MethodInfo> target = findImplementation(overload, getImplementations(
                        typeInfo.getInternalName(), method.name).stream().filter(candidate ->
                        candidate.isVarArgs() || candidate.isDefaultOverload()
                                && candidate.getParameterDescriptor().equals(overload.getParameterDescriptor())));
                if (target.isPresent() && !getKey(target.get()).equals(getKey(overload))) {
                    generateBridgeMethod(classWriter, ast, overload, target.get());
                    return true;
                }
                MemberResolver.ResolvedField field = compiler.getMemberResolver().findField(typeInfo.getInternalName(), method.name);
                if (field != null && !field.fieldInfo().isStatic() && getFunctionInfo(field.fieldInfo().descriptor()) != null) {
                    generateDefaultOverload(compiler, classWriter, ast, overload, false, field);
                    return true;
                }
            }
            // The overload of an interface calls the full method, which decides about its missing arguments
            generateDefaultOverloads(classWriter, ast, typeInfo.getInternalName());
            return true;
        }
        MethodInfo methodInfo = method.methodInfo;
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        MethodInfo override = typeInfo.getMethodOverloads(method.name).stream().filter(candidate ->
                        candidate.isDefaultOverload() && !candidate.isStatic() && ScoreUtils
                                .parseParameterDescriptors(candidate.descriptor()).size() == paramTypes.size()
                                && isImplementation(candidate, methodInfo))
                .findFirst().orElse(null);
        if (override == null) {
            return false;
        }
        List<String> types = ScoreUtils.parseParameterDescriptors(override.descriptor());
        List<String> fullTypes = ScoreUtils.parseParameterDescriptors(methodInfo.signature().fullDescriptor());
        boolean isUndefinedPossible = IntStream.range(0, types.size()).anyMatch(i ->
                TypeConversionUtils.isPrimitiveType(types.get(i))
                        && !TypeConversionUtils.isPrimitiveType(paramTypes.get(i)));
        if (isUndefinedPossible && fullTypes.subList(paramTypes.size(), fullTypes.size()).stream()
                .noneMatch(TypeConversionUtils::isPrimitiveType)) {
            // The other arguments can be undefined, too, which the full method checks
            generateDefaultOverload(compiler, classWriter, ast, methodInfo, false);
        } else {
            generateBridgeMethod(classWriter, ast, methodInfo, override);
        }
        return true;
    }

    /**
     * Generate the overloads for omitted arguments that a type inherits from several interfaces of which none extends the
     * other, because the JVM does not select one of them.
     *
     * @param classWriter  the class writer
     * @param ast          the declaration for messages
     * @param internalName the internal name of the class or the interface
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void generateDefaultOverloads(ClassWriter classWriter, ISwc4jAst ast, String internalName)
            throws Swc4jByteCodeCompilerException {
        Map<String, List<DefaultOverload>> overloads = new LinkedHashMap<>();
        Set<String> implementedKeys = new HashSet<>();
        Deque<String> pendingTypes = new ArrayDeque<>(List.of(internalName));
        Set<String> visitedTypes = new HashSet<>();
        while (!pendingTypes.isEmpty()) {
            String owner = pendingTypes.remove();
            JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
            if (!visitedTypes.add(owner) || typeInfo == null || !typeInfo.isDeclaredInTypeScript()) {
                continue;
            }
            typeInfo.getMethods().forEach((name, methodInfos) -> methodInfos.stream()
                    .filter(methodInfo -> !methodInfo.isStatic() && !methodInfo.isAbstract()).forEach(methodInfo -> {
                        if (typeInfo.isInterface() && !owner.equals(internalName)) {
                            overloads.computeIfAbsent(getKey(methodInfo), key -> new ArrayList<>())
                                    .add(new DefaultOverload(
                                            owner, methodInfo, hasRestParameter(typeInfo, name, methodInfo)));
                        } else {
                            implementedKeys.add(getKey(methodInfo));
                        }
                    }));
            pendingTypes.addAll(ClassHierarchyUtils.getSuperTypes(compiler, owner));
        }
        for (Map.Entry<String, List<DefaultOverload>> entry : overloads.entrySet()) {
            List<DefaultOverload> candidates = entry.getValue();
            List<DefaultOverload> specificCandidates = candidates.stream().filter(candidate -> candidates.stream().noneMatch(
                    otherCandidate -> !otherCandidate.owner.equals(candidate.owner) && ClassHierarchyUtils.isAssignable(
                            compiler, "L" + otherCandidate.owner + ";", "L" + candidate.owner + ";"))).toList();
            MethodInfo methodInfo = candidates.get(0).methodInfo;
            if (specificCandidates.size() > 1 && !implementedKeys.contains(entry.getKey())
                    && !classWriter.hasMethod(methodInfo.methodName(), methodInfo.descriptor())) {
                generateDefaultOverload(compiler, classWriter, ast,
                        specificCandidates.get(0).methodInfo, specificCandidates.get(0).isVarArgs);
            }
        }
    }

    /**
     * The fields name and message of an error replace the properties of the superclass.
     */
    private void generateErrorAccessors(ClassWriter classWriter, ISwc4jAst ast, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        if (!ClassHierarchyUtils.isAssignable(compiler, "L" + typeInfo.getInternalName() + ";",
                "Lcom/caoccao/swc4j/exceptions/JsError;")) {
            return;
        }
        for (String name : List.of("message", "name")) {
            FieldInfo fieldInfo = typeInfo.getField(name);
            String getterName = JvmNameUtils.getGetterName(name, false);
            if (fieldInfo != null && !fieldInfo.isStatic() && fieldInfo.inheritedField() == null
                    && ConstantJavaType.LJAVA_LANG_STRING.equals(fieldInfo.descriptor())
                    && typeInfo.getMethodOverloads(getterName).isEmpty()) {
                MethodInfo getter = new MethodInfo(getterName, ConstantJavaDescriptor.__LJAVA_LANG_STRING,
                        ConstantJavaType.LJAVA_LANG_STRING, false, false);
                generateAccessor(classWriter, ast, getter,
                        new MemberResolver.ResolvedField(typeInfo.getInternalName(), fieldInfo));
            }
        }
    }

    /**
     * Generate a method that throws a TypeError.
     */
    private void generateErrorMethod(ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo, String message)
            throws Swc4jByteCodeCompilerException {
        CodeBuilder code = new CodeBuilder();
        generateTypeError(code, classWriter, message);
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_SYNTHETIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast, null);
    }

    /**
     * Generate a method that calls the function in a field.
     */
    private void generateFunctionCall(
            ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo, MemberResolver.ResolvedField field)
            throws Swc4jByteCodeCompilerException {
        String functionType = field.fieldInfo().descriptor();
        MethodInfo functionInfo = getFunctionInfo(functionType);
        CodeBuilder code = createCodeBuilder(classWriter);
        code.aload(0);
        code.getfield(classWriter.getConstantPool().addFieldRef(field.owner(), field.fieldInfo().name(), functionType));
        ForwardingUtils.generateCall(compiler, code, classWriter, ast, methodInfo, functionInfo,
                target -> CallUtils.generateInterfaceCall(
                        code, classWriter, TypeConversionUtils.descriptorToInternalName(functionType),
                        target.methodName(), target.descriptor()));
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast);
    }

    /**
     * Generate a method of the index signature of an interface for a class that has an index signature itself.
     */
    private void generateIndexAccessor(ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo)
            throws Swc4jByteCodeCompilerException {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        boolean isGetter = paramTypes.size() == 1;
        CodeBuilder code = createCodeBuilder(classWriter);
        var localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        code.aload(0);
        int[] slots = paramTypes.stream().mapToInt(localVariableTable::allocateTemporary).toArray();
        for (int i = 0; i < slots.length; i++) {
            CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
            ValueConversionUtils.convert(
                    compiler, code, classWriter, ast, paramTypes.get(i), ConstantJavaType.LJAVA_LANG_OBJECT);
        }
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils", isGetter ? "getMember" : "setMember",
                isGetter ? "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"
                        : "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V"));
        if (isGetter) {
            ValueConversionUtils.convertElement(compiler, code, classWriter, ast, methodInfo.returnType());
        }
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast);
    }

    /**
     * Forward the inherited entry with default argument masks to the overriding method.
     * The ordinary descriptors may coincide even when only the base method has defaults.
     */
    private void generateMaskedBridgeMethod(
            ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo, MethodInfo implementation)
            throws Swc4jByteCodeCompilerException {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<String> types = ScoreUtils.parseParameterDescriptors(implementation.descriptor());
        if (!methodInfo.hasMaskedOverload() || methodInfo.isVarArgs() || implementation.isVarArgs()) {
            return;
        }
        CodeBuilder code = createCodeBuilder(classWriter);
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        int[] slots = paramTypes.stream().mapToInt(localVariableTable::allocateTemporary).toArray();
        int[] maskSlots = new int[DefaultMaskUtils.getMaskCount(paramTypes.size())];
        for (int i = 0; i < maskSlots.length; i++) {
            maskSlots[i] = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        }
        String maskedName = DefaultMaskUtils.getMaskedName(methodInfo.methodName());
        String maskedDescriptor = methodInfo.descriptor().replace(")",
                DefaultMaskUtils.getMaskedParameters(false, paramTypes.size()) + ")");
        if (!implementation.hasMaskedOverload()) {
            // A required primitive has no representation for undefined. Only defer to the
            // inherited defaults if that particular argument was omitted.
            List<Integer> omitted = new ArrayList<>();
            for (int index : methodInfo.signature().defaultParameters()) {
                if (index < types.size() && TypeConversionUtils.isPrimitiveType(types.get(index))) {
                    code.iload(maskSlots[index / DefaultMaskUtils.MASK_SIZE]);
                    CodeGeneratorUtils.loadInt(code, classWriter, DefaultMaskUtils.getBit(index));
                    code.iand();
                    omitted.add(code.getCurrentOffset());
                    code.ifne(0);
                }
            }
            if (!omitted.isEmpty()) {
                var present = CodeGeneratorUtils.generateGoto(code);
                CodeGeneratorUtils.patchBranches(code, omitted);
                code.aload(0);
                for (int i = 0; i < slots.length; i++) {
                    CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
                }
                for (int slot : maskSlots) {
                    code.iload(slot);
                }
                code.invokespecial(classWriter.getConstantPool().addMethodRef(
                        ClassHierarchyUtils.getSuperClass(compiler, classWriter.getClassName()), maskedName, maskedDescriptor));
                CodeGeneratorUtils.generateReturn(code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
                CodeGeneratorUtils.patchBranches(code, present);
            }
        }
        code.aload(0);
        for (int i = 0; i < types.size(); i++) {
            List<Integer> endBranches = List.of();
            if (methodInfo.signature().defaultParameters().contains(i)) {
                code.iload(maskSlots[i / DefaultMaskUtils.MASK_SIZE]);
                CodeGeneratorUtils.loadInt(code, classWriter, DefaultMaskUtils.getBit(i));
                code.iand();
                List<Integer> presentBranches = List.of(code.getCurrentOffset());
                code.ifeq(0);
                CodeGeneratorUtils.loadDefaultValue(code, types.get(i));
                endBranches = CodeGeneratorUtils.generateGoto(code);
                CodeGeneratorUtils.patchBranches(code, presentBranches);
            }
            CodeGeneratorUtils.loadParameter(code, slots[i], paramTypes.get(i));
            ValueConversionUtils.convert(compiler, code, classWriter, ast, paramTypes.get(i), types.get(i));
            CodeGeneratorUtils.patchBranches(code, endBranches);
        }
        MethodInfo target = implementation;
        if (implementation.hasMaskedOverload()) {
            target = CallUtils.generateDefaultMasks(code, classWriter, implementation,
                    new int[DefaultMaskUtils.getMaskCount(types.size())], maskSlots);
        }
        code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                classWriter.getClassName(), target.methodName(), target.descriptor()));
        ForwardingUtils.generateReturn(
                compiler, code, classWriter, ast, target.returnType(), methodInfo.returnType());
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                methodInfo.access().getAccessFlag() | ACC_BRIDGE_SYNTHETIC,
                maskedName, maskedDescriptor, ast);
    }

    /**
     * Generate an accessor whose value is a method of the class.
     */
    private void generateMethodValue(ClassWriter classWriter, ISwc4jAst ast, InheritedMethod method)
            throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo;
        if (ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())) {
            generateErrorMethod(classWriter, ast, methodInfo,
                    "Cannot assign to " + method.propertyName + ", because it is a method of the class");
            return;
        }
        var cp = classWriter.getConstantPool();
        String methodValueClass = "com/caoccao/swc4j/compiler/jdk17/ast/utils/MethodValue";
        CodeBuilder code = createCodeBuilder(classWriter);
        code.newInstance(cp.addClass(methodValueClass));
        code.dup();
        code.aload(0);
        code.ldc(cp.addString(method.propertyName));
        code.invokespecial(cp.addMethodRef(
                methodValueClass, ConstantJavaMethod.METHOD_INIT, "(Ljava/lang/Object;Ljava/lang/String;)V"));
        ForwardingUtils.generateReturn(
                compiler, code, classWriter, ast, ConstantJavaType.LJAVA_LANG_OBJECT, methodInfo.returnType());
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast);
    }

    /**
     * Generate the optional members of an interface for a class that does not have them, such as the class of an
     * arrow function.
     *
     * @param classWriter   the class writer
     * @param ast           the AST node to report an error at
     * @param interfaceName the internal name of the interface
     * @throws Swc4jByteCodeCompilerException if a method cannot be generated
     */
    public void generateOptionalMethods(ClassWriter classWriter, ISwc4jAst ast, String interfaceName)
            throws Swc4jByteCodeCompilerException {
        Map<String, InheritedMethod> methods = new LinkedHashMap<>();
        collectMethods(ast, interfaceName, methods, new HashSet<>());
        generateDefaultOverloads(classWriter, ast, interfaceName);
        Map<String, String> optionalFieldTypes = new HashMap<>();
        for (InheritedMethod method : methods.values()) {
            if (method.isOptional && method.propertyName != null) {
                generateOptionalProperty(classWriter, ast, method, optionalFieldTypes);
            } else if (method.isOptional) {
                generateErrorMethod(classWriter, ast, method.methodInfo, method.name + " is not a function");
            }
        }
    }

    /**
     * Generate an accessor of an optional property that a class does not mention. The value has a field of its own, because
     * the program can assign it later. Inherited accessors can have different descriptors after erasure, but all
     * of them must reference the same field with its declared descriptor.
     */
    private void generateOptionalProperty(
            ClassWriter classWriter, ISwc4jAst ast, InheritedMethod method, Map<String, String> optionalFieldTypes)
            throws Swc4jByteCodeCompilerException {
        MethodInfo methodInfo = method.methodInfo;
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        String accessorType = paramTypes.isEmpty() ? methodInfo.returnType() : paramTypes.get(0);
        var owner = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(classWriter.getClassName());
        String fieldName = owner != null && owner.getField(method.propertyName) != null
                ? JvmNameUtils.getOptionalFieldName(method.propertyName) : JvmNameUtils.encode(method.propertyName);
        String fieldType = optionalFieldTypes.computeIfAbsent(fieldName, name -> {
            classWriter.addField(MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_SYNTHETIC, name, accessorType);
            return accessorType;
        });
        int fieldRef = classWriter.getConstantPool().addFieldRef(classWriter.getClassName(), fieldName, fieldType);
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        if (paramTypes.isEmpty()) {
            code.getfield(fieldRef);
            ForwardingUtils.generateReturn(compiler, code, classWriter, ast, fieldType, accessorType);
        } else {
            CodeGeneratorUtils.loadParameter(code, 1, accessorType);
            ValueConversionUtils.convert(compiler, code, classWriter, ast, accessorType, fieldType);
            code.putfield(fieldRef);
            code.aload(0);
            code.ldc(classWriter.getConstantPool().addString(method.propertyName));
            var parameter = methodInfo.signature().getParameterTypeInfo(0);
            if (parameter != null && parameter.isUndefinedOnly()) {
                code.aload(1);
            } else {
                code.aload(0);
            }
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils", "markPresent",
                    "(Ljava/lang/Object;Ljava/lang/String;Ljava/lang/Object;)V"));
            code.returnVoid();
        }
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_SYNTHETIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast, null);
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the method of the functional interface that is the type of a field.
     */
    private MethodInfo getFunctionInfo(String type) {
        var samInfo = !TypeConversionUtils.isObjectDescriptor(type) ? null
                : compiler.getMemory().getScopedFunctionalInterfaceRegistry()
                .getSamMethodInfo(TypeConversionUtils.descriptorToInternalName(type));
        return samInfo == null ? null : new MethodInfo(samInfo.methodName(), samInfo.methodDescriptor(),
                samInfo.returnType(), false, samInfo.isVarArgs());
    }

    private List<MethodInfo> getImplementations(String internalName, String name) {
        // The overload of an interface for omitted arguments calls the method, so it does not implement it
        return compiler.getMemberResolver().getMethods(internalName, name).stream()
                .filter(method -> !method.methodInfo().isDefaultOverload()
                        || !ClassHierarchyUtils.isInterface(compiler, method.owner()))
                .map(MemberResolver.ResolvedMethod::methodInfo)
                .filter(candidate -> !candidate.isAbstract() && !candidate.isStatic()
                        && candidate.access() == MemberAccess.PUBLIC).toList();
    }

    private String getOverrideProblem(MethodInfo methodInfo, MethodInfo inheritedMethod) {
        if (inheritedMethod.access() == MemberAccess.PRIVATE || inheritedMethod.isDefaultOverload()
                || !methodInfo.getParameterDescriptor().equals(inheritedMethod.getParameterDescriptor())) {
            return null;
        }
        if (methodInfo.isStatic() != inheritedMethod.isStatic()) {
            return methodInfo.isStatic() ? "it is static" : "the other one is static";
        }
        if (methodInfo.access() != MemberAccess.PUBLIC && inheritedMethod.access() == MemberAccess.PUBLIC
                || methodInfo.access() == MemberAccess.PRIVATE) {
            return "its access is weaker";
        }
        if (compiler.getInterfaceAdapterResolver().narrowsParameters(inheritedMethod, methodInfo)) {
            return "its parameters narrow a numeric argument";
        }
        String type = methodInfo.returnType();
        String inheritedType = inheritedMethod.returnType();
        return ConstantJavaType.ABBR_VOID.equals(inheritedType) || type.equals(inheritedType)
                || !ConstantJavaType.ABBR_VOID.equals(type)
                && (compiler.getMemberResolver().isConvertible(type, inheritedType)
                || compiler.getInterfaceAdapterResolver().isStructurallyConvertible(type, inheritedType))
                || ConstantJavaType.ABBR_VOID.equals(type) && !TypeConversionUtils.isPrimitiveType(inheritedType)
                ? null : "its result " + TypeConversionUtils.descriptorToTypeName(type) + " does not fit "
                + TypeConversionUtils.descriptorToTypeName(inheritedType);
    }

    /**
     * Get the accessor of a class for a property, which can have another name in the class file.
     */
    private Optional<MethodInfo> getPropertyImplementation(String internalName, InheritedMethod method) {
        MemberResolver.ResolvedProperty property = method.propertyName == null ? null
                : compiler.getMemberResolver().findProperty(internalName, method.propertyName);
        MethodInfo accessor = property == null ? null : ConstantJavaType.ABBR_VOID.equals(method.methodInfo.returnType())
                ? property.propertyInfo().setter() : property.propertyInfo().getter();
        return Optional.ofNullable(accessor).filter(candidate -> !candidate.isAbstract() && !candidate.isStatic());
    }

    /**
     * Is a method an accessor of a property with a function type, for which a class has a method.
     */
    private boolean isFunctionProperty(String internalName, InheritedMethod method) {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(method.methodInfo.descriptor());
        MethodInfo functionInfo =
                getFunctionInfo(paramTypes.isEmpty() ? method.methodInfo.returnType() : paramTypes.get(0));
        return functionInfo != null && getImplementations(internalName, method.propertyName).stream().anyMatch(
                candidate -> ForwardingUtils.isForwardable(
                        compiler, ScoreUtils.parseParameterDescriptors(functionInfo.descriptor()),
                        functionInfo.returnType(), candidate));
    }

    /**
     * Check if a method can implement an inherited one. As in TypeScript, it can have fewer parameters.
     */
    private boolean isImplementation(MethodInfo implementation, MethodInfo methodInfo) {
        List<String> types = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        // An accessor has to use the value
        boolean isAccessor = !implementation.methodName().equals(methodInfo.methodName());
        return !implementation.isStatic() && !implementation.isAbstract()
                && implementation.access() != MemberAccess.PRIVATE
                && !(isAccessor && types.size() != ScoreUtils.parseParameterDescriptors(implementation.descriptor()).size())
                && ForwardingUtils.isForwardable(compiler, types, methodInfo.returnType(), implementation);
    }

    /**
     * Is a method the setter of a property for which a class only has a getter.
     */
    private boolean isReadOnlyProperty(String internalName, InheritedMethod method) {
        if (method.propertyName == null || !ConstantJavaType.ABBR_VOID.equals(method.methodInfo.returnType())) {
            return false;
        }
        MemberResolver.ResolvedProperty property =
                compiler.getMemberResolver().findProperty(internalName, method.propertyName);
        MethodInfo getter = property == null ? null : property.propertyInfo().getter();
        return getter != null && !getter.isStatic() && !getter.isAbstract();
    }

    /**
     * An overload for omitted arguments that an interface has.
     *
     * @param owner      the internal name of the interface
     * @param methodInfo the overload
     * @param isVarArgs  true if the last parameter of the full method is a rest parameter
     */
    private record DefaultOverload(String owner, MethodInfo methodInfo, boolean isVarArgs) {
    }

    /**
     * A method that a class has or inherits.
     *
     * @param owner        the internal name of the class or the interface that declares it
     * @param name         the name in the source code
     * @param methodInfo   the method
     * @param propertyName the name of the property whose accessor the method is, or null
     * @param isOptional   true for an optional member of an interface
     * @param isFinal      true if no class can override it
     */
    private record InheritedMethod(
            String owner,
            String name,
            MethodInfo methodInfo,
            String propertyName,
            boolean isOptional,
            boolean isFinal) {
    }
}
