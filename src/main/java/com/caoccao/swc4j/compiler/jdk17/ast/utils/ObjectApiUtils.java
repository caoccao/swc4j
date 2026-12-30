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

import com.caoccao.swc4j.compiler.utils.JsNumberUtils;
import com.caoccao.swc4j.exceptions.JsRangeError;

import java.lang.reflect.Array;
import java.util.*;

/**
 * Member access and conversions at runtime for objects whose static type is erased, such as the elements of a list.
 */
public final class ObjectApiUtils {
    private static final String LENGTH = "length";

    private ObjectApiUtils() {
    }

    /**
     * Copy the entries of an object into an object literal, as {@code {...source}} does.
     *
     * @param target  the new object
     * @param source  the object, null has no entries
     * @param keyType the type of the keys of the new object, or null if they stay the same
     */
    public static void copyMembers(Map<Object, Object> target, Object source, Class<?> keyType) {
        Object object = unwrap(source);
        if (object instanceof Map<?, ?> map) {
            // A map never has two forms of the same key
            map.forEach((key, value) -> target.put(keyType == null ? key
                    : keyType == String.class ? toText(key) : toKey(key, keyType), value));
        } else if (object != null) {
            if (object instanceof List<?> || object instanceof String || object.getClass().isArray()
                    || !isInstance(object)) {
                throw new ClassCastException("Cannot spread " + object.getClass().getName() + " in an object");
            }
            for (String name : MemberApiUtils.getNames(object)) {
                target.put(keyType == null || keyType == String.class
                        ? name : toKey(name, keyType), getMember(object, name));
            }
        }
    }

    /**
     * Delete a member of an object. An element of a list is removed.
     *
     * @param object the object
     * @param key    the key
     * @return true
     */
    public static boolean deleteMember(Object object, Object key) {
        Object target = unwrap(object);
        if (target instanceof Map<?, ?> map) {
            Object otherKey = map.containsKey(key) ? null : getOtherKey(map, key);
            map.remove(otherKey == null ? key : otherKey);
        } else if (target instanceof List<?> list) {
            int index = toIndex(key);
            if (index >= 0 && index < list.size()) {
                list.remove(index);
            }
        } else if (target instanceof IndexedValue indexedValue && !MemberApiUtils.isDeclared(target, toText(key))) {
            indexedValue.getIndexedMembers().remove(toText(key));
        } else if (target == null || !MemberApiUtils.setProperty(target, toText(key), null)) {
            throw getAccessException(target, key);
        }
        return true;
    }

    private static RuntimeException getAccessException(Object object, Object key) {
        return object == null
                ? new NullPointerException("Cannot access member " + key + " of null")
                : new ClassCastException("Cannot set member " + key + ", because " + object.getClass().getName()
                + " has no such member that can be assigned");
    }

    /**
     * Get the names of the members of an object in the order of JavaScript: the indexes first, then the other names in
     * the order of their creation.
     *
     * @param value the object, null has no members
     * @return the names
     */
    public static List<String> getKeys(Object value) {
        Object object = unwrap(value);
        int length = object instanceof List<?> list ? list.size() : object instanceof String string ? string.length()
                : object != null && object.getClass().isArray() ? Array.getLength(object) : -1;
        List<String> keys = new ArrayList<>();
        for (int i = 0; i < length; i++) {
            keys.add(String.valueOf(i));
        }
        if (length < 0 && object != null) {
            if (object instanceof Map<?, ?> map) {
                map.keySet().forEach(key -> keys.add(toText(key)));
            } else if (isInstance(object)) {
                keys.addAll(MemberApiUtils.getNames(object));
            }
            sortKeys(keys);
        }
        return keys;
    }

    /**
     * Get a member of an object. A list, an array and a string have elements and a length. The members of an instance are
     * its public fields and accessors.
     *
     * @param value the object
     * @param key   the key
     * @return the value, null if the object does not have the member
     */
    public static Object getMember(Object value, Object key) {
        Object object = unwrap(value);
        if (object instanceof Map<?, ?> map) {
            Object entry = map.get(key);
            Object otherKey = entry != null || map.containsKey(key) ? null : getOtherKey(map, key);
            return otherKey == null ? entry : map.get(otherKey);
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
        if (object == null) {
            throw getAccessException(null, key);
        }
        String name = toText(key);
        Optional<Object[]> property = isInstance(object) ? MemberApiUtils.getProperty(object, name) : Optional.empty();
        if (property.isPresent()) {
            return property.get()[0];
        }
        if (object instanceof IndexedValue indexedValue && indexedValue.getIndexedMembers().containsKey(name)) {
            return indexedValue.getIndexedMembers().get(name);
        }
        return MemberApiUtils.hasMethod(object, name) ? new MethodValue(object, name) : null;
    }

    /**
     * Get the public properties of an instance of any class with their values.
     *
     * @param object the object
     * @return the values by name
     */
    public static Map<String, Object> getMembers(Object object) {
        Map<String, Object> members = new LinkedHashMap<>();
        getKeys(object).forEach(name -> members.put(name, getMember(object, name)));
        return members;
    }

    /**
     * Get another form of a key that a map can contain: the keys of an object are strings, and the keys of a record can
     * be numbers.
     */
    private static Object getOtherKey(Map<?, ?> map, Object key) {
        Object firstKey = map.isEmpty() ? null : map.keySet().iterator().next();
        if (firstKey instanceof Number || firstKey instanceof Character) {
            Object numericKey = toKey(key, firstKey.getClass());
            if (numericKey != key) {
                return numericKey;
            }
        }
        return key instanceof String || firstKey instanceof Number ? null : toText(key);
    }

    /**
     * Get the names of the members that a for-in loop visits. The loop does not visit members that its body adds, or
     * that its body deletes before their turn.
     *
     * @param value the object, null has no members
     * @return the names
     */
    public static Iterable<String> getVisitedKeys(Object value) {
        List<String> keys = getKeys(value);
        return unwrap(value) instanceof Map<?, ?>
                ? () -> keys.stream().filter(key -> hasMember(key, value)).iterator() : keys;
    }

    /**
     * Can a value be used as an interface that only has a length.
     *
     * @param object the value
     * @return true for a string, a list, an array and all objects that can be used as other interfaces
     */
    public static boolean hasLength(Object object) {
        return object instanceof String || object instanceof List<?> || object.getClass().isArray() || isAdaptable(object);
    }

    /**
     * Does an object have a member.
     *
     * @param key   the key
     * @param value the object
     * @return true : yes, false : no
     */
    public static boolean hasMember(Object key, Object value) {
        Object object = unwrap(value);
        if (object instanceof Map<?, ?> map) {
            Object otherKey = map.containsKey(key) ? key : getOtherKey(map, key);
            return otherKey != null && map.containsKey(otherKey);
        }
        if (object instanceof List<?> list) {
            return isIndex(key, list.size());
        }
        if (object instanceof String string) {
            return isIndex(key, string.length());
        }
        if (object != null && object.getClass().isArray()) {
            return isIndex(key, Array.getLength(object));
        }
        if (object == null) {
            throw new NullPointerException("Cannot use 'in' to search for " + toText(key) + " in null");
        }
        return isInstance(object) && MemberApiUtils.hasMember(object, toText(key));
    }

    /**
     * Does a spread object have a member. {@code {...null}} has no members.
     *
     * @param object the object or null
     * @param name   the name of the member
     * @return true : yes, false : no
     */
    public static boolean hasSpreadMember(Object object, String name) {
        Object source = unwrap(object);
        return source instanceof Map<?, ?> ? hasMember(name, source)
                : source != null && isInstance(source) && MemberApiUtils.hasOwnMember(source, name);
    }

    /**
     * Can an object be used as an interface that its class does not implement.
     *
     * @param object the object
     * @return true for a map and for an instance of a class of the program
     */
    public static boolean isAdaptable(Object object) {
        return FunctionApiUtils.isFunction(object) || isInstance(object) && !(object instanceof List<?>)
                && !object.getClass().isArray();
    }

    private static boolean isIndex(Object key, int length) {
        double index;
        if (key instanceof Number number) {
            index = number.doubleValue();
        } else {
            try {
                index = Integer.parseInt(toText(key));
            } catch (NumberFormatException e) {
                return false;
            }
        }
        return index >= 0 && index < length && index == Math.rint(index);
    }

    private static boolean isInstance(Object object) {
        return !(object instanceof String || object instanceof Number || object instanceof Boolean
                || object instanceof Character);
    }

    /**
     * Set a member of an object. An assignment behind the end of a list fills the gap with null.
     *
     * @param object the object
     * @param key    the key
     * @param value  the value
     */
    @SuppressWarnings("unchecked")
    public static void setMember(Object object, Object key, Object value) {
        Object target = unwrap(object);
        if (target instanceof Map<?, ?> map) {
            Object otherKey = map.containsKey(key) ? null : getOtherKey(map, key);
            ((Map<Object, Object>) map).put(otherKey == null ? key : otherKey, value);
        } else if (target instanceof List<?> list) {
            if (LENGTH.equals(key)) {
                ArrayListApiUtils.setLength((List<Object>) list, ((Number) value).intValue());
            } else {
                ArrayListApiUtils.set((List<Object>) list, toIndex(key), value);
            }
        } else if (target != null && target.getClass().isArray()) {
            Array.set(target, toIndex(key), value);
        } else if (target instanceof IndexedValue indexedValue && !MemberApiUtils.isDeclared(target, toText(key))) {
            indexedValue.getIndexedMembers().put(toText(key), value);
        } else if (target == null || !isInstance(target) || !MemberApiUtils.setProperty(target, toText(key), value)) {
            throw getAccessException(target, key);
        }
    }

    private static void sortKeys(List<String> keys) {
        List<Integer> indexes = new ArrayList<>();
        keys.removeIf(key -> {
            boolean isIndex = !key.isEmpty() && key.length() <= 10 && key.chars().allMatch(c -> c >= '0' && c <= '9')
                    && (key.length() == 1 || key.charAt(0) != '0') && Long.parseLong(key) < Integer.MAX_VALUE;
            if (isIndex) {
                indexes.add(Integer.parseInt(key));
            }
            return isIndex;
        });
        Collections.sort(indexes);
        keys.addAll(0, indexes.stream().map(String::valueOf).toList());
    }

    /**
     * Get the member of an enum for a value.
     *
     * @param value    the member itself, or its number or its string, or null
     * @param enumType the enum
     * @return the member or null
     */
    public static Object toEnumMember(Object value, Class<?> enumType) {
        if (value == null || enumType.isInstance(value)) {
            return value;
        }
        for (Object member : enumType.getEnumConstants()) {
            if (NumberApiUtils.isEqual(member, value)) {
                return member;
            }
        }
        throw ErrorApiUtils.getUnchecked(new JsRangeError(
                toText(value) + " is no value of the enum " + enumType.getName()));
    }

    /**
     * Convert a key to an index. A key that is no non-negative integer becomes -1, so it names no element.
     */
    private static int toIndex(Object key) {
        if (key instanceof Number number) {
            return toIndex(number.doubleValue());
        }
        try {
            return Integer.parseInt(toText(key));
        } catch (NumberFormatException e) {
            return -1;
        }
    }

    /**
     * Convert a floating-point key to an index. A key that is no non-negative integer becomes -1, so it names no
     * element.
     *
     * @param key the key
     * @return the index
     */
    public static int toIndex(double key) {
        return key >= 0 && key <= Integer.MAX_VALUE && key == Math.rint(key) ? (int) key : -1;
    }

    /**
     * Convert a key to the numeric type of the keys of a record.
     *
     * @param key  the key, for example the text of a number in a for-in loop
     * @param type the type of the keys
     * @return the numeric key, or the key itself if it is no number of this type
     */
    public static Object toKey(Object key, Class<?> type) {
        double number;
        if (key instanceof EnumValue enumValue) {
            return toKey(enumValue.getEnumValue(), type);
        } else if (key instanceof Number numericKey) {
            number = numericKey.doubleValue();
        } else {
            String text = key instanceof String string ? string : "";
            try {
                number = Double.parseDouble(text);
            } catch (NumberFormatException e) {
                return type == Character.class && text.length() == 1 ? (Object) text.charAt(0) : key;
            }
            if (!JsNumberUtils.toString(number).equals(text)) {
                return key;
            }
        }
        if (type == Double.class) {
            return number;
        }
        if (type == Float.class) {
            return (float) number;
        }
        if (number != Math.rint(number) || type == Character.class) {
            return key;
        }
        return type == Long.class ? (Object) (long) number : number != (int) number ? key
                : type == Short.class ? (Object) (short) number
                : type == Byte.class ? (Object) (byte) number : type == Integer.class ? (Object) (int) number : key;
    }

    /**
     * Convert a number to the text that JavaScript uses.
     *
     * @param value the number
     * @return the text
     */
    public static String toText(double value) {
        return JsNumberUtils.toString(value);
    }

    /**
     * Convert a number to the text that JavaScript uses.
     *
     * @param value the number
     * @return the text
     */
    public static String toText(float value) {
        return JsNumberUtils.toString(value);
    }

    /**
     * Convert a value to the text that JavaScript uses. A list becomes the text of its elements separated by commas, and
     * an object becomes {@code [object Object]}. The instances of classes are converted by their method toString().
     *
     * @param value the value
     * @return the text
     */
    public static String toText(Object value) {
        return toText(value, List.of());
    }

    private static String toText(Object value, List<Object> outerLists) {
        Object object = unwrap(value);
        if (object instanceof Double number) {
            return JsNumberUtils.toString(number.doubleValue());
        }
        if (object instanceof Float number) {
            return JsNumberUtils.toString(number.floatValue());
        }
        if (object instanceof EnumValue enumValue) {
            return String.valueOf(enumValue.getEnumValue());
        }
        if (object != null && (object instanceof List<?> || object.getClass().isArray())) {
            return toText(object, ",", outerLists);
        }
        return object != null && object.getClass() == LinkedHashMap.class ? "[object Object]" : String.valueOf(object);
    }

    /**
     * Join the elements of a list or an array.
     *
     * @param list      the list or the array
     * @param separator the text between the elements
     * @return the text, in which null is empty
     */
    public static String toText(Object list, String separator) {
        return toText(list, separator, List.of());
    }

    private static String toText(Object list, String separator, List<Object> outerLists) {
        if (outerLists.stream().anyMatch(outerList -> outerList == list)) {
            // A list that contains itself
            return "";
        }
        List<Object> lists = new ArrayList<>(outerLists);
        lists.add(list);
        StringBuilder text = new StringBuilder();
        int length = list instanceof List<?> elements ? elements.size() : Array.getLength(list);
        Iterator<?> iterator = list instanceof List<?> elements ? elements.iterator() : null;
        for (int i = 0; i < length; i++) {
            Object element = iterator == null ? Array.get(list, i) : iterator.next();
            text.append(i == 0 ? "" : separator).append(element == null ? "" : toText(element, lists));
        }
        return text.toString();
    }

    /**
     * Get the type of a value as the operator {@code typeof} names it.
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
        if (value instanceof EnumValue enumValue) {
            return typeOf(enumValue.getEnumValue());
        }
        return value instanceof Boolean ? "boolean" : FunctionApiUtils.isFunction(value) ? "function" : "object";
    }

    /**
     * Get the object that an adapter stands for.
     *
     * @param value the value
     * @return the object, or the value itself if it is no adapter
     */
    public static Object unwrap(Object value) {
        return value instanceof AdaptedValue adaptedValue ? adaptedValue.getAdaptedValue() : value;
    }
}
