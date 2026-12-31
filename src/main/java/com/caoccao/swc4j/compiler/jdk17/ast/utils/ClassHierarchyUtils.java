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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.*;

/**
 * Utility class for class hierarchy resolution operations.
 * <p>
 * A class of the compiled program is looked up in the type registry, every other class by reflection.
 */
public final class ClassHierarchyUtils {
    private ClassHierarchyUtils() {
    }

    /**
     * Check that a class or an interface does not extend itself.
     *
     * @param compiler the compiler
     * @param ast      the declaration
     * @param typeInfo the class or the interface
     * @throws Swc4jByteCodeCompilerException if the type is its own supertype
     */
    public static void checkHierarchy(ByteCodeCompiler compiler, ISwc4jAst ast, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        Deque<String> pendingTypes = new ArrayDeque<>(getSuperTypes(compiler, typeInfo.getInternalName()));
        Set<String> visitedTypes = new HashSet<>();
        while (!pendingTypes.isEmpty()) {
            String superType = pendingTypes.remove();
            if (superType.equals(typeInfo.getInternalName())) {
                throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                        (typeInfo.isInterface() ? "Interface " : "Class ") + typeInfo.getAlias() + " extends itself");
            }
            if (visitedTypes.add(superType)) {
                pendingTypes.addAll(getSuperTypes(compiler, superType));
            }
        }
        HeritageUtils.checkAncestors(compiler, ast, typeInfo, new HashMap<>(), Map.of());
    }

    /**
     * Get the most specific class that two classes have in common.
     *
     * @param compiler      the compiler
     * @param internalName1 the internal name of the first class
     * @param internalName2 the internal name of the second class
     * @return the internal name of the common superclass, java/lang/Object if one of them is an interface
     */
    public static String getCommonSuperClass(ByteCodeCompiler compiler, String internalName1, String internalName2) {
        Set<String> superClasses = new HashSet<>();
        for (String name = internalName1; name != null && superClasses.add(name); ) {
            name = getSuperClass(compiler, name);
        }
        Set<String> visited = new HashSet<>();
        for (String name = internalName2; name != null && visited.add(name); name = getSuperClass(compiler, name)) {
            if (superClasses.contains(name)) {
                return name;
            }
        }
        return ConstantJavaType.JAVA_LANG_OBJECT;
    }

    private static JavaTypeInfo getDeclaredType(ByteCodeCompiler compiler, String internalName) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() ? typeInfo : null;
    }

    /**
     * Get the superclass of a class.
     *
     * @param compiler     the compiler
     * @param internalName the internal name of the class
     * @return the internal name of the superclass, or null for java/lang/Object
     */
    public static String getSuperClass(ByteCodeCompiler compiler, String internalName) {
        if (ConstantJavaType.JAVA_LANG_OBJECT.equals(internalName)) {
            return null;
        }
        for (String superType : getSuperTypes(compiler, internalName)) {
            if (!isInterface(compiler, superType)) {
                return superType;
            }
        }
        return ConstantJavaType.JAVA_LANG_OBJECT;
    }

    /**
     * Get the superclass and the interfaces of a type.
     *
     * @param compiler     the compiler
     * @param internalName the internal name of the type
     * @return the internal names of the super types
     */
    public static List<String> getSuperTypes(ByteCodeCompiler compiler, String internalName) {
        List<String> superTypes = new ArrayList<>();
        JavaTypeInfo typeInfo = getDeclaredType(compiler, internalName);
        if (typeInfo != null) {
            if (typeInfo.isEnum()) {
                superTypes.add(ConstantJavaType.JAVA_LANG_ENUM);
            }
            for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
                superTypes.add(parentTypeInfo.getInternalName());
            }
            return superTypes;
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.'));
        if (clazz != null) {
            if (clazz.getSuperclass() != null) {
                superTypes.add(clazz.getSuperclass().getName().replace('.', '/'));
            }
            for (Class<?> interfaceClass : clazz.getInterfaces()) {
                superTypes.add(interfaceClass.getName().replace('.', '/'));
            }
        }
        return superTypes;
    }

    /**
     * Check if a reference of one type can be used as a reference of another type without a cast.
     *
     * @param compiler       the compiler
     * @param fromDescriptor the descriptor of the reference
     * @param toDescriptor   the descriptor of the other type
     * @return true if it can be used
     */
    public static boolean isAssignable(ByteCodeCompiler compiler, String fromDescriptor, String toDescriptor) {
        if (fromDescriptor.equals(toDescriptor) || ConstantJavaType.LJAVA_LANG_OBJECT.equals(toDescriptor)) {
            return true;
        }
        if (TypeConversionUtils.isArrayDescriptor(fromDescriptor)) {
            if (!TypeConversionUtils.isArrayDescriptor(toDescriptor)) {
                return "Ljava/lang/Cloneable;".equals(toDescriptor)
                        || "Ljava/io/Serializable;".equals(toDescriptor);
            }
            String fromElementType = TypeConversionUtils.getArrayElementType(fromDescriptor);
            String toElementType = TypeConversionUtils.getArrayElementType(toDescriptor);
            return !TypeConversionUtils.isPrimitiveType(fromElementType)
                    && !TypeConversionUtils.isPrimitiveType(toElementType)
                    && isAssignable(compiler, fromElementType, toElementType);
        }
        return TypeConversionUtils.isObjectDescriptor(fromDescriptor)
                && TypeConversionUtils.isObjectDescriptor(toDescriptor)
                && isSubType(compiler,
                TypeConversionUtils.descriptorToInternalName(fromDescriptor),
                TypeConversionUtils.descriptorToInternalName(toDescriptor),
                new HashSet<>());
    }

    /**
     * Check if a type is an interface.
     *
     * @param compiler     the compiler
     * @param internalName the internal name of the type
     * @return true if it is an interface
     */
    public static boolean isInterface(ByteCodeCompiler compiler, String internalName) {
        JavaTypeInfo typeInfo = getDeclaredType(compiler, internalName);
        if (typeInfo != null) {
            return typeInfo.isInterface();
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.'));
        return clazz != null && clazz.isInterface();
    }

    /**
     * Check if a type is a part of the program or can be loaded.
     *
     * @param compiler     the compiler
     * @param internalName the internal name of the type
     * @return true if its super types are known
     */
    public static boolean isKnown(ByteCodeCompiler compiler, String internalName) {
        return getDeclaredType(compiler, internalName) != null
                || compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.')) != null;
    }

    private static boolean isSubType(
            ByteCodeCompiler compiler,
            String fromInternalName,
            String toInternalName,
            Set<String> visited) {
        if (fromInternalName.equals(toInternalName)) {
            return true;
        }
        if (visited.add(fromInternalName)) {
            for (String superType : getSuperTypes(compiler, fromInternalName)) {
                if (isSubType(compiler, superType, toInternalName, visited)) {
                    return true;
                }
            }
        }
        return false;
    }
}
