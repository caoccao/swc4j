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

import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;

import java.util.*;
import java.util.function.Supplier;

/**
 * The part of a type that its descriptor cannot express, such as the element types of a list, the members of an object
 * type or the type arguments of a class.
 * <p>
 * The information is immutable. The members of an object type and of a union are resolved when they are used for the
 * first time, because a type can contain itself.
 */
public final class GenericTypeInfo {
    /**
     * The information of the type never, whose expressions do not end normally.
     */
    public static final GenericTypeInfo NEVER = new GenericTypeInfo(Kind.NEVER, null, Kind.NEVER, List::of, null);
    private final Lazy<List<ElementType>> elementTypes;
    private final int hash;
    private final Object key;
    private final String keyType;
    private final Kind kind;
    private final Lazy<Map<String, ElementType>> members;

    private GenericTypeInfo(
            Kind kind,
            String keyType,
            Object key,
            Supplier<List<ElementType>> elementTypes,
            Supplier<Map<String, ElementType>> members) {
        this.kind = kind;
        this.keyType = keyType;
        this.key = key;
        this.elementTypes = new Lazy<>(elementTypes);
        this.members = members == null ? null : new Lazy<>(members);
        // Shared parts make a type a graph, so its hash code cannot be calculated by a walk
        hash = Objects.hash(kind, keyType, key == null ? this.elementTypes.get() : key);
    }

    /**
     * Create the information of an array or a list.
     *
     * @param elementType the type of all elements
     * @return the information
     */
    public static GenericTypeInfo ofArray(ElementType elementType) {
        return new GenericTypeInfo(Kind.ARRAY, null, null, () -> List.of(elementType), null);
    }

    /**
     * Create the information of a class or an interface with type arguments.
     *
     * @param typeArguments the type arguments, which are empty for a Java class without type arguments
     * @return the information
     */
    public static GenericTypeInfo ofClass(List<ElementType> typeArguments) {
        return new GenericTypeInfo(Kind.CLASS, null, null, () -> List.copyOf(typeArguments), null);
    }

    /**
     * Create the information of a function type.
     *
     * @param paramTypes the types of the parameters
     * @param returnType the type of the result
     * @return the information
     */
    public static GenericTypeInfo ofFunction(List<ElementType> paramTypes, ElementType returnType) {
        List<ElementType> types = new ArrayList<>(paramTypes);
        types.add(returnType);
        return new GenericTypeInfo(Kind.FUNCTION, null, null, () -> List.copyOf(types), null);
    }

    /**
     * Create the information of a type that has the members of several types.
     *
     * @param types the types, the first one is the type of the value in the class file
     * @return the information
     */
    public static GenericTypeInfo ofIntersection(List<ElementType> types) {
        return new GenericTypeInfo(Kind.INTERSECTION, null, null, () -> List.copyOf(types), null);
    }

    /**
     * Create the information of a type that consists of constant values.
     *
     * @param values the values
     * @return the information
     */
    public static GenericTypeInfo ofLiterals(Set<Object> values) {
        return new GenericTypeInfo(Kind.LITERAL, null, Set.copyOf(values), List::of, null);
    }

    /**
     * Create the information of an object type.
     *
     * @param key     the identity of the type
     * @param members calculates the types of the members by name
     * @return the information
     */
    public static GenericTypeInfo ofObject(Object key, Supplier<Map<String, ElementType>> members) {
        return new GenericTypeInfo(Kind.OBJECT, null, key, List::of, members);
    }

    /**
     * Create the information of a record.
     *
     * @param keyType   the type of the keys
     * @param valueType the type of the values
     * @return the information
     */
    public static GenericTypeInfo ofRecord(String keyType, ElementType valueType) {
        return new GenericTypeInfo(Kind.RECORD, keyType, null, () -> List.of(valueType), null);
    }

    /**
     * Create the information of a tuple.
     *
     * @param elementTypes the types of the elements
     * @return the information
     */
    public static GenericTypeInfo ofTuple(List<ElementType> elementTypes) {
        return new GenericTypeInfo(Kind.TUPLE, null, null, () -> List.copyOf(elementTypes), null);
    }

    /**
     * Create the information of a union.
     *
     * @param key   the identity of the type
     * @param types calculates the types of the union without null
     * @return the information
     */
    public static GenericTypeInfo ofUnion(Object key, Supplier<List<ElementType>> types) {
        return new GenericTypeInfo(Kind.UNION, null, key, types, null);
    }

    /**
     * Create the information of a type parameter.
     *
     * @param key   the identity of the type parameter
     * @param bound calculates the information of its constraint, which can be null
     * @return the information
     */
    public static GenericTypeInfo ofVariable(Object key, Supplier<GenericTypeInfo> bound) {
        return new GenericTypeInfo(Kind.VARIABLE, null, key, () -> List.of(new ElementType(null, bound.get())), null);
    }

    @Override
    public boolean equals(Object object) {
        if (this == object) {
            return true;
        }
        return object instanceof GenericTypeInfo other && hash == other.hash && kind == other.kind
                && Objects.equals(keyType, other.keyType) && Objects.equals(key, other.key)
                && (key != null || elementTypes.get().equals(other.elementTypes.get()));
    }

    /**
     * Get the type that all elements of an array, a record or a tuple have.
     *
     * @return the type or null if there is no such type
     */
    public ElementType getElementType() {
        GenericTypeInfo typeInfo = resolve();
        List<ElementType> types = typeInfo.elementTypes.get();
        return switch (typeInfo.kind) {
            case ARRAY, RECORD -> types.get(0);
            case TUPLE -> types.stream().allMatch(type -> type.type().equals(types.get(0).type())
                    && Objects.equals(type.withoutLiterals(), types.get(0).withoutLiterals()))
                    ? new ElementType(types.get(0).type(), types.get(0).withoutLiterals()) : null;
            default -> null;
        };
    }

    /**
     * Get the type of an element of an array or a tuple.
     *
     * @param index the index
     * @return the type or null if it is not known
     */
    public ElementType getElementType(int index) {
        GenericTypeInfo typeInfo = resolve();
        List<ElementType> types = typeInfo.elementTypes.get();
        return typeInfo.kind != Kind.TUPLE ? getElementType() : index < types.size() ? types.get(index) : null;
    }

    /**
     * Get the types that this type consists of: the elements of a tuple, the members of a union or an intersection, or
     * the type arguments of a class.
     *
     * @return the types
     */
    public List<ElementType> getElementTypes() {
        return elementTypes.get();
    }

    /**
     * Get the type of the keys of a record.
     *
     * @return the type descriptor or null if the type is no record
     */
    public String getKeyType() {
        return resolve().keyType;
    }

    /**
     * Get the kind of the type.
     *
     * @return the kind
     */
    public Kind getKind() {
        return resolve().kind;
    }

    /**
     * Get the constant values of a type that consists of them.
     *
     * @return the values or null if the type allows other values, too
     */
    public Set<?> getLiterals() {
        GenericTypeInfo typeInfo = resolve();
        if (typeInfo.kind == Kind.LITERAL) {
            return (Set<?>) typeInfo.key;
        }
        if (typeInfo.kind != Kind.UNION) {
            return null;
        }
        Set<Object> values = new LinkedHashSet<>();
        for (ElementType elementType : typeInfo.elementTypes.get()) {
            Set<?> literals = elementType.genericTypeInfo() == null ? null : elementType.genericTypeInfo().getLiterals();
            if (literals == null) {
                return null;
            }
            values.addAll(literals);
        }
        return values;
    }

    /**
     * Get the types of the members of an object type.
     *
     * @return the types by name or null if the type is no object type
     */
    public Map<String, ElementType> getMembers() {
        GenericTypeInfo typeInfo = resolve();
        if (typeInfo.kind == Kind.OBJECT) {
            return typeInfo.members.get();
        }
        if (typeInfo.kind != Kind.UNION) {
            return null;
        }
        // Every member of a union of object types can be read, but it is missing in some of the objects
        Map<String, ElementType> unionMembers = new LinkedHashMap<>();
        Set<String> differentMembers = new HashSet<>();
        for (ElementType elementType : typeInfo.elementTypes.get()) {
            Map<String, ElementType> otherMembers =
                    elementType.genericTypeInfo() == null ? null : elementType.genericTypeInfo().getMembers();
            if (otherMembers == null) {
                return null;
            }
            otherMembers.forEach((name, type) -> unionMembers.merge(name, type, (type1, type2) -> {
                if (!type1.equals(type2)) {
                    differentMembers.add(name);
                }
                return type1.type().equals(type2.type()) && type1.genericTypeInfo() != null
                        && type2.genericTypeInfo() != null ? new ElementType(type1.type(),
                        ofUnion(List.of(type1, type2), () -> List.of(type1, type2))) : type1;
            }));
        }
        for (String name : differentMembers) {
            if (unionMembers.get(name).genericTypeInfo() == null
                    || unionMembers.get(name).genericTypeInfo().kind != Kind.UNION) {
                unionMembers.put(name, new ElementType(ConstantJavaType.LJAVA_LANG_OBJECT, null));
            }
        }
        return unionMembers;
    }

    /**
     * Get the types of the parameters of a function type.
     *
     * @return the types or null if the type is no function type
     */
    public List<ElementType> getParameterTypes() {
        GenericTypeInfo typeInfo = resolve();
        List<ElementType> types = typeInfo.elementTypes.get();
        return typeInfo.kind == Kind.FUNCTION ? types.subList(0, types.size() - 1) : null;
    }

    /**
     * Get the type of the result of a function type.
     *
     * @return the type or null if the type is no function type
     */
    public ElementType getReturnType() {
        GenericTypeInfo typeInfo = resolve();
        List<ElementType> types = typeInfo.elementTypes.get();
        return typeInfo.kind == Kind.FUNCTION ? types.get(types.size() - 1) : null;
    }

    /**
     * Get the identity of a type parameter.
     *
     * @return the identity or null if the type is no type parameter
     */
    public Object getVariable() {
        return kind == Kind.VARIABLE ? key : null;
    }

    @Override
    public int hashCode() {
        return hash;
    }

    /**
     * Is the type an array, a list or a tuple whose element types are known.
     *
     * @return true : yes, false : no
     */
    public boolean isArray() {
        Kind resolvedKind = getKind();
        return resolvedKind == Kind.ARRAY || resolvedKind == Kind.TUPLE;
    }

    /**
     * Is the type a record.
     *
     * @return true : yes, false : no
     */
    public boolean isRecord() {
        return getKind() == Kind.RECORD;
    }

    /**
     * Is the type a tuple.
     *
     * @return true : yes, false : no
     */
    public boolean isTuple() {
        return getKind() == Kind.TUPLE;
    }

    private GenericTypeInfo resolve() {
        if (kind == Kind.VARIABLE) {
            GenericTypeInfo bound = elementTypes.get().get(0).genericTypeInfo();
            return bound == null ? this : bound.resolve();
        }
        if (kind == Kind.UNION) {
            List<ElementType> types = elementTypes.get();
            GenericTypeInfo typeInfo = types.isEmpty() ? null : types.get(0).genericTypeInfo();
            return typeInfo != null && types.stream().allMatch(type -> typeInfo.equals(type.genericTypeInfo()))
                    ? typeInfo.resolve() : this;
        }
        return this;
    }

    /**
     * Replace the type parameters by type arguments.
     *
     * @param typeArguments the type arguments by the identity of the type parameter
     * @return the information
     */
    public GenericTypeInfo substitute(Map<Object, ElementType> typeArguments) {
        if (typeArguments.isEmpty() || kind == Kind.LITERAL || kind == Kind.NEVER) {
            return this;
        }
        if (kind == Kind.VARIABLE) {
            ElementType typeArgument = typeArguments.get(key);
            return typeArgument == null ? this : typeArgument.genericTypeInfo();
        }
        Supplier<List<ElementType>> types = () -> elementTypes.get().stream()
                .map(elementType -> elementType.substitute(typeArguments)).toList();
        if (key == null) {
            List<ElementType> substitutedTypes = types.get();
            return substitutedTypes.equals(elementTypes.get())
                    ? this : new GenericTypeInfo(kind, keyType, null, () -> substitutedTypes, null);
        }
        return new GenericTypeInfo(kind, keyType, List.of(key, typeArguments), types, members == null ? null : () -> {
            Map<String, ElementType> substitutedMembers = new LinkedHashMap<>();
            members.get().forEach((name, type) -> substitutedMembers.put(name, type.substitute(typeArguments)));
            return substitutedMembers;
        });
    }

    /**
     * The kinds of types.
     */
    public enum Kind {
        /**
         * An array or a list.
         */
        ARRAY,
        /**
         * A class or an interface with type arguments, or a type that is named by a Java class.
         */
        CLASS,
        /**
         * A function type.
         */
        FUNCTION,
        /**
         * Several types whose members a value has.
         */
        INTERSECTION,
        /**
         * Constant values.
         */
        LITERAL,
        /**
         * The type never.
         */
        NEVER,
        /**
         * An object type, whose values are maps or instances of any class.
         */
        OBJECT,
        /**
         * A record.
         */
        RECORD,
        /**
         * A tuple.
         */
        TUPLE,
        /**
         * One of several types.
         */
        UNION,
        /**
         * A type parameter.
         */
        VARIABLE
    }

    private static final class Lazy<T> {
        private Supplier<T> supplier;
        private T value;

        private Lazy(Supplier<T> supplier) {
            this.supplier = supplier;
        }

        private T get() {
            if (supplier != null) {
                value = supplier.get();
                supplier = null;
            }
            return value;
        }
    }

    /**
     * A type with the information that its descriptor cannot express.
     *
     * @param type            the type descriptor or null for the type of null
     * @param genericTypeInfo the additional information or null
     */
    public record ElementType(String type, GenericTypeInfo genericTypeInfo) {
        /**
         * The type of values about which nothing is known.
         */
        public static final ElementType OBJECT = new ElementType(ConstantJavaType.LJAVA_LANG_OBJECT, null);

        /**
         * Get the type descriptor of an element in a list or a map, which holds objects only.
         *
         * @return the type descriptor
         */
        public String getBoxedType() {
            return ConstantJavaType.ABBR_VOID.equals(type)
                    ? ConstantJavaType.LJAVA_LANG_OBJECT : TypeConversionUtils.getWrapperType(type);
        }

        /**
         * Is the kind of the type the given one.
         *
         * @param kind the kind
         * @return true : yes, false : no
         */
        public boolean isKind(Kind kind) {
            return genericTypeInfo != null && genericTypeInfo.getKind() == kind;
        }

        /**
         * Replace the type parameters by type arguments.
         *
         * @param typeArguments the type arguments by the identity of the type parameter
         * @return the type
         */
        public ElementType substitute(Map<Object, ElementType> typeArguments) {
            if (genericTypeInfo == null || typeArguments.isEmpty()) {
                return this;
            }
            Object variable = genericTypeInfo.getVariable();
            if (variable != null) {
                return typeArguments.getOrDefault(variable, this);
            }
            GenericTypeInfo typeInfo = genericTypeInfo.substitute(typeArguments);
            return typeInfo == genericTypeInfo ? this : new ElementType(type, typeInfo);
        }

        /**
         * Get the additional information unless it only consists of constant values, which an assignment can change.
         *
         * @return the information or null
         */
        public GenericTypeInfo withoutLiterals() {
            return genericTypeInfo == null || genericTypeInfo.getLiterals() != null ? null : genericTypeInfo;
        }
    }
}
