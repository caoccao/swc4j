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

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.BiPredicate;
import java.util.function.Predicate;

/**
 * The types that type guards, such as {@code x instanceof C} or {@code typeof x === "string"}, give to variables and
 * members in a part of a function.
 * <p>
 * A reference is a list that starts with the variable, with {@code this} or with a module variable, followed by the names
 * of the members.
 */
public final class TypeNarrowing {
    private final List<Map<List<Object>, NarrowedType>> scopes = new ArrayList<>();
    private boolean isTrusting;
    private int version;

    /**
     * Start the parts of the function again that {@link #removeFrom} has ended.
     *
     * @param typeNarrowing the types
     */
    public void addAll(TypeNarrowing typeNarrowing) {
        scopes.addAll(typeNarrowing.scopes);
        version++;
    }

    /**
     * Forget all types.
     */
    public void clear() {
        scopes.clear();
        version++;
    }

    /**
     * Remember that references may have another value than the type guard has seen, because a function that is called or an
     * assignment to another name of the same object can change them.
     *
     * @param filter tests a reference and its names
     */
    public void doubt(BiPredicate<List<Object>, List<String>> filter) {
        Map<List<Object>, NarrowedType> doubtfulTypes = new HashMap<>();
        Set<List<Object>> references = new HashSet<>();
        for (int i = scopes.size() - 1; i >= 0; i--) {
            scopes.get(i).forEach((reference, narrowedType) -> {
                if (references.add(reference) && narrowedType.type != null && !narrowedType.isDoubtful
                        && filter.test(reference, narrowedType.path)) {
                    doubtfulTypes.put(reference, new NarrowedType(narrowedType.type, narrowedType.path, true));
                }
            });
        }
        if (!doubtfulTypes.isEmpty()) {
            scopes.get(scopes.size() - 1).putAll(doubtfulTypes);
            version++;
        }
    }

    /**
     * Start a part of a function in which some references have another type.
     *
     * @param types the types by reference
     */
    public void enterScope(Map<List<Object>, NarrowedType> types) {
        scopes.add(new HashMap<>(types));
        version += types.isEmpty() ? 0 : 1;
    }

    /**
     * End the part of the function that started last.
     */
    public void exitScope() {
        version += scopes.remove(scopes.size() - 1).isEmpty() ? 0 : 1;
    }

    /**
     * Give references their declared type again until the current part of the function ends, because they get another
     * value.
     *
     * @param filter tests the names of a reference
     */
    public void forget(Predicate<List<String>> filter) {
        Map<List<Object>, NarrowedType> forgottenTypes = new HashMap<>();
        Set<List<Object>> references = new HashSet<>();
        for (int i = scopes.size() - 1; i >= 0; i--) {
            scopes.get(i).forEach((reference, narrowedType) -> {
                // Only the innermost type of a reference counts
                if (references.add(reference) && narrowedType.type != null && filter.test(narrowedType.path)) {
                    forgottenTypes.put(reference, new NarrowedType(null, narrowedType.path));
                }
            });
        }
        if (!forgottenTypes.isEmpty()) {
            scopes.get(scopes.size() - 1).putAll(forgottenTypes);
            version++;
        }
    }

    /**
     * Get the number of the parts of the function that are not ended yet.
     *
     * @return the number
     */
    public int getDepth() {
        return scopes.size();
    }

    /**
     * Get the type of a reference in the current part of the function and how certain it is.
     *
     * @param reference the reference
     * @return the type or null if no type guard applies
     */
    public NarrowedType getNarrowedType(List<Object> reference) {
        for (int i = scopes.size() - 1; i >= 0; i--) {
            NarrowedType narrowedType = scopes.get(i).get(reference);
            if (narrowedType != null) {
                return narrowedType;
            }
        }
        return null;
    }

    /**
     * Get the type of a reference in the current part of the function.
     *
     * @param reference the reference
     * @return the type or null if no type guard applies
     */
    public GenericTypeInfo.ElementType getType(List<Object> reference) {
        NarrowedType narrowedType = getNarrowedType(reference);
        return narrowedType == null ? null : narrowedType.type;
    }

    /**
     * Get a number that changes with the types.
     *
     * @return the version
     */
    public int getVersion() {
        return version;
    }

    /**
     * Is there no type guard in the current part of the function.
     *
     * @return true : yes, false : no
     */
    public boolean isEmpty() {
        return scopes.stream().allMatch(Map::isEmpty);
    }

    /**
     * Is a doubtful type used like a certain one.
     *
     * @return true : yes, false : no
     */
    public boolean isTrusting() {
        return isTrusting;
    }

    /**
     * End the last parts of the function.
     *
     * @param depth the number of the parts that stay
     * @return the types of the others
     */
    public TypeNarrowing removeFrom(int depth) {
        TypeNarrowing typeNarrowing = new TypeNarrowing();
        List<Map<List<Object>, NarrowedType>> innerScopes = scopes.subList(depth, scopes.size());
        typeNarrowing.scopes.addAll(innerScopes);
        innerScopes.clear();
        version++;
        return typeNarrowing;
    }

    /**
     * Use a doubtful type like a certain one, for example to find out what the source code expects.
     *
     * @param isTrusting true : yes, false : no
     */
    public void setTrusting(boolean isTrusting) {
        this.isTrusting = isTrusting;
        version++;
    }

    /**
     * Set types in the current part of the function.
     *
     * @param types the types by reference
     */
    public void setTypes(Map<List<Object>, NarrowedType> types) {
        scopes.get(scopes.size() - 1).putAll(types);
        version++;
    }

    /**
     * The type that a type guard gives to a reference.
     *
     * @param type       the type or null for the declared type
     * @param path       the names of the variable and the members
     * @param isDoubtful true if other code can have changed the value since the type guard
     */
    public record NarrowedType(GenericTypeInfo.ElementType type, List<String> path, boolean isDoubtful) {
        /**
         * Constructs a type that is certain.
         *
         * @param type the type or null for the declared type
         * @param path the names of the variable and the members
         */
        public NarrowedType(GenericTypeInfo.ElementType type, List<String> path) {
            this(type, path, false);
        }
    }
}
