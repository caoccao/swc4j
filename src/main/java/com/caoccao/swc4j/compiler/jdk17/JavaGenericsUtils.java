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

import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.memory.MethodInfo;

import java.lang.reflect.*;
import java.util.*;

/**
 * Reads the generic types of Java classes. The type parameters are the {@link TypeVariable} objects of reflection.
 */
public final class JavaGenericsUtils {
    /**
     * The methods of Map and Collection that take an object of any type, although it stands for a key, a value or an
     * element.
     */
    private static final Map<String, TypeVariable<?>> COLLECTION_PARAMETERS = Map.of(
            "contains", Collection.class.getTypeParameters()[0],
            "indexOf", Collection.class.getTypeParameters()[0],
            "lastIndexOf", Collection.class.getTypeParameters()[0],
            ConstantJavaMethod.METHOD_REMOVE, Collection.class.getTypeParameters()[0],
            "removeFirstOccurrence", Collection.class.getTypeParameters()[0],
            "removeLastOccurrence", Collection.class.getTypeParameters()[0],
            "search", Collection.class.getTypeParameters()[0]);
    private static final Map<String, TypeVariable<?>> MAP_PARAMETERS = Map.of(
            "containsKey", Map.class.getTypeParameters()[0],
            "containsValue", Map.class.getTypeParameters()[1],
            ConstantJavaMethod.METHOD_GET, Map.class.getTypeParameters()[0],
            "getOrDefault", Map.class.getTypeParameters()[0],
            ConstantJavaMethod.METHOD_REMOVE, Map.class.getTypeParameters()[0]);

    private JavaGenericsUtils() {
    }

    private static void addTypeArguments(
            Class<?> clazz,
            List<GenericTypeInfo.ElementType> typeArguments,
            Map<Object, GenericTypeInfo.ElementType> result) {
        TypeVariable<?>[] typeVariables = clazz.getTypeParameters();
        for (int i = 0; i < typeVariables.length; i++) {
            GenericTypeInfo.ElementType typeArgument = i < typeArguments.size() ? typeArguments.get(i) : null;
            // Without a type argument, only the bound of the type parameter is known
            result.putIfAbsent(typeVariables[i], typeArgument == null || typeArgument.type() == null
                    || ConstantJavaType.ABBR_VOID.equals(typeArgument.type())
                    ? getBound(typeVariables[i]) : typeArgument);
        }
        List<Type> superTypes = new ArrayList<>(List.of(clazz.getGenericInterfaces()));
        if (clazz.getGenericSuperclass() != null) {
            superTypes.add(clazz.getGenericSuperclass());
        }
        for (Type superType : superTypes) {
            GenericTypeInfo typeInfo = toElementType(superType).substitute(result).genericTypeInfo();
            addTypeArguments(getRawClass(superType), typeInfo == null ? List.of() : typeInfo.getElementTypes(), result);
        }
    }

    /**
     * Get the type that a type parameter has if nothing else is known.
     *
     * @param typeVariable the type parameter
     * @return the type
     */
    public static GenericTypeInfo.ElementType getBound(TypeVariable<?> typeVariable) {
        return new GenericTypeInfo.ElementType(getRawClass(typeVariable).descriptorString(), null);
    }

    private static TypeVariable<?> getCollectionParameter(Executable executable, int index) {
        Class<?> clazz = executable.getDeclaringClass();
        if (Map.class.isAssignableFrom(clazz)) {
            // remove(key, value) and replace(key, oldValue, newValue) compare the value, too
            return index == 0 ? MAP_PARAMETERS.get(executable.getName())
                    : index == 1 && ConstantJavaMethod.METHOD_REMOVE.equals(executable.getName())
                    ? Map.class.getTypeParameters()[1] : null;
        }
        return index == 0 && Collection.class.isAssignableFrom(clazz)
                ? COLLECTION_PARAMETERS.get(executable.getName()) : null;
    }

    private static Class<?> getRawClass(Type type) {
        if (type instanceof Class<?> clazz) {
            return clazz;
        }
        if (type instanceof ParameterizedType parameterizedType) {
            return (Class<?>) parameterizedType.getRawType();
        }
        if (type instanceof GenericArrayType arrayType) {
            return getRawClass(arrayType.getGenericComponentType()).arrayType();
        }
        if (type instanceof WildcardType wildcardType) {
            return getRawClass(wildcardType.getUpperBounds()[0]);
        }
        return getRawClass(((TypeVariable<?>) type).getBounds()[0]);
    }

    /**
     * Get what the source code of a method or a constructor declares beyond its descriptor.
     *
     * @param executable the method or the constructor
     * @return the signature
     */
    public static MethodInfo.Signature getSignature(Executable executable) {
        try {
            Type[] paramTypes = executable.getGenericParameterTypes();
            Class<?>[] rawParamTypes = executable.getParameterTypes();
            List<GenericTypeInfo> paramTypeInfos = new ArrayList<>();
            for (int i = 0; i < rawParamTypes.length; i++) {
                TypeVariable<?> typeVariable =
                        rawParamTypes[i] != Object.class ? null : getCollectionParameter(executable, i);
                // The parameters that the Java compiler adds are not in the generic signature
                paramTypeInfos.add(typeVariable != null ? toElementType(typeVariable).genericTypeInfo()
                        : paramTypes.length == rawParamTypes.length ? toElementType(paramTypes[i]).genericTypeInfo() : null);
            }
            return new MethodInfo.Signature(null, false, executable instanceof Method method
                    ? toElementType(method.getGenericReturnType()).genericTypeInfo() : null,
                    Collections.unmodifiableList(paramTypeInfos), Set.of(), List.of(executable.getTypeParameters()), null);
        } catch (GenericSignatureFormatError | TypeNotPresentException | MalformedParameterizedTypeException e) {
            // The class can still be used without its generic types
            return MethodInfo.Signature.EMPTY;
        }
    }

    /**
     * Get the types that replace the type parameters of a class and all its supertypes.
     *
     * @param clazz         the class
     * @param typeArguments the type arguments of the class, which can be missing
     * @return the types by type parameter
     */
    public static Map<Object, GenericTypeInfo.ElementType> getTypeArguments(
            Class<?> clazz, List<GenericTypeInfo.ElementType> typeArguments) {
        Map<Object, GenericTypeInfo.ElementType> result = new HashMap<>();
        addTypeArguments(clazz, typeArguments, result);
        return result;
    }

    /**
     * Convert a generic type of Java.
     *
     * @param type the type
     * @return the type, in which a type parameter stands for itself
     */
    public static GenericTypeInfo.ElementType toElementType(Type type) {
        String descriptor = getRawClass(type).descriptorString();
        if (type instanceof TypeVariable<?> typeVariable) {
            return new GenericTypeInfo.ElementType(descriptor, GenericTypeInfo.ofVariable(typeVariable, () -> null));
        }
        if (type instanceof WildcardType wildcardType) {
            // A consumer of a supertype gets values of the type itself
            return toElementType(wildcardType.getLowerBounds().length > 0
                    ? wildcardType.getLowerBounds()[0] : wildcardType.getUpperBounds()[0]);
        }
        if (type instanceof GenericArrayType arrayType) {
            return new GenericTypeInfo.ElementType(
                    descriptor, GenericTypeInfo.ofArray(toElementType(arrayType.getGenericComponentType())));
        }
        if (type instanceof ParameterizedType parameterizedType) {
            return new GenericTypeInfo.ElementType(descriptor, GenericTypeInfo.ofClass(
                    Arrays.stream(parameterizedType.getActualTypeArguments())
                            .map(JavaGenericsUtils::toElementType).toList()));
        }
        return new GenericTypeInfo.ElementType(descriptor, null);
    }
}
