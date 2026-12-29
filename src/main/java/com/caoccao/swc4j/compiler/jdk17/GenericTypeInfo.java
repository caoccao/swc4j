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

import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;

import java.util.List;

/**
 * The declared types of the content of a collection: {@code Array<double>}, {@code [int, String]} or
 * {@code Record<String, long>}. The JVM type of the collection does not contain them.
 *
 * @param keyType      the type descriptor of the keys of a record, null for arrays and tuples
 * @param elementTypes the types of the elements or the values. An array or a record has one, a tuple has one per
 *                     position.
 * @param isTuple      true if each position has a type of its own
 */
public record GenericTypeInfo(String keyType, List<ElementType> elementTypes, boolean isTuple) {
    /**
     * Get the type info of an array.
     *
     * @param elementType the type of the elements
     * @return the type info
     */
    public static GenericTypeInfo ofArray(ElementType elementType) {
        return new GenericTypeInfo(null, List.of(elementType), false);
    }

    /**
     * Get the type info of a record.
     *
     * @param keyType   the type descriptor of the keys
     * @param valueType the type of the values
     * @return the type info
     */
    public static GenericTypeInfo ofRecord(String keyType, ElementType valueType) {
        return new GenericTypeInfo(keyType, List.of(valueType), false);
    }

    /**
     * Get the type info of a tuple.
     *
     * @param elementTypes the types of the positions
     * @return the type info
     */
    public static GenericTypeInfo ofTuple(List<ElementType> elementTypes) {
        return new GenericTypeInfo(null, List.copyOf(elementTypes), true);
    }

    /**
     * Get the type of the elements of an array or the values of a record.
     *
     * @return the type or null if a tuple has different types
     */
    public ElementType getElementType() {
        return isTuple && elementTypes.stream().distinct().count() != 1 ? null : elementTypes.get(0);
    }

    /**
     * Get the type of the element at a position.
     *
     * @param index the position
     * @return the type or null if a tuple does not have the position
     */
    public ElementType getElementType(int index) {
        return !isTuple ? elementTypes.get(0) : index < elementTypes.size() ? elementTypes.get(index) : null;
    }

    /**
     * Check if this is the type of an object with keys.
     *
     * @return true for a record, false for an array or a tuple
     */
    public boolean isRecord() {
        return keyType != null;
    }

    /**
     * The type of an element.
     *
     * @param type            the declared type descriptor
     * @param genericTypeInfo the content if the element is a collection as well, otherwise null
     */
    public record ElementType(String type, GenericTypeInfo genericTypeInfo) {
        /**
         * Get the type of the object in the collection.
         *
         * @return the type descriptor, which is the wrapper type for a primitive type
         */
        public String getBoxedType() {
            return TypeConversionUtils.getWrapperType(type);
        }
    }
}
