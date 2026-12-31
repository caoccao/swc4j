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
import java.util.function.BinaryOperator;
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
    private static final int MAX_DECLARATION_EXPANSIONS = 4;
    private final Lazy<List<ElementType>> elementTypes;
    private final int hash;
    private final Object key;
    private final String keyType;
    private final Kind kind;
    private final Lazy<Map<String, ElementType>> members;
    private final Supplier<Set<String>> optionalMembers;
    private final BinaryOperator<ElementType> resolver;
    /**
     * The attributes of the declaration that do not make the type another one.
     */
    private final Traits traits;

    private GenericTypeInfo(
            Kind kind,
            String keyType,
            Object key,
            Supplier<List<ElementType>> elementTypes,
            Supplier<Map<String, ElementType>> members) {
        this(kind, keyType, key, elementTypes, members, Set::of, null, Traits.NONE);
    }

    private GenericTypeInfo(
            Kind kind,
            String keyType,
            Object key,
            Supplier<List<ElementType>> elementTypes,
            Supplier<Map<String, ElementType>> members,
            Supplier<Set<String>> optionalMembers,
            BinaryOperator<ElementType> resolver,
            Traits traits) {
        this.kind = kind;
        this.keyType = keyType;
        this.key = key;
        this.elementTypes = new Lazy<>(elementTypes);
        this.members = members == null ? null : new Lazy<>(members);
        this.optionalMembers = optionalMembers;
        this.resolver = resolver;
        this.traits = traits;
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
     * Create the information of constants whose types were inferred. A variable that gets one of them can also get other
     * values.
     *
     * @param values the values
     * @return the information
     */
    public static GenericTypeInfo ofConstants(Set<Object> values) {
        return new GenericTypeInfo(Kind.LITERAL, null, new Literals(Set.copyOf(values), true), List::of, null);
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
     * Create the information of the type of a member that depends on type parameters, as in {@code T[K]}.
     *
     * @param objectType the type of the object
     * @param indexType  the type of the name
     * @param resolver   gets the type of the member as soon as the type parameters are replaced
     * @return the information
     */
    public static GenericTypeInfo ofIndexedAccess(
            ElementType objectType, ElementType indexType, BinaryOperator<ElementType> resolver) {
        List<ElementType> types = List.of(objectType, indexType);
        return new GenericTypeInfo(Kind.INDEXED_ACCESS, null, types, () -> types, null, Set::of, resolver, Traits.NONE);
    }

    /**
     * Create the information of a type that has the members of several types.
     *
     * @param types the types, the first one is the type of the value in the class file
     * @param resolver the operation that combines the members after substitution
     * @return the information
     */
    public static GenericTypeInfo ofIntersection(List<ElementType> types, BinaryOperator<ElementType> resolver) {
        return new GenericTypeInfo(Kind.INTERSECTION, null, null, () -> List.copyOf(types), null, Set::of, resolver, Traits.NONE);
    }

    /**
     * Create an intersection whose member types are already known.
     *
     * @param types the intersected types
     * @return the intersection
     */
    public static GenericTypeInfo ofIntersection(List<ElementType> types) {
        return ofIntersection(types, null);
    }

    /**
     * Create the information of a type that consists of constant values.
     *
     * @param values the values
     * @return the information
     */
    public static GenericTypeInfo ofLiterals(Set<Object> values) {
        return new GenericTypeInfo(Kind.LITERAL, null, new Literals(Set.copyOf(values), false), List::of, null);
    }

    /**
     * Create the information of an object type.
     *
     * @param key     the identity of the type
     * @param members calculates the types of the members by name
     * @return the information
     */
    public static GenericTypeInfo ofObject(Object key, Supplier<Map<String, ElementType>> members) {
        return ofObject(key, members, Set::of);
    }

    /**
     * Create the information of an object type with optional members.
     *
     * @param key             the identity of the type
     * @param members         calculates the types of the members by name
     * @param optionalMembers calculates the names of the members that an object does not have to have
     * @return the information
     */
    public static GenericTypeInfo ofObject(
            Object key, Supplier<Map<String, ElementType>> members, Supplier<Set<String>> optionalMembers) {
        return new GenericTypeInfo(Kind.OBJECT, null, key, List::of, members, optionalMembers, null, Traits.NONE);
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

    /**
     * Get the same type for a value that can also be null or undefined.
     *
     * @return the information
     */
    public GenericTypeInfo asNullable() {
        return withTraits(new Traits(
                true, traits.isReadonly, traits.requiredParameterCount, traits.restIndex, traits.numberNames, traits.undefinedOnly));
    }

    /**
     * Get the same type for a value whose elements or members cannot change.
     *
     * @return the information
     */
    public GenericTypeInfo asReadonly() {
        return withTraits(new Traits(
                traits.isNullable, true, traits.requiredParameterCount, traits.restIndex, traits.numberNames, traits.undefinedOnly));
    }

    /** Are the members declared in a type literal, rather than inferred from an expression? */
    public boolean hasDeclaredMembers() {
        return key instanceof ObjectKey;
    }

    /** Identifies an alias across expansion with different arguments. */
    public Object getTraversalKey() {
        return key instanceof ObjectKey object ? object.declaration() : this;
    }

    record ObjectKey(Object declaration, Map<String, ElementType> arguments) {
    }

    private static Object getDeclaration(ElementType type) {
        GenericTypeInfo info = type.genericTypeInfo();
        if (info == null) {
            return null;
        }
        return info.key instanceof ObjectKey object ? object.declaration()
                : info.kind == Kind.CLASS && !info.getElementTypes().isEmpty() ? type.type() : null;
    }

    /** Explicit nesting such as {@code Box<Box<T>>} shrinks as we visit its arguments. */
    private static boolean hasNestedArgument(ElementType outer, ElementType inner, Object declaration) {
        GenericTypeInfo info = outer.genericTypeInfo();
        Collection<ElementType> arguments = info.key instanceof ObjectKey object
                ? object.arguments().values() : info.getElementTypes();
        for (ElementType argument : arguments) {
            if (inner.equals(argument) || declaration.equals(getDeclaration(argument)) && hasNestedArgument(argument, inner, declaration)) {
                return true;
            }
        }
        return false;
    }

    /**
     * Bound expansion of recursive declarations such as Node&lt;T[]&gt; whose instantiated types never repeat.
     * Exact pairs are handled by the caller's visited set. Allow several substitutions so nested parameters
     * can contribute to inference before cutting off the recursive branch.
     */
    public static boolean repeatsObjects(ElementType left, ElementType right, Set<List<ElementType>> path) {
        if (path.size() < MAX_DECLARATION_EXPANSIONS) {
            return false;
        }
        Object a = getDeclaration(left);
        Object b = getDeclaration(right);
        if (a == null || b == null) {
            return false;
        }
        int depth = 0;
        for (var pair : path) {
            if (a.equals(getDeclaration(pair.get(0))) && b.equals(getDeclaration(pair.get(1)))
                    && !hasNestedArgument(pair.get(0), left, a) && !hasNestedArgument(pair.get(1), right, b)
                    && ++depth == MAX_DECLARATION_EXPANSIONS) {
                return true;
            }
        }
        return false;
    }

    private void collectVariables(Set<Object> variables, Set<GenericTypeInfo> visitedTypes, Set<Object> activeObjects) {
        if (!visitedTypes.add(this)) {
            return;
        }
        if (kind == Kind.VARIABLE) {
            variables.add(key);
            return;
        }
        // An alias may recurse with different type arguments on every level.
        if (key instanceof ObjectKey object && !activeObjects.add(object.declaration())) {
            return;
        }
        List<ElementType> types = new ArrayList<>(elementTypes.get());
        // The members of an object type can contain the type itself in other forms, so only the direct ones count
        if (members != null) {
            members.get().values().stream().filter(type -> type.genericTypeInfo() != null
                    && type.genericTypeInfo().kind != Kind.OBJECT).forEach(types::add);
        }
        for (ElementType type : types) {
            if (type.genericTypeInfo() != null) {
                type.genericTypeInfo().collectVariables(variables, visitedTypes, activeObjects);
            }
        }
        if (key instanceof ObjectKey object) {
            activeObjects.remove(object.declaration());
        }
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
     * Get the types of the members of an object type for a comparison with another type. An integer of an object literal has
     * the type {@link Number}.
     *
     * @return the types by name or null if the type is no object type
     */
    public Map<String, ElementType> getComparedMembers() {
        Map<String, ElementType> types = getMembers();
        if (types == null || traits.numberNames.isEmpty()) {
            return types;
        }
        Map<String, ElementType> comparedTypes = new LinkedHashMap<>(types);
        traits.numberNames.forEach(name -> comparedTypes.computeIfPresent(name, (key, type) ->
                type.genericTypeInfo() == null ? new ElementType(ConstantJavaType.LJAVA_LANG_NUMBER, null) : type));
        return comparedTypes;
    }

    /**
     * Get the type that all elements of an array, a record or a tuple have.
     *
     * @return the type or null if there is no such type
     */
    public ElementType getElementType() {
        GenericTypeInfo typeInfo = resolve();
        List<ElementType> types = typeInfo.elementTypes.get();
        if (typeInfo.kind == Kind.TUPLE && typeInfo.traits.isReadonly && !types.isEmpty()
                && types.stream().allMatch(item -> ConstantJavaType.LJAVA_LANG_STRING.equals(item.type())
                && item.genericTypeInfo() != null && item.genericTypeInfo().getLiterals() != null)) {
            Set<Object> keys = new HashSet<>();
            types.forEach(item -> keys.addAll(item.genericTypeInfo().getLiterals()));
            return new ElementType(ConstantJavaType.LJAVA_LANG_STRING, ofLiterals(keys));
        }
        return switch (typeInfo.kind) {
            case ARRAY, RECORD -> types.get(0);
            case TUPLE -> !types.isEmpty() && types.stream().allMatch(type -> Objects.equals(type.type(), types.get(0).type())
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
        int rest = typeInfo.traits.restIndex;
        if (rest >= 0 && index >= rest) {
            return rest == types.size() - 1 ? types.get(rest) : getElementType();
        }
        return typeInfo.kind != Kind.TUPLE ? getElementType() : index < types.size() ? types.get(index) : null;
    }

    /** Resolve both ends of a tuple once the length of the literal is known. */
    public GenericTypeInfo forLength(int length) {
        GenericTypeInfo resolved = resolve();
        if (resolved != this) {
            return resolved.forLength(length);
        }
        int rest = traits.restIndex;
        if (rest < 0 || length < 0) {
            return this;
        }
        List<ElementType> types = getElementTypes();
        int suffix = types.size() - rest - 1;
        List<ElementType> expanded = new ArrayList<>();
        for (int i = 0; i < length; i++) {
            expanded.add(types.get(i < rest ? i : i < length - suffix ? rest : types.size() - length + i));
        }
        return ofTuple(expanded).withLength(length, -1);
    }

    public boolean hasRest() {
        return traits.restIndex >= 0;
    }

    /**
     * Get the types that this type consists of: the elements of a tuple, the members of a union or an intersection, or
     * the type arguments of a class. A type parameter has the types of its constraint.
     *
     * @return the types
     */
    public List<ElementType> getElementTypes() {
        GenericTypeInfo typeInfo = resolve();
        return typeInfo.kind == Kind.VARIABLE ? List.of() : typeInfo.elementTypes.get();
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
            return ((Literals) typeInfo.key).values;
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
     * Get the names of the members that an object of this type does not have to have.
     *
     * @return the names, which are empty if the type is no object type
     */
    public Set<String> getOptionalMembers() {
        GenericTypeInfo typeInfo = resolve();
        return typeInfo.kind == Kind.OBJECT ? typeInfo.optionalMembers.get() : Set.of();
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
     * Get the number of the first arguments that a call of a function needs, or the number of the elements that a tuple
     * needs.
     *
     * @return the number, which is -1 if it is not known
     */
    public int getRequiredParameterCount() {
        return resolve().traits.requiredParameterCount;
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

    /**
     * Get the type parameters that the type contains.
     *
     * @return the identities of the type parameters
     */
    public Set<Object> getVariables() {
        Set<Object> variables = new LinkedHashSet<>();
        collectVariables(variables, new HashSet<>(), new HashSet<>());
        return variables;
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
     * Is the type the one of a constant that has no type annotation.
     *
     * @return true : yes, false : no
     */
    public boolean isConstant() {
        return kind == Kind.LITERAL && ((Literals) key).isConstant;
    }

    /**
     * Does the declared type contain null or undefined. This is only known for unions and constant values.
     *
     * @return true : yes, false : no, or it is not known
     */
    public boolean isNullable() {
        return traits.isNullable;
    }

    /**
     * Is a number of elements possible for a tuple.
     *
     * @param minCount the smallest number of elements that a value can have
     * @param maxCount the largest number of elements that a value can have
     * @return true : yes, or the declaration of the tuple is not known, false : no
     */
    public boolean isPossibleLength(int minCount, int maxCount) {
        GenericTypeInfo typeInfo = resolve();
        int requiredCount = typeInfo.traits.requiredParameterCount;
        return typeInfo.kind != Kind.TUPLE || requiredCount < 0 || maxCount >= requiredCount
                && (typeInfo.traits.restIndex >= 0 || minCount <= typeInfo.elementTypes.get().size());
    }

    /**
     * Does the type forbid to change the elements or the members of its value.
     *
     * @return true : yes, false : no
     */
    public boolean isReadonly() {
        return traits.isReadonly;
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
            return typeInfo != null && types.stream().allMatch(type -> typeInfo.equals(type.genericTypeInfo())
                    && (typeInfo.kind != Kind.CLASS || type.type().equals(types.get(0).type())))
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
        if (resolver != null) {
            return ElementType.OBJECT.withTypeInfo(this).substitute(typeArguments).genericTypeInfo();
        }
        Supplier<List<ElementType>> types = () -> elementTypes.get().stream()
                .map(elementType -> elementType.substitute(typeArguments)).toList();
        if (key == null) {
            List<ElementType> substitutedTypes = types.get();
            return substitutedTypes.equals(elementTypes.get())
                    ? this : new GenericTypeInfo(kind, keyType, null, () -> substitutedTypes, null).withTraits(traits);
        }
        Object substitutedKey;
        if (key instanceof ObjectKey object) {
            Map<String, ElementType> arguments = new LinkedHashMap<>();
            object.arguments().forEach((name, value) -> arguments.put(name, value.substitute(typeArguments)));
            substitutedKey = new ObjectKey(object.declaration(), arguments);
        } else {
            substitutedKey = List.of(key, typeArguments);
        }
        return new GenericTypeInfo(kind, keyType, substitutedKey, types, members == null ? null : () -> {
            Map<String, ElementType> substitutedMembers = new LinkedHashMap<>();
            members.get().forEach((name, type) -> substitutedMembers.put(name, type.substitute(typeArguments)));
            return substitutedMembers;
        }, optionalMembers, null, traits);
    }

    /**
     * Get the same tuple type with the number of its elements.
     *
     * @param requiredCount the number of the elements that are not optional
     * @param restIndex     the repeated element, or -1
     * @return the information
     */
    public GenericTypeInfo withLength(int requiredCount, int restIndex) {
        return withTraits(new Traits(
                traits.isNullable, traits.isReadonly, requiredCount, restIndex, traits.numberNames, traits.undefinedOnly));
    }

    /**
     * Get the same object type with the members that are integers.
     *
     * @param names the names of the members
     * @return the information
     */
    public GenericTypeInfo withNumberNames(Set<String> names) {
        return withTraits(new Traits(traits.isNullable, traits.isReadonly, traits.requiredParameterCount, traits.restIndex,
                Set.copyOf(names), traits.undefinedOnly));
    }

    /**
     * Get the same function type with the number of the arguments that a call needs.
     *
     * @param count the number
     * @return the information
     */
    public GenericTypeInfo withRequiredParameterCount(int count) {
        return withTraits(new Traits(
                traits.isNullable, traits.isReadonly, count, traits.restIndex, traits.numberNames, traits.undefinedOnly));
    }

    /** A null JVM value of this type represents undefined. */
    public boolean isUndefinedOnly() {
        return traits.undefinedOnly;
    }

    public GenericTypeInfo withUndefined() {
        return withTraits(new Traits(traits.isNullable, traits.isReadonly, traits.requiredParameterCount,
                traits.restIndex, traits.numberNames, true));
    }

    private GenericTypeInfo withTraits(Traits newTraits) {
        return newTraits.equals(traits) ? this : new GenericTypeInfo(kind, keyType, key, elementTypes::get,
                members == null ? null : members::get, optionalMembers, resolver, newTraits);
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
         * The type of a member of a type parameter.
         */
        INDEXED_ACCESS,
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
     * A member of an enum as the value of a type that consists of constants.
     *
     * @param type the type descriptor of the enum
     * @param name the name of the member
     */
    public record EnumMember(String type, String name) {
    }

    /**
     * The values of a type that consists of constants.
     *
     * @param values     the values
     * @param isConstant true if the type was inferred from the value of a constant
     */
    private record Literals(Set<Object> values, boolean isConstant) {
    }

    /**
     * The attributes of a declaration. Two types that only differ in them are equal.
     *
     * @param isNullable             true if the value can be null or undefined
     * @param isReadonly             true if the elements or the members of the value cannot change
     * @param requiredParameterCount the number of the arguments that a call of a function needs, or the number of the
     *                               elements that a tuple needs, -1 if it is not known
     * @param restIndex              the repeated element, or -1
     * @param numberNames            the names of the members that are integers in an object literal. The Java type of such a
     *                               member is not known, because it can get a fraction later.
     * @param undefinedOnly          true if a null value can only represent undefined
     */
    private record Traits(
            boolean isNullable,
            boolean isReadonly,
            int requiredParameterCount,
            int restIndex,
            Set<String> numberNames,
            boolean undefinedOnly) {
        private static final Traits NONE = new Traits(false, false, -1, -1, Set.of(), false);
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

        /** The JVM result of a function whose only possible value is null. */
        public static final ElementType NULL_RESULT = OBJECT.withTypeInfo(ofLiterals(Set.of()).asNullable());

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
         * A null-only function gives no result type to a neighboring function literal.
         *
         * @return true if the only result is null
         */
        public boolean returnsOnlyNull() {
            return isKind(Kind.FUNCTION) && NULL_RESULT.equals(genericTypeInfo.getReturnType());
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
            if (genericTypeInfo.resolver != null) {
                List<ElementType> types = genericTypeInfo.elementTypes.get();
                List<ElementType> substitutedTypes =
                        types.stream().map(elementType -> elementType.substitute(typeArguments)).toList();
                return substitutedTypes.equals(types)
                        ? this : substitutedTypes.stream().reduce(genericTypeInfo.resolver).orElse(this);
            }
            GenericTypeInfo typeInfo = genericTypeInfo.substitute(typeArguments);
            return typeInfo == genericTypeInfo ? this : new ElementType(type, typeInfo);
        }

        /**
         * Get the same type with other additional information.
         *
         * @param typeInfo the information or null
         * @return the type
         */
        public ElementType withTypeInfo(GenericTypeInfo typeInfo) {
            return new ElementType(type, typeInfo);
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
