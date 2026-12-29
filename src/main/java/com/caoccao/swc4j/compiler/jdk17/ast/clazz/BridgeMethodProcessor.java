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

import com.caoccao.swc4j.ast.clazz.Swc4jAstClass;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;
import com.caoccao.swc4j.utils.StringUtils;

import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.*;
import java.util.stream.Stream;

/**
 * Checks that a class implements the abstract methods of its super types. A method that overrides an abstract one
 * with other types gets a bridge method, and a field that implements a property of an interface gets its accessors.
 * An optional member of an interface that the class does not have gets a method that returns nothing.
 */
public final class BridgeMethodProcessor {
    private static final int ACC_PUBLIC_BRIDGE_SYNTHETIC = 0x1041;
    private final ByteCodeCompiler compiler;

    /**
     * Constructs a new BridgeMethodProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public BridgeMethodProcessor(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private static String getPropertyName(String accessorName) {
        int prefixLength = accessorName.startsWith("get") || accessorName.startsWith("set") ? 3
                : accessorName.startsWith("is") ? 2 : 0;
        return prefixLength == 0 || accessorName.length() == prefixLength ? accessorName
                : Character.toLowerCase(accessorName.charAt(prefixLength)) + accessorName.substring(prefixLength + 1);
    }

    private static boolean isObjectMethod(Method method) {
        try {
            return Modifier.isPublic(Object.class.getMethod(method.getName(), method.getParameterTypes()).getModifiers());
        } catch (NoSuchMethodException e) {
            return false;
        }
    }

    private void collectAbstractMethods(
            String owner, Map<String, MemberResolver.ResolvedMethod> abstractMethods, Set<String> visited) {
        if (!visited.add(owner)) {
            return;
        }
        List<MethodInfo> methodInfos = new ArrayList<>();
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            typeInfo.getMethods().values().forEach(methodInfos::addAll);
        } else {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
            if (clazz != null) {
                for (Method method : clazz.getMethods()) {
                    if (Modifier.isAbstract(method.getModifiers()) && !isObjectMethod(method)) {
                        methodInfos.add(MemberResolver.toMethodInfo(method));
                    }
                }
            }
        }
        for (MethodInfo methodInfo : methodInfos) {
            if (methodInfo.isAbstract()) {
                abstractMethods.putIfAbsent(methodInfo.methodName() + methodInfo.descriptor(),
                        new MemberResolver.ResolvedMethod(owner, methodInfo, false));
            }
        }
        for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, owner)) {
            collectAbstractMethods(superType, abstractMethods, visited);
        }
    }

    private CodeBuilder createCodeBuilder(ClassWriter classWriter) {
        compiler.getMemory().resetCompilationContext(false);
        return MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
    }

    private MemberResolver.ResolvedField findPropertyField(JavaTypeInfo typeInfo, MethodInfo methodInfo) {
        for (JavaTypeInfo owner = typeInfo; owner != null && owner.isDeclaredInTypeScript(); ) {
            for (Map.Entry<String, FieldInfo> entry : owner.getFields().entrySet()) {
                FieldInfo fieldInfo = entry.getValue();
                String name = StringUtils.capitalize(entry.getKey());
                boolean isGetter = methodInfo.descriptor().startsWith("()")
                        && Set.of("get" + name, "is" + name, entry.getKey()).contains(methodInfo.methodName())
                        && isConvertible(fieldInfo.descriptor(), methodInfo.returnType());
                boolean isSetter = ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())
                        && methodInfo.methodName().equals("set" + name)
                        && ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).size() == 1;
                if ((isGetter || isSetter) && !fieldInfo.isStatic() && fieldInfo.access() == MemberAccess.PUBLIC) {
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
     * Generate the bridge methods and the accessors of a class.
     *
     * @param classWriter the class writer
     * @param clazz       the class
     * @param typeInfo    the type of the class
     * @throws Swc4jByteCodeCompilerException if a class that is not abstract does not implement a method
     */
    public void generate(ClassWriter classWriter, Swc4jAstClass clazz, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        String internalName = typeInfo.getInternalName();
        Map<String, MemberResolver.ResolvedMethod> abstractMethods = new LinkedHashMap<>();
        collectAbstractMethods(internalName, abstractMethods, new HashSet<>());
        for (MemberResolver.ResolvedMethod abstractMethod : abstractMethods.values()) {
            MethodInfo methodInfo = abstractMethod.methodInfo();
            if (abstractMethod.owner().equals(internalName)) {
                continue; // The class is abstract
            }
            // The accessor of a class has the name of its property
            List<MethodInfo> implementations = Stream.of(methodInfo.methodName(), getPropertyName(methodInfo.methodName()))
                    .flatMap(name -> compiler.getMemberResolver().getMethods(internalName, name).stream())
                    .map(MemberResolver.ResolvedMethod::methodInfo)
                    .filter(implementation -> !implementation.isAbstract() && !implementation.isStatic()
                            && implementation.access() == MemberAccess.PUBLIC).toList();
            if (implementations.stream().anyMatch(
                    implementation -> implementation.methodName().equals(methodInfo.methodName())
                            && implementation.descriptor().equals(methodInfo.descriptor()))) {
                continue;
            }
            Optional<MethodInfo> implementation =
                    implementations.stream().filter(candidate -> isImplementation(candidate, methodInfo))
                            .max(Comparator.comparingInt(candidate ->
                                    ScoreUtils.parseParameterDescriptors(candidate.descriptor()).size()));
            if (implementation.isPresent()) {
                generateBridgeMethod(classWriter, clazz, methodInfo, implementation.get());
                continue;
            }
            MemberResolver.ResolvedField field = findPropertyField(typeInfo, methodInfo);
            if (field != null) {
                generateAccessor(classWriter, clazz, methodInfo, field);
            } else if (isOptional(abstractMethod)) {
                generateDefaultMethod(classWriter, clazz, methodInfo);
            } else if (!clazz.isAbstract()) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), clazz,
                        "Class " + internalName.replace('/', '.') + " is not abstract and does not implement "
                                + methodInfo.methodName() + methodInfo.descriptor() + " of "
                                + abstractMethod.owner().replace('/', '.'));
            }
        }
    }

    private void generateAccessor(
            ClassWriter classWriter,
            Swc4jAstClass clazz,
            MethodInfo methodInfo,
            MemberResolver.ResolvedField field) throws Swc4jByteCodeCompilerException {
        FieldInfo fieldInfo = field.fieldInfo();
        int fieldRef = classWriter.getConstantPool().addFieldRef(field.owner(), fieldInfo.name(), fieldInfo.descriptor());
        CodeBuilder code = createCodeBuilder(classWriter);
        code.aload(0);
        if (ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())) {
            String type = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).get(0);
            loadParameter(code, type);
            ValueConversionUtils.convert(compiler, code, classWriter, clazz, type, fieldInfo.descriptor());
            code.putfield(fieldRef);
        } else {
            code.getfield(fieldRef);
            ValueConversionUtils.convert(
                    compiler, code, classWriter, clazz, fieldInfo.descriptor(), methodInfo.returnType());
            generateReturn(code, methodInfo.returnType());
        }
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), clazz);
    }

    private void generateBridgeMethod(
            ClassWriter classWriter,
            Swc4jAstClass clazz,
            MethodInfo methodInfo,
            MethodInfo implementation) throws Swc4jByteCodeCompilerException {
        CodeBuilder code = createCodeBuilder(classWriter);
        code.aload(0);
        List<String> types = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(implementation.descriptor());
        // An implementation can ignore the last parameters
        for (int i = 0; i < targetTypes.size(); i++) {
            loadParameter(code, types.get(i));
            ValueConversionUtils.convert(compiler, code, classWriter, clazz, types.get(i), targetTypes.get(i));
        }
        code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                classWriter.getClassName(), implementation.methodName(), implementation.descriptor()));
        if (ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())) {
            code.discardTo(0);
        } else {
            if (ConstantJavaType.ABBR_VOID.equals(implementation.returnType())) {
                code.aconst_null();
            } else {
                ValueConversionUtils.convert(
                        compiler, code, classWriter, clazz, implementation.returnType(), methodInfo.returnType());
            }
            generateReturn(code, methodInfo.returnType());
        }
        MethodGenerationUtils.addMethod(compiler, classWriter, code, ACC_PUBLIC_BRIDGE_SYNTHETIC,
                methodInfo.methodName(), methodInfo.descriptor(), clazz);
    }

    private void generateDefaultMethod(ClassWriter classWriter, ISwc4jAst ast, MethodInfo methodInfo)
            throws Swc4jByteCodeCompilerException {
        CodeBuilder code = new CodeBuilder();
        if (!ConstantJavaType.ABBR_VOID.equals(methodInfo.returnType())) {
            CodeGeneratorUtils.loadDefaultValue(code, methodInfo.returnType());
        }
        generateReturn(code, methodInfo.returnType());
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                methodInfo.methodName(), methodInfo.descriptor(), ast, null);
    }

    /**
     * Generate the optional methods of an interface for a class that implements none of them. They return null, zero
     * or false.
     *
     * @param classWriter   the class writer
     * @param ast           the AST node to report an error at
     * @param interfaceName the internal name of the interface
     * @throws Swc4jByteCodeCompilerException if a method cannot be generated
     */
    public void generateOptionalMethods(ClassWriter classWriter, ISwc4jAst ast, String interfaceName)
            throws Swc4jByteCodeCompilerException {
        Map<String, MemberResolver.ResolvedMethod> abstractMethods = new LinkedHashMap<>();
        collectAbstractMethods(interfaceName, abstractMethods, new HashSet<>());
        for (MemberResolver.ResolvedMethod abstractMethod : abstractMethods.values()) {
            if (isOptional(abstractMethod)) {
                generateDefaultMethod(classWriter, ast, abstractMethod.methodInfo());
            }
        }
    }

    private void generateReturn(CodeBuilder code, String returnType) {
        CodeGeneratorUtils.generateReturn(
                code, compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(returnType));
    }

    private boolean isConvertible(String fromType, String toType) {
        return compiler.getMemberResolver().getScore(fromType, toType) > 0
                || !TypeConversionUtils.isPrimitiveType(fromType) && !TypeConversionUtils.isPrimitiveType(toType)
                && ClassHierarchyUtils.isAssignable(compiler, toType, fromType);
    }

    private boolean isImplementation(MethodInfo implementation, MethodInfo methodInfo) {
        List<String> types = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        List<String> targetTypes = ScoreUtils.parseParameterDescriptors(implementation.descriptor());
        boolean isAccessor = !implementation.methodName().equals(methodInfo.methodName());
        if (types.size() < targetTypes.size() || isAccessor && types.size() != targetTypes.size()) {
            return false;
        }
        for (int i = 0; i < targetTypes.size(); i++) {
            if (!isConvertible(types.get(i), targetTypes.get(i))) {
                return false;
            }
        }
        String returnType = methodInfo.returnType();
        if (ConstantJavaType.ABBR_VOID.equals(returnType)) {
            return true;
        }
        return ConstantJavaType.ABBR_VOID.equals(implementation.returnType())
                ? !TypeConversionUtils.isPrimitiveType(returnType)
                : isConvertible(implementation.returnType(), returnType);
    }

    private boolean isOptional(MemberResolver.ResolvedMethod method) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(method.owner());
        return typeInfo != null && typeInfo.isOptionalMethod(method.methodInfo());
    }

    private void loadParameter(CodeBuilder code, String type) {
        CodeGeneratorUtils.loadParameter(code,
                compiler.getMemory().getCompilationContext().getLocalVariableTable().allocateTemporary(type), type);
    }
}
