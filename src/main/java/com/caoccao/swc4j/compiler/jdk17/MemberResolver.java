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
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Finds the field, the method or the constructor that a name refers to, in the classes of the program and
 * in the Java classes.
 */
public final class MemberResolver {
    /**
     * The score of an argument that needs a cast, because its type is erased.
     */
    private static final double SCORE_CAST = 0.1;
    private static final String TYPE_FUNCTION = "function:";
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new member resolver.
     *
     * @param compiler the compiler
     */
    public MemberResolver(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Get the argument type of a function literal, which takes its type from the parameter.
     *
     * @param paramCount the number of parameters of the function
     * @return the type
     */
    public static String getFunctionType(int paramCount) {
        return TYPE_FUNCTION + paramCount;
    }

    private static String getPackageName(String internalName) {
        return internalName.substring(0, Math.max(0, internalName.lastIndexOf('/')));
    }

    private static String getParameterDescriptor(Class<?>[] parameterTypes) {
        StringBuilder descriptor = new StringBuilder("(");
        for (Class<?> parameterType : parameterTypes) {
            descriptor.append(parameterType.descriptorString());
        }
        return descriptor.append(')').toString();
    }

    /**
     * Get the name of a private member (#name) in the registry. It cannot be the name of an ordinary member.
     *
     * @param name the name without the leading #
     * @return the name in the registry
     */
    public static String getPrivateName(String name) {
        return "#" + name;
    }

    /**
     * Get the method info of a Java method.
     *
     * @param method the method
     * @return the method info
     */
    public static MethodInfo toMethodInfo(Method method) {
        int modifiers = method.getModifiers();
        String returnType = method.getReturnType().descriptorString();
        return new MethodInfo(
                method.getName(),
                getParameterDescriptor(method.getParameterTypes()) + returnType,
                returnType,
                Modifier.isStatic(modifiers),
                method.isVarArgs(),
                Modifier.isAbstract(modifiers),
                Modifier.isPublic(modifiers) ? MemberAccess.PUBLIC : MemberAccess.PROTECTED);
    }

    private void addMethods(List<ResolvedMethod> methods, String owner, List<MethodInfo> methodInfos) {
        boolean isInterface = ClassHierarchyUtils.isInterface(compiler, owner);
        for (MethodInfo methodInfo : methodInfos) {
            boolean overridden = false;
            for (int i = 0; i < methods.size() && !overridden; i++) {
                MethodInfo other = methods.get(i).methodInfo();
                if (other.getParameterDescriptor().equals(methodInfo.getParameterDescriptor())) {
                    overridden = true;
                    if (methods.get(i).owner().equals(owner) && isMoreSpecific(methodInfo.returnType(), other.returnType())) {
                        // A bridge method has the same parameters and a less specific result
                        methods.set(i, new ResolvedMethod(owner, methodInfo, isInterface));
                    }
                }
            }
            if (!overridden) {
                methods.add(new ResolvedMethod(owner, methodInfo, isInterface));
            }
        }
    }

    private boolean canAccess(MemberAccess access, String owner) {
        if (access == MemberAccess.PUBLIC) {
            return true;
        }
        String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        if (currentClass == null || currentClass.equals(owner)) {
            return true;
        }
        return access == MemberAccess.PROTECTED
                && (getPackageName(currentClass).equals(getPackageName(owner))
                || ClassHierarchyUtils.isAssignable(compiler, "L" + currentClass + ";", "L" + owner + ";"));
    }

    private void checkAccess(ISwc4jAst ast, MemberAccess access, String owner, String name)
            throws Swc4jByteCodeCompilerException {
        if (!canAccess(access, owner)) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    (access == MemberAccess.PRIVATE ? "Private" : "Protected") + " member '" + name + "' of "
                            + owner.replace('/', '.') + " is not accessible here");
        }
    }

    private void collectMethods(String owner, String name, List<ResolvedMethod> methods, Set<String> visited) {
        if (!visited.add(owner)) {
            return;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            addMethods(methods, owner, typeInfo.getMethodOverloads(name));
            for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, owner)) {
                collectMethods(superType, name, methods, visited);
            }
            collectMethods(ConstantJavaType.JAVA_LANG_OBJECT, name, methods, visited);
            return;
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
        if (clazz == null) {
            return;
        }
        List<MethodInfo> methodInfos = new ArrayList<>();
        for (Method method : clazz.getMethods()) {
            if (method.getName().equals(name)) {
                methodInfos.add(toMethodInfo(method));
            }
        }
        for (Class<?> superClass = clazz; superClass != null; superClass = superClass.getSuperclass()) {
            for (Method method : superClass.getDeclaredMethods()) {
                if (method.getName().equals(name) && Modifier.isProtected(method.getModifiers())) {
                    methodInfos.add(toMethodInfo(method));
                }
            }
        }
        addMethods(methods, owner, methodInfos);
        if (clazz.isInterface()) {
            collectMethods(ConstantJavaType.JAVA_LANG_OBJECT, name, methods, visited);
        }
    }

    /**
     * Find a field that the current class can use.
     *
     * @param ast   the AST node to report an error at
     * @param owner the internal name of the class
     * @param name  the name in the source, see {@link #getPrivateName(String)} for a private name
     * @return the field, or null if there is none
     * @throws Swc4jByteCodeCompilerException if the field is not accessible
     */
    public ResolvedField findAccessibleField(ISwc4jAst ast, String owner, String name)
            throws Swc4jByteCodeCompilerException {
        ResolvedField field = findField(owner, name);
        if (field != null) {
            checkAccess(ast, field.fieldInfo().access(), field.owner(), name);
        }
        return field;
    }

    /**
     * Find the constructor for some arguments.
     *
     * @param ast      the AST node to report an error at
     * @param owner    the internal name of the class
     * @param argTypes the types of the arguments
     * @return the constructor, or null if there is none for the arguments
     * @throws Swc4jByteCodeCompilerException if the constructor is not accessible
     */
    public ResolvedMethod findConstructor(ISwc4jAst ast, String owner, List<String> argTypes)
            throws Swc4jByteCodeCompilerException {
        List<ResolvedMethod> constructors = new ArrayList<>();
        for (MethodInfo methodInfo : getConstructors(owner)) {
            constructors.add(new ResolvedMethod(owner, methodInfo, false));
        }
        return select(ast, constructors, ConstantJavaMethod.METHOD_INIT, argTypes);
    }

    /**
     * Find a field of a class or of one of its super types.
     *
     * @param owner the internal name of the class
     * @param name  the name in the source, see {@link #getPrivateName(String)} for a private name
     * @return the field, or null if there is none
     */
    public ResolvedField findField(String owner, String name) {
        return findField(owner, name, new HashSet<>());
    }

    private ResolvedField findField(String owner, String name, Set<String> visited) {
        if (!visited.add(owner)) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo == null || !typeInfo.isDeclaredInTypeScript()) {
            return findJavaField(owner, name);
        }
        FieldInfo fieldInfo = typeInfo.getField(name);
        if (fieldInfo != null) {
            return new ResolvedField(owner, fieldInfo);
        }
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            ResolvedField field = findField(parentTypeInfo.getInternalName(), name, visited);
            if (field != null) {
                return field;
            }
        }
        return null;
    }

    private ResolvedField findJavaField(String owner, String name) {
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
        if (clazz == null) {
            return null;
        }
        try {
            Field field = clazz.getField(name);
            return new ResolvedField(field.getDeclaringClass().getName().replace('.', '/'), new FieldInfo(
                    name, field.getType().descriptorString(), Modifier.isStatic(field.getModifiers())));
        } catch (NoSuchFieldException e) {
            return null;
        }
    }

    /**
     * Find the method for some arguments in a class or in one of its super types.
     *
     * @param ast      the AST node to report an error at
     * @param owner    the internal name of the class
     * @param name     the name in the source, see {@link #getPrivateName(String)} for a private name
     * @param argTypes the types of the arguments
     * @return the method, or null if there is none for the arguments
     * @throws Swc4jByteCodeCompilerException if the method is not accessible
     */
    public ResolvedMethod findMethod(ISwc4jAst ast, String owner, String name, List<String> argTypes)
            throws Swc4jByteCodeCompilerException {
        return select(ast, getMethods(owner, name), name, argTypes);
    }

    /**
     * Get the constructors of a class.
     *
     * @param owner the internal name of the class
     * @return the constructors, which may be private or protected
     */
    public List<MethodInfo> getConstructors(String owner) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            return typeInfo.getMethodOverloads(ConstantJavaMethod.METHOD_INIT);
        }
        List<MethodInfo> constructors = new ArrayList<>();
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
        if (clazz != null) {
            for (Constructor<?> constructor : clazz.getDeclaredConstructors()) {
                int modifiers = constructor.getModifiers();
                if (Modifier.isPublic(modifiers) || Modifier.isProtected(modifiers)) {
                    constructors.add(new MethodInfo(
                            ConstantJavaMethod.METHOD_INIT,
                            getParameterDescriptor(constructor.getParameterTypes()) + ConstantJavaType.ABBR_VOID,
                            ConstantJavaType.ABBR_VOID,
                            false,
                            constructor.isVarArgs(),
                            false,
                            Modifier.isPublic(modifiers) ? MemberAccess.PUBLIC : MemberAccess.PROTECTED));
                }
            }
        }
        return constructors;
    }

    /**
     * Get the number of steps from a type to one of its super types.
     */
    private int getDistance(String fromType, String toType) {
        if (!TypeConversionUtils.isObjectDescriptor(fromType)) {
            return 1;
        }
        List<String> names = List.of(TypeConversionUtils.descriptorToInternalName(fromType));
        String targetName = TypeConversionUtils.descriptorToInternalName(toType);
        int distance = 0;
        while (!names.isEmpty() && !names.contains(targetName) && distance < 20) {
            List<String> superTypes = new ArrayList<>();
            for (String name : names) {
                superTypes.addAll(ClassHierarchyUtils.getSuperTypes(compiler, name));
            }
            names = superTypes;
            distance++;
        }
        return distance;
    }

    /**
     * Get the methods with a name in a class and its super types without the overridden ones.
     *
     * @param owner the internal name of the class
     * @param name  the name in the source, see {@link #getPrivateName(String)} for a private name
     * @return the methods, those of the class first
     */
    public List<ResolvedMethod> getMethods(String owner, String name) {
        List<ResolvedMethod> methods = new ArrayList<>();
        collectMethods(owner, name, methods, new HashSet<>());
        return methods;
    }

    /**
     * Score how well an argument fits a parameter.
     *
     * @param argType   the type of the argument
     * @param paramType the type of the parameter
     * @return 1 for the same type, 0 if the argument cannot be converted
     */
    public double getScore(String argType, String paramType) {
        boolean isPrimitiveParameter = TypeConversionUtils.isPrimitiveType(paramType);
        if (argType.startsWith(TYPE_FUNCTION)) {
            List<String> functionParamTypes = compiler.getMemory().getScopedFunctionalInterfaceRegistry()
                    .getParamTypes(paramType);
            if (functionParamTypes == null) {
                return ConstantJavaType.LJAVA_LANG_OBJECT.equals(paramType) ? 0.2 : 0;
            }
            int paramCount = Integer.parseInt(argType.substring(TYPE_FUNCTION.length()));
            return functionParamTypes.size() == paramCount ? 0.7 : functionParamTypes.size() > paramCount ? 0.4 : 0.1;
        }
        if (CodeBuilder.TYPE_NULL.equals(argType)) {
            return isPrimitiveParameter ? 0 : ConstantJavaType.LJAVA_LANG_OBJECT.equals(paramType) ? 0.5 : 0.6;
        }
        double score = ScoreUtils.scoreDescriptorMatch(argType, paramType);
        if (score > 0) {
            return score;
        }
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(argType)) {
            return SCORE_CAST;
        }
        if (isPrimitiveParameter) {
            return 0;
        }
        if (TypeConversionUtils.isPrimitiveType(argType)) {
            // Boxing and then widening, for example from int to Number
            return ClassHierarchyUtils.isAssignable(compiler, TypeConversionUtils.getWrapperType(argType), paramType)
                    ? 0.45 : 0;
        }
        return ClassHierarchyUtils.isAssignable(compiler, argType, paramType)
                ? 0.8 - 0.01 * getDistance(argType, paramType) : 0;
    }

    private double getScore(MethodInfo methodInfo, List<String> argTypes) {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        double score = getScore(argTypes, paramTypes);
        if (score > 0 || !methodInfo.isVarArgs()) {
            return score;
        }
        // The arguments from the last parameter on are elements of its array
        int fixedCount = paramTypes.size() - 1;
        if (argTypes.size() < fixedCount) {
            return 0;
        }
        List<String> expandedTypes = new ArrayList<>(paramTypes.subList(0, fixedCount));
        while (expandedTypes.size() < argTypes.size()) {
            expandedTypes.add(TypeConversionUtils.getArrayElementType(paramTypes.get(fixedCount)));
        }
        return 0.95 * getScore(argTypes, expandedTypes);
    }

    private double getScore(List<String> argTypes, List<String> paramTypes) {
        if (argTypes.size() != paramTypes.size()) {
            return 0;
        }
        if (argTypes.isEmpty()) {
            return 1;
        }
        double totalScore = 0;
        for (int i = 0; i < argTypes.size(); i++) {
            double score = getScore(argTypes.get(i), paramTypes.get(i));
            if (score <= 0) {
                // One argument that does not fit rules the method out, however well the others fit
                return 0;
            }
            totalScore += score;
        }
        return totalScore / argTypes.size();
    }

    private boolean isMoreSpecific(String type, String otherType) {
        return !type.equals(otherType) && ClassHierarchyUtils.isAssignable(compiler, type, otherType);
    }

    private ResolvedMethod select(ISwc4jAst ast, List<ResolvedMethod> methods, String name, List<String> argTypes)
            throws Swc4jByteCodeCompilerException {
        ResolvedMethod bestMethod = null;
        double bestScore = 0;
        ResolvedMethod inaccessibleMethod = null;
        for (ResolvedMethod method : methods) {
            double score = getScore(method.methodInfo(), argTypes);
            if (score <= 0) {
                continue;
            }
            if (!canAccess(method.methodInfo().access(), method.owner())) {
                inaccessibleMethod = method;
            } else if (score > bestScore) {
                bestScore = score;
                bestMethod = method;
            }
        }
        if (bestMethod == null && inaccessibleMethod != null) {
            checkAccess(ast, inaccessibleMethod.methodInfo().access(), inaccessibleMethod.owner(), name);
        }
        return bestMethod;
    }

    /**
     * A field with the class that declares it.
     *
     * @param owner     the internal name of the class
     * @param fieldInfo the field
     */
    public record ResolvedField(String owner, FieldInfo fieldInfo) {
    }

    /**
     * A method with the type that declares it.
     *
     * @param owner       the internal name of the type
     * @param methodInfo  the method
     * @param isInterface true if the type is an interface
     */
    public record ResolvedMethod(String owner, MethodInfo methodInfo, boolean isInterface) {
    }
}
