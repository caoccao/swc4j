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
import java.util.List;
import java.util.Map;

/**
 * Member access at runtime for objects whose static type is erased, such as the elements of a list.
 */
public final class ObjectApiUtils {
    private static final String LENGTH = "length";

    private ObjectApiUtils() {
    }

    /**
     * Copy the entries of an object into an object literal, as {@code {...source}} does.
     *
     * @param target the new object
     * @param source the object, null has no entries
     */
    public static void copyMembers(Map<Object, Object> target, Object source) {
        if (source instanceof Map<?, ?> map) {
            target.putAll(map);
        } else if (source != null) {
            throw new ClassCastException("Cannot spread " + source.getClass().getName() + " in an object");
        }
    }

    private static RuntimeException getAccessException(Object object, Object key) {
        return object == null
                ? new NullPointerException("Cannot access member " + key + " of null")
                : new ClassCastException("Cannot access member " + key + " of " + object.getClass().getName());
    }

    /**
     * Get a member of an object. A list, an array and a string have elements and a length.
     *
     * @param object the object
     * @param key    the key
     * @return the value, null if the map, the list or the string does not have the member
     */
    public static Object getMember(Object object, Object key) {
        if (object instanceof Map<?, ?> map) {
            return map.get(key);
        }
        if (object instanceof List<?> list) {
            return LENGTH.equals(key) ? list.size() : ArrayListApiUtils.get(list, toIndex(key));
        }
        if (object instanceof String string) {
            return LENGTH.equals(key) ? string.length() : StringApiUtils.characterAtOrNull(string, toIndex(key));
        }
        if (object != null && object.getClass().isArray()) {
            return LENGTH.equals(key) ? Array.getLength(object) : Array.get(object, toIndex(key));
        }
        if (object instanceof Throwable throwable && key instanceof String name) {
            switch (name) {
                case "cause" -> {
                    return ErrorApiUtils.getCause(throwable);
                }
                case "message" -> {
                    return ErrorApiUtils.getMessage(throwable);
                }
                case "name" -> {
                    return ErrorApiUtils.getName(throwable);
                }
                case "stack" -> {
                    return ErrorApiUtils.getStack(throwable);
                }
                default -> {
                }
            }
        }
        throw getAccessException(object, key);
    }

    /**
     * Check if a map has a key.
     *
     * @param key the key
     * @param map the map
     * @return true if the map contains the key or its string form, which is the key in an object literal
     */
    public static boolean hasMember(Object key, Map<?, ?> map) {
        return map.containsKey(key) || !(key instanceof String) && map.containsKey(String.valueOf(key));
    }

    /**
     * Tell if a list has an index.
     *
     * @param key  the index
     * @param list the list
     * @return true if the index is in the bounds of the list
     */
    public static boolean hasMember(Object key, List<?> list) {
        return isIndex(key, list.size());
    }

    /**
     * Tell if a string has an index.
     *
     * @param key    the index
     * @param string the string
     * @return true if the index is in the bounds of the string
     */
    public static boolean hasMember(Object key, String string) {
        return isIndex(key, string.length());
    }

    private static boolean isIndex(Object key, int length) {
        double index;
        if (key instanceof Number number) {
            index = number.doubleValue();
        } else {
            try {
                index = Integer.parseInt(String.valueOf(key));
            } catch (NumberFormatException e) {
                return false;
            }
        }
        return index >= 0 && index < length && index == Math.rint(index);
    }

    /**
     * Set a member of a map, a list or an array.
     *
     * @param object the object
     * @param key    the key or the index
     * @param value  the value
     */
    @SuppressWarnings("unchecked")
    public static void setMember(Object object, Object key, Object value) {
        if (object instanceof Map<?, ?> map) {
            ((Map<Object, Object>) map).put(key, value);
        } else if (object instanceof List<?> list) {
            if (LENGTH.equals(key)) {
                ArrayListApiUtils.setLength((List<Object>) list, ((Number) value).intValue());
            } else {
                ArrayListApiUtils.set((List<Object>) list, toIndex(key), value);
            }
        } else if (object != null && object.getClass().isArray()) {
            Array.set(object, toIndex(key), value);
        } else {
            throw getAccessException(object, key);
        }
    }

    /**
     * Get the index that a key stands for.
     *
     * @param key the key
     * @return the index or -1 if the key is no index
     */
    private static int toIndex(Object key) {
        if (key instanceof Number number) {
            return toIndex(number.doubleValue());
        }
        try {
            return Integer.parseInt(String.valueOf(key));
        } catch (NumberFormatException e) {
            return -1;
        }
    }

    /**
     * Get the index that a number stands for.
     *
     * @param key the number
     * @return the index or -1 if the number is negative, too large or no integer
     */
    public static int toIndex(double key) {
        return key >= 0 && key <= Integer.MAX_VALUE && key == Math.rint(key) ? (int) key : -1;
    }

    /**
     * Get the result of typeof.
     *
     * @param value the value
     * @return the name of the type
     */
    public static String typeOf(Object value) {
        if (value instanceof String) {
            return "string";
        }
        if (value instanceof Number || value instanceof Character) {
            return "number";
        }
        return value instanceof Boolean ? "boolean" : "object";
    }
}
