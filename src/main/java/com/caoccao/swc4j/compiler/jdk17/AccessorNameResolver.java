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

import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;

import java.util.List;
import java.util.Objects;
import java.util.Set;

/**
 * Names the accessors of properties in the class file.
 * <p>
 * The property {@code name} has the methods {@code getName()} and {@code setName()}. Another member can have the same
 * method, for example the property {@code Name} or a method {@code getName()}. The accessors of the later property get a
 * name that no other member can have then.
 */
final class AccessorNameResolver {
    private AccessorNameResolver() {
    }

    private static PropertyInfo findProperty(JavaTypeInfo typeInfo, String name, boolean isGetter) {
        PropertyInfo propertyInfo = typeInfo.getProperty(name);
        if (propertyInfo != null && (isGetter ? propertyInfo.getter() : propertyInfo.setter()) != null) {
            return propertyInfo;
        }
        return typeInfo.getParentTypeInfos().stream().map(parentTypeInfo -> findProperty(parentTypeInfo, name, isGetter))
                .filter(Objects::nonNull).findFirst().orElse(null);
    }

    /**
     * Get the name of an accessor in the class file.
     *
     * @param typeInfo     the class or the interface
     * @param name         the name of the property
     * @param accessorName the usual name of the accessor
     * @param isGetter     true for the method that reads the property
     * @param methodNames  the names of the methods of the class or the interface that have as many parameters
     * @return the name
     */
    static String getName(
            JavaTypeInfo typeInfo, String name, String accessorName, boolean isGetter, Set<String> methodNames) {
        PropertyInfo propertyInfo = findProperty(typeInfo, name, isGetter);
        if (propertyInfo != null) {
            // The accessor of the same property in another type decides
            String otherName = (isGetter ? propertyInfo.getter() : propertyInfo.setter()).methodName();
            return otherName.equals(JvmNameUtils.getDistinctAccessorName(name, isGetter)) ? otherName : accessorName;
        }
        return methodNames.contains(accessorName) || isUsed(typeInfo, accessorName, isGetter ? 0 : 1)
                ? JvmNameUtils.getDistinctAccessorName(name, isGetter) : accessorName;
    }

    /**
     * Is a name the one of an accessor of an interface or its parents.
     *
     * @param typeInfo       the interface
     * @param jvmName        the name in the class file
     * @param parameterCount the number of parameters
     * @return true : yes, false : no
     */
    static boolean isAccessorName(JavaTypeInfo typeInfo, String jvmName, int parameterCount) {
        return typeInfo.isInterface() && (typeInfo.getProperties().values().stream()
                .map(propertyInfo -> parameterCount == 0 ? propertyInfo.getter()
                        : parameterCount == 1 ? propertyInfo.setter() : null)
                .anyMatch(accessor -> accessor != null && accessor.methodName().equals(jvmName))
                || typeInfo.getParentTypeInfos().stream()
                .anyMatch(parentTypeInfo -> isAccessorName(parentTypeInfo, jvmName, parameterCount)));
    }

    private static boolean isUsed(JavaTypeInfo typeInfo, String accessorName, int parameterCount) {
        return typeInfo.getMethods().values().stream().flatMap(List::stream).anyMatch(methodInfo ->
                !methodInfo.isStatic() && methodInfo.methodName().equals(accessorName)
                        && ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).size() == parameterCount)
                || typeInfo.getParentTypeInfos().stream().anyMatch(
                parentTypeInfo -> isUsed(parentTypeInfo, accessorName, parameterCount));
    }
}
