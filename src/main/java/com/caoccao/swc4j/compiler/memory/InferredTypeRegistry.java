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

package com.caoccao.swc4j.compiler.memory;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;

import java.util.ArrayDeque;
import java.util.Deque;
import java.util.IdentityHashMap;
import java.util.Map;

/**
 * The types of variables and fields that have no type annotation, but get values that do not fit the type of their
 * initializer.
 * <p>
 * {@code let sum = 0} is an int until the program adds a fraction to it. The assignment is found while the code is
 * generated, so the program is compiled again with the wider type.
 */
public final class InferredTypeRegistry {
    /**
     * The variables and fields that get the value of another one, by the other one.
     */
    private final Map<ISwc4jAst, Map<ISwc4jAst, String>> targets = new IdentityHashMap<>();
    private final Map<ISwc4jAst, String> types = new IdentityHashMap<>();
    private boolean changed;

    /**
     * Get the type of a variable or a field that also has to keep another value.
     */
    private static String getWidenedType(String type, String valueType) {
        if (!TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))) {
            return type;
        }
        if (TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(valueType))) {
            String primitiveType = TypeResolver.getWidenedType(type, valueType);
            // An int also holds the values of the smaller types
            return primitiveType.equals(TypeResolver.getWidenedType(type, type)) ? type
                    : TypeConversionUtils.isPrimitiveType(type)
                    ? primitiveType : TypeConversionUtils.getWrapperType(primitiveType);
        }
        // Only the program knows whether the number has a fraction
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(valueType) || ConstantJavaType.LJAVA_LANG_NUMBER.equals(valueType)) {
            return ConstantJavaType.ABBR_DOUBLE.equals(TypeConversionUtils.getPrimitiveType(type))
                    ? type : ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        return type;
    }

    /**
     * Remember that a variable or a field gets a value that depends on the value of another one. If the type of the
     * source becomes wider, the target adapts at once, and the program is not compiled again for each of them.
     *
     * @param source      the declaration of the source
     * @param declaration the declaration of the target
     * @param type        the current type of the target
     */
    public void addTarget(ISwc4jAst source, ISwc4jAst declaration, String type) {
        if (source != declaration
                && targets.computeIfAbsent(source, key -> new IdentityHashMap<>()).put(declaration, type) == null
                && types.containsKey(source)) {
            widen(declaration, type, types.get(source));
        }
    }

    /**
     * Forget all types.
     */
    public void clear() {
        targets.clear();
        types.clear();
        changed = false;
    }

    /**
     * Get the type of a variable or a field.
     *
     * @param declaration the declaration
     * @param type        the type of the initializer
     * @return the type that fits all values
     */
    public String getType(ISwc4jAst declaration, String type) {
        return types.getOrDefault(declaration, type);
    }

    /**
     * Has a type changed since the start of the current compilation.
     *
     * @return true if the program has to be compiled again
     */
    public boolean isChanged() {
        return changed;
    }

    /**
     * Start to compile the program.
     */
    public void start() {
        changed = false;
    }

    /**
     * Adapt the type of a variable or a field to an assigned value.
     *
     * @param declaration the declaration or null if the type was declared
     * @param type        the current type
     * @param valueType   the type of the value or null for the null literal
     */
    public void widen(ISwc4jAst declaration, String type, String valueType) {
        if (declaration == null || valueType == null) {
            return;
        }
        Deque<Assignment> assignments = new ArrayDeque<>();
        assignments.add(new Assignment(declaration, type, valueType));
        while (!assignments.isEmpty()) {
            Assignment assignment = assignments.remove();
            String currentType = types.getOrDefault(assignment.declaration, assignment.type);
            String widenedType = getWidenedType(currentType, assignment.valueType);
            if (!widenedType.equals(currentType)) {
                types.put(assignment.declaration, widenedType);
                changed = true;
                targets.getOrDefault(assignment.declaration, Map.of()).forEach((target, targetType) ->
                        assignments.add(new Assignment(target, targetType, widenedType)));
            }
        }
    }

    /**
     * Turn a variable or a field that starts with a member of an enum into a number, because the program calculates with
     * it.
     *
     * @param declaration the declaration or null if the type was declared
     * @param valueType   the type of the values of the enum
     */
    public void widenEnum(ISwc4jAst declaration, String valueType) {
        if (declaration != null && !types.containsKey(declaration)) {
            types.put(declaration, valueType);
            changed = true;
        }
    }

    /**
     * An assignment of a value to a variable or a field.
     */
    private record Assignment(ISwc4jAst declaration, String type, String valueType) {
    }
}
