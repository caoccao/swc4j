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
    private void collectMethods(String owner, Map<String, InheritedMethod> methods, Set<String> visited) {
        if (!visited.add(owner)) {
            return;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            for (Map.Entry<String, List<MethodInfo>> entry : typeInfo.getMethods().entrySet()) {
                for (MethodInfo methodInfo : entry.getValue()) {
                    if (!methodInfo.isStatic() && methodInfo.access() != MemberAccess.PRIVATE
                            && !ConstantJavaMethod.METHOD_INIT.equals(methodInfo.methodName())) {
                        methods.putIfAbsent(getKey(methodInfo), new InheritedMethod(
                                owner, entry.getKey(), methodInfo, typeInfo.isOptionalMethod(methodInfo), false));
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
                            owner, method.getName(), MemberResolver.toMethodInfo(method), false, Modifier.isFinal(modifiers)));
                }
            }
        }
        for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, owner)) {
            collectMethods(superType, methods, visited);
        }
        if (!ClassHierarchyUtils.isInterface(compiler, owner)) {
            collectMethods(ConstantJavaType.JAVA_LANG_OBJECT, methods, visited);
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
        return functionInfo != null && ForwardingUtils.isForwardable(compiler,
                ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()), methodInfo.returnType(), functionInfo)
                ? field : null;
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
        String internalName = typeInfo.getInternalName();
        checkFinalMethods(ast, typeInfo);
        checkOverrides(ast, typeInfo);
        generateErrorAccessors(classWriter, ast, typeInfo);
        Map<String, InheritedMethod> methods = new LinkedHashMap<>();
        collectMethods(internalName, methods, new HashSet<>());
        // A method with the same descriptor overrides exactly this inherited one
        Set<String> inheritedKeys = new HashSet<>();
        Map<String, InheritedMethod> inheritedMethods = new LinkedHashMap<>();
        for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, internalName)) {
            collectMethods(superType, inheritedMethods, new HashSet<>(Set.of(internalName)));
        }
        collectMethods(ConstantJavaType.JAVA_LANG_OBJECT, inheritedMethods, new HashSet<>(Set.of(internalName)));
        inheritedMethods.values().stream().filter(method -> !method.methodInfo.isDefaultOverload())
                .forEach(method -> inheritedKeys.add(getKey(method.methodInfo)));
        for (Map.Entry<String, InheritedMethod> entry : methods.entrySet()) {
            InheritedMethod method = entry.getValue();
            MethodInfo methodInfo = method.methodInfo;
            if (method.owner.equals(internalName) || method.isFinal) {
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
                }
                continue;
            }
            List<MethodInfo> implementations = Stream.of(method.name, getPropertyName(method.name))
                    .flatMap(name -> getImplementations(internalName, name).stream()).toList();
            if (implementations.stream().anyMatch(candidate -> getKey(candidate).equals(getKey(methodInfo)))) {
                continue;
            }
            Optional<MethodInfo> implementation = findImplementation(methodInfo, implementations.stream());
            MemberResolver.ResolvedField field;
            if (implementation.isPresent()) {
                generateBridgeMethod(classWriter, ast, methodInfo, implementation.get());
            } else if ((field = findPropertyField(typeInfo, methodInfo)) != null) {
                generateAccessor(classWriter, ast, methodInfo, field);
            } else if ((field = findFunctionField(typeInfo, method.name, methodInfo)) != null) {
                generateFunctionCall(classWriter, ast, methodInfo, field);
            } else if (method.isOptional) {
                generateDefaultMethod(classWriter, ast, methodInfo);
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
            CodeGeneratorUtils.loadParameter(code, 1, type);
            ValueConversionUtils.convert(compiler, code, classWriter, ast, type, fieldInfo.descriptor());
            ValueConversionUtils.convert(compiler, code, classWriter, ast, fieldInfo.descriptor(), storedType);
            code.putfield(fieldRef);
            code.returnVoid();
        } else {
            code.getfield(fieldRef);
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
        ForwardingUtils.generateArguments(compiler, code, classWriter, ast,
                ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()), implementation);
        code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                classWriter.getClassName(), implementation.methodName(), implementation.descriptor()));
        ForwardingUtils.generateReturn(
                compiler, code, classWriter, ast, implementation.returnType(), methodInfo.returnType());
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                methodInfo.access().getAccessFlag() | ACC_BRIDGE_SYNTHETIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast);
    }

    /**
     * Generate the implementation of an optional member that a class does not have.
     */
    private void generateDefaultMethod(ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo)
            throws Swc4jByteCodeCompilerException {
        CodeBuilder code = new CodeBuilder();
        if (!ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())) {
            CodeGeneratorUtils.loadDefaultValue(code, methodInfo.returnType());
        }
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(methodInfo.returnType()));
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast, null);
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
        ForwardingUtils.generateArguments(compiler, code, classWriter, ast,
                ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()), functionInfo);
        CallUtils.generateInterfaceCall(code, classWriter, TypeConversionUtils.descriptorToInternalName(functionType),
                functionInfo.methodName(), functionInfo.descriptor());
        ForwardingUtils.generateReturn(
                compiler, code, classWriter, ast, functionInfo.returnType(), methodInfo.returnType());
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
        collectMethods(interfaceName, methods, new HashSet<>());
        for (InheritedMethod method : methods.values()) {
            if (method.isOptional) {
                generateDefaultMethod(classWriter, ast, method.methodInfo);
            }
        }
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
        return compiler.getMemberResolver().getMethods(internalName, name).stream()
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
        String type = methodInfo.returnType();
        String inheritedType = inheritedMethod.returnType();
        return ConstantJavaType.ABBR_VOID.equals(inheritedType) || type.equals(inheritedType)
                || !ConstantJavaType.ABBR_VOID.equals(type)
                && compiler.getMemberResolver().isConvertible(type, inheritedType)
                || ConstantJavaType.ABBR_VOID.equals(type) && !TypeConversionUtils.isPrimitiveType(inheritedType)
                ? null : "its result " + TypeConversionUtils.descriptorToTypeName(type) + " does not fit "
                + TypeConversionUtils.descriptorToTypeName(inheritedType);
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
     * A method that a class has or inherits.
     *
     * @param owner      the internal name of the class or the interface that declares it
     * @param name       the name in the source code
     * @param methodInfo the method
     * @param isOptional true for an optional member of an interface
     * @param isFinal    true if no class can override it
     */
    private record InheritedMethod(
            String owner, String name, MethodInfo methodInfo, boolean isOptional, boolean isFinal) {
    }
}
