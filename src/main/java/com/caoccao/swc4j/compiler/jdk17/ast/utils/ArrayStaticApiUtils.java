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

import java.lang.reflect.Array;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Utility class for Array static methods matching JavaScript Array API semantics.
 * <p>
 * Provides static helper methods that correspond to JavaScript's Array constructor methods.
 */
public final class ArrayStaticApiUtils {
    private ArrayStaticApiUtils() {
        // Prevent instantiation
    }

    /**
     * Add the elements of a spread value to a list.
     *
     * @param target the list
     * @param source the value
     * @param types  the type of all elements, or the types of a tuple by position, null for elements that stay the same
     */
    public static void addElements(List<Object> target, Object source, Class<?>[] types) {
        int index = 0;
        for (Object element : new ArrayList<Object>(toList(source))) {
            Class<?> type = types.length == 1 ? types[0] : index < types.length ? types[index] : null;
            target.add(ObjectApiUtils.toElement(element, type));
            index++;
        }
    }

    /**
     * JavaScript-compatible Array.from() that creates an ArrayList from an array-like or iterable object.
     * <p>
     * Supports:
     * - CharSequence (strings) - converts each character to a string
     * - Map - converts entries to [key, value] pairs
     * - Iterable - copies all elements
     * - Java arrays - copies all elements
     *
     * @param object the object to convert to an ArrayList
     * @return ArrayList containing elements from the source, or empty list if null/unsupported
     */
    public static ArrayList<Object> from(Object object) {
        Object value = ObjectApiUtils.toValue(object);
        ArrayList<Object> result = new ArrayList<>();
        if (value == null) {
            return result;
        }
        if (value instanceof CharSequence sequence) {
            // A string is iterated by characters, not by the two halves of an emoji
            String string = sequence.toString();
            for (int i = 0; i < string.length(); ) {
                String character = StringApiUtils.characterAt(string, i);
                result.add(character);
                i += character.length();
            }
            return result;
        }
        if (value instanceof Map<?, ?> map) {
            for (var entry : map.entrySet()) {
                ArrayList<Object> pair = new ArrayList<>(2);
                pair.add(entry.getKey());
                pair.add(entry.getValue());
                result.add(pair);
            }
            return result;
        }
        if (value instanceof Iterable<?> iterable) {
            for (Object element : iterable) {
                result.add(element);
            }
            return result;
        }
        Class<?> valueClass = value.getClass();
        if (valueClass.isArray()) {
            int length = Array.getLength(value);
            for (int i = 0; i < length; i++) {
                result.add(Array.get(value, i));
            }
            return result;
        }
        return result;
    }

    /**
     * JavaScript-compatible Array.from() with a declared type of the elements.
     *
     * @param object the object to convert to an ArrayList
     * @param type   the type of the elements
     * @return the new list
     */
    public static ArrayList<Object> from(Object object, Class<?> type) {
        ArrayList<Object> result = from(object);
        result.replaceAll(element -> ObjectApiUtils.toElement(element, type));
        return result;
    }

    /**
     * JavaScript-compatible Array.isArray() that checks if an object is an array.
     * <p>
     * Returns true for:
     * - List instances (including ArrayList)
     * - Java native arrays (e.g., int[], Object[])
     *
     * @param object the object to check
     * @return true if the value is an array or List, false otherwise
     */
    public static boolean isArray(Object object) {
        Object value = ObjectApiUtils.unwrap(object);
        if (value == null) {
            return false;
        }
        if (value instanceof List) {
            return true;
        }
        return value.getClass().isArray();
    }

    /**
     * Copy a Java array to a list.
     *
     * @param object the array, or another value
     * @return the list, or the value itself if it is no array
     */
    public static Object ofArray(Object object) {
        Object value = ObjectApiUtils.unwrap(object);
        return value != null && value.getClass().isArray() ? from(value) : value;
    }

    /**
     * Copy a list, or an array with other elements, to a Java array. Numbers are converted to the type of the elements.
     *
     * @param object    the list, the array or another value
     * @param arrayType the type of the array
     * @return the array, or the value itself if it has the type already or if it has no elements
     */
    public static Object toArray(Object object, Class<?> arrayType) {
        Object value = ObjectApiUtils.unwrap(object);
        boolean isArray = value != null && value.getClass().isArray();
        if (arrayType.isInstance(value) || !isArray && !(value instanceof List<?>)) {
            return value;
        }
        Class<?> elementType = arrayType.getComponentType();
        List<?> list = isArray ? from(value) : (List<?>) value;
        Object result = Array.newInstance(elementType, list.size());
        int index = 0;
        for (Object element : list) {
            Object convertedElement = elementType.isArray()
                    ? toArray(element, elementType) : MemberApiUtils.convert(element, elementType);
            if (convertedElement == null && elementType.isPrimitive()) {
                throw new NullPointerException("null cannot be an element of " + elementType.getName() + "[]");
            }
            if (convertedElement != null && !elementType.isPrimitive() && !elementType.isInstance(convertedElement)) {
                throw new ClassCastException(convertedElement.getClass().getName() + " cannot be an element of "
                        + elementType.getName() + "[]");
            }
            Array.set(result, index++, convertedElement);
        }
        return result;
    }

    /**
     * Get the elements of a value for a for-of loop.
     *
     * @param object the value
     * @return the value itself if it is iterable, otherwise its elements
     */
    public static Iterable<?> toIterable(Object object) {
        Object value = ObjectApiUtils.toValue(object);
        return value instanceof Iterable<?> iterable ? iterable : toList(value);
    }

    /**
     * Get the elements of a value for an array pattern.
     *
     * @param object the value
     * @return the value itself if it is a list, otherwise a list of its elements
     */
    public static List<?> toList(Object object) {
        Object value = ObjectApiUtils.toValue(object);
        if (value instanceof List<?> list) {
            return list;
        }
        if (value == null) {
            throw new NullPointerException("null is not iterable");
        }
        if (value instanceof Iterable<?> || value instanceof CharSequence || value instanceof Map<?, ?>
                || value.getClass().isArray()) {
            return from(value);
        }
        throw new ClassCastException(value.getClass().getName() + " is not iterable");
    }
}
