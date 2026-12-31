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
import com.caoccao.swc4j.exceptions.JsTypeError;

import java.lang.reflect.Array;
import java.lang.reflect.Modifier;
import java.math.BigInteger;
import java.util.*;

/**
 * Member access and conversions at runtime for objects whose static type is erased, such as the elements of a list.
 */
public final class ObjectApiUtils {
    private static final String LENGTH = "length";
    /**
     * The largest index of an array in JavaScript.
     */
    private static final long MAX_INDEX = 4294967294L;

    /** Create the ordered storage of a generated object with an index signature. */
    public static Map<Object, Object> indexedMembers(IndexedValue owner) {
        return new IndexedRecord(owner);
    }

    /** Expose an object's indexed storage or a live view of its public properties. */
    public static LinkedHashMap<?, ?> asRecord(Object value) {
        Object object = unwrap(value);
        if (object instanceof IndexedValue indexed) {
            return (LinkedHashMap<?, ?>) indexed.swc4j$getIndexedMembers();
        }
        if (object != null && MemberApiUtils.isDeclaredInTypeScript(object.getClass())) {
            return new IndexedRecord(object);
        }
        return (LinkedHashMap<?, ?>) object;
    }

    /** Check an integer store through an erased or wider property before changing its field. */
    public static Object checkedWrite(Object value, String name, Class<?> type) {
        return MemberApiUtils.convertChecked(name, value, type);
    }

    /**
     * Widen an integer in a pattern with a floating-point default, leaving other dynamic values intact.
     *
     * @param value the extracted value
     * @return the widened or original value
     */
    public static Object widenInteger(Object value) {
        if (value instanceof Integer || value instanceof Long || value instanceof Short || value instanceof Byte) {
            return ((Number) value).doubleValue();
        }
        return value;
    }

    private ObjectApiUtils() {
    }

    /**
     * Add the members of a spread object to an object literal for an interface. The literal has fields for the members of
     * the interface already, but it also has the other members of the spread object.
     *
     * @param target  the object literal
     * @param members the members of the spread object by name
     * @param valueType the boxed type of extra entries, or null for untyped entries
     */
    public static void addMembers(IndexedValue target, Map<Object, Object> members, Class<?> valueType) {
        Map<Object, Object> indexedMembers = target.swc4j$getIndexedMembers();
        members.forEach((name, value) -> {
            if (MemberApiUtils.isDeclared(target, (String) name)) {
                indexedMembers.putIfAbsent(name, null);
            } else {
                indexedMembers.put(name, toElement(value, valueType));
            }
        });
    }

    /**
     * Remember the position of a member of an object literal for an interface.
     *
     * @param target the object literal
     * @param name   the name of the member
     */
    public static void addName(IndexedValue target, String name) {
        target.swc4j$getIndexedMembers().putIfAbsent(name, null);
    }

    /** A write creates an absent property even if the value is null. */
    public static void markPresent(Object target, String name, Object presence) {
        if (target instanceof IndexedValue indexed) {
            if (presence == null) {
                indexed.swc4j$getIndexedMembers().remove(name);
            } else {
                addName(indexed, name);
            }
        }
    }

    /**
     * Check that the spread objects of an object literal had a member that its interface requires.
     *
     * @param target the object literal
     * @param name   the name of the member
     */
    public static void checkMember(IndexedValue target, String name) {
        if (!target.swc4j$getIndexedMembers().containsKey(name)) {
            throw FunctionApiUtils.getTypeError("The spread objects do not have the property " + name);
        }
    }

    /**
     * Convert the members that a spread object has copied to an object with a declared type.
     *
     * @param target the object
     * @param names  the names of the members
     * @param types  the types of the members
     */
    public static void convertMembers(Map<Object, Object> target, String[] names, Class<?>[] types) {
        for (int i = 0; i < names.length; i++) {
            Class<?> type = types[i];
            target.computeIfPresent(names[i], (name, value) -> toElement(value, type));
        }
    }

    /**
     * Copy the entries of an object into an object literal, as {@code {...source}} does.
     *
     * @param target    the new object
     * @param source    the object, null has no entries
     * @param keyType   the type of the keys of the new object, or null if they stay the same
     * @param valueType the type of the values of the new object, or null if they stay the same
     */
    public static void copyMembers(Map<Object, Object> target, Object source, Class<?> keyType, Class<?> valueType) {
        copyMembers(target, target, source, keyType, valueType, Set.of(), Set.of());
    }

    /**
     * Copy the entries of an object into an object literal in which other members follow.
     *
     * @param target        the new object
     * @param source        the object, null has no entries
     * @param keyType       the type of the keys of the new object, or null if they stay the same
     * @param valueType     the type of the values of the new object, or null if they stay the same
     * @param replacedNames the names of the members that follow, so the values of the object can have another type
     */
    public static void copyMembers(
            Map<Object, Object> target, Object source, Class<?> keyType, Class<?> valueType, String[] replacedNames) {
        copyMembers(target, target, source, keyType, valueType, Set.of(), Set.of(replacedNames));
    }

    /**
     * Copy the own members of an object. Each member is read once in the order of the object.
     */
    private static void copyMembers(
            Map<Object, Object> target,
            Object receiver,
            Object source,
            Class<?> keyType,
            Class<?> valueType,
            Set<String> excludedNames,
            Set<String> replacedNames) {
        Object object = unwrap(source);
        if (object == null) {
            return;
        }
        if (!(object instanceof Map<?, ?> || object instanceof List<?> || object instanceof String)
                && !object.getClass().isArray() && !isInstance(object)) {
            throw new ClassCastException("Cannot spread " + object.getClass().getName() + " in an object");
        }
        // A map never has two forms of the same key
        Collection<?> keys = object instanceof Map<?, ?> map ? new ArrayList<>(map.keySet()) : getKeys(object);
        for (Object key : keys) {
            if (!excludedNames.contains(toText(key)) && (object instanceof Map<?, ?> map ? map.containsKey(key)
                    : object instanceof List<?> || object instanceof String || object.getClass().isArray()
                    || hasOwnMember(object, key))) {
                Object value = object instanceof Map<?, ?> map ? map.get(key) : getMember(object, key);
                boolean isReplaced = !replacedNames.isEmpty() && replacedNames.contains(toText(key));
                target.put(keyType == null ? key : keyType == String.class ? toText(key) : toKey(key, keyType),
                        toElement(FunctionApiUtils.bind(value, receiver), isReplaced ? null : valueType));
            }
        }
    }

    /**
     * Delete a member of an object. An element of a list is removed. The fields of an instance exist as long as the
     * instance, unless an object literal does not mention an optional property.
     *
     * @param object the object
     * @param key    the key
     * @return true
     */
    public static boolean deleteMember(Object object, Object key) {
        Object target = unwrap(object);
        if (target == null) {
            throw getAccessException(null, key);
        }
        if (target instanceof Map<?, ?> map) {
            Object actualKey = normalizeKey(key);
            Object otherKey = map.containsKey(actualKey) ? null : getOtherKey(map, actualKey);
            map.remove(otherKey == null ? actualKey : otherKey);
        } else if (target instanceof List<?> list) {
            if (LENGTH.equals(toValue(key))) {
                throw FunctionApiUtils.getTypeError("Cannot delete list length");
            }
            int index = toIndex(key);
            if (index >= 0 && index < list.size()) {
                list.remove(index);
            }
        } else if (target instanceof IndexedValue indexedValue && !MemberApiUtils.isDeclared(target, toText(key))) {
            indexedValue.swc4j$getIndexedMembers().remove(toText(key));
        } else if (!isInstance(target) || !MemberApiUtils.deleteMember(target, toText(key))) {
            throw ErrorApiUtils.getUnchecked(new JsTypeError("Cannot delete the member " + toText(key) + " of "
                    + target.getClass().getName() + ", because its class declares it"));
        }
        return true;
    }

    private static RuntimeException getAccessException(Object object, Object key) {
        return object == null
                ? new NullPointerException("Cannot access member " + key + " of null")
                : new ClassCastException("Cannot set member " + key + ", because " + object.getClass().getName()
                + " has no such member that can be assigned");
    }

    /** A collection subclass may declare a method in addition to its indexed elements. */
    public static Object getCollectionMethod(Object value, String name) {
        return MemberApiUtils.hasMethod(value, name) ? new MethodValue(value, name) : null;
    }

    /**
     * Get the names of the members of an object in the order of JavaScript: the indexes first, then the other names in
     * the order of their creation.
     *
     * @param value the object, null has no members
     * @return the names
     */
    public static List<String> getKeys(Object value) {
        Object object = toValue(value);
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
        // A member of an enum has the members of its value
        Object object = toValue(value);
        if (object instanceof Map<?, ?> map) {
            Object actualKey = normalizeKey(key);
            Object entry = map.get(actualKey);
            Object otherKey = entry != null || map.containsKey(actualKey) ? null : getOtherKey(map, actualKey);
            return otherKey == null ? entry : map.get(otherKey);
        }
        if (object instanceof List<?> list) {
            return LENGTH.equals(toValue(key)) ? list.size() : ArrayListApiUtils.get(list, toIndex(key));
        }
        if (object instanceof String string) {
            return LENGTH.equals(toValue(key)) ? string.length() : StringApiUtils.characterAtOrNull(string, toIndex(key));
        }
        if (object != null && object.getClass().isArray()) {
            return LENGTH.equals(toValue(key)) ? Array.getLength(object) : Array.get(object, toIndex(key));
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
        if (object instanceof IndexedValue indexedValue && indexedValue.swc4j$getIndexedMembers().containsKey(name)) {
            return indexedValue.swc4j$getIndexedMembers().get(name);
        }
        return MemberApiUtils.hasMethod(object, name) ? new MethodValue(object, name) : null;
    }

    /**
     * Get another form of a key that a map can contain: the keys of an object are strings, and the keys of a record can
     * be numbers.
     */
    private static Object getOtherKey(Map<?, ?> map, Object key) {
        if (map instanceof NumericRecord) {
            return null;
        }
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
     * Get the members of an object that the other parts of an object pattern do not read, as {@code {x, ...rest}} does.
     *
     * @param source       the object
     * @param excludedKeys the keys that the other parts read
     * @return the new object
     */
    public static LinkedHashMap<Object, Object> getRest(Object source, Object[] excludedKeys) {
        Set<String> excludedNames = new HashSet<>();
        for (Object key : excludedKeys) {
            excludedNames.add(toText(key));
        }
        LinkedHashMap<Object, Object> target = new LinkedHashMap<>();
        copyMembers(target, target, source, null, null, excludedNames, Set.of());
        return target;
    }

    /**
     * Read the members of a spread object.
     *
     * @param source the object, null has no members
     * @param target the object literal that gets the members
     * @return the members by name
     */
    public static Map<Object, Object> getSpreadMembers(Object source, Object target) {
        Map<Object, Object> members = new LinkedHashMap<>();
        copyMembers(members, target, source, String.class, null, Set.of(), Set.of());
        return members;
    }

    /**
     * Find the type of a union that an object has.
     *
     * @param value the object
     * @param types the types
     * @return the index of the first type that the class of the object has, or else of the first interface whose members the
     * object has, or -1
     */
    public static int getTypeIndex(Object value, Class<?>[] types) {
        Object object = unwrap(value);
        for (int i = 0; i < types.length; i++) {
            if (types[i].isInstance(value) || types[i].isInstance(object)) {
                return i;
            }
        }
        for (int i = 0; i < types.length; i++) {
            if (object != null && MemberApiUtils.hasMembers(object, types[i])) {
                return i;
            }
        }
        return -1;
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
        Object object = toValue(value);
        return object instanceof String ? keys : () -> keys.stream().filter(key -> object instanceof List<?> list
                ? isIndex(key, list.size()) : object.getClass().isArray() || hasOwnMember(object, key)).iterator();
    }

    /** Check the required members of a generated class before exposing a structural view. */
    public static void checkMembers(Object object, Class<?> type) {
        if (!(object instanceof EnumValue) && MemberApiUtils.isDeclaredInTypeScript(object.getClass()) && !object.getClass().isSynthetic()
                && !FunctionApiUtils.isFunction(object) && MemberApiUtils.isDeclaredInTypeScript(type)) {
            for (var method : type.getMethods()) {
                var member = MemberApiUtils.getSourceName(method);
                if (Modifier.isAbstract(method.getModifiers()) && !FunctionApiUtils.isObjectMethod(method) && !member.isIndex()
                        && !member.isOptional() && !hasMember(member.name(), object)) {
                    throw FunctionApiUtils.getTypeError(object.getClass().getName() + " lacks required member "
                            + member.name() + " of " + type.getName());
                }
            }
        }
    }

    /**
     * Can a value be used as an interface that only has a length.
     *
     * @param object the value
     * @return true for a string, a list, an array and all objects that can be used as other interfaces
     */
    public static boolean hasLength(Object object) {
        object = toValue(object);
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
        Object object = toValue(value);
        if (object instanceof Map<?, ?> map) {
            Object actualKey = normalizeKey(key);
            Object otherKey = map.containsKey(actualKey) ? actualKey : getOtherKey(map, actualKey);
            return otherKey != null && map.containsKey(otherKey);
        }
        if (object instanceof List<?> list) {
            return isIndex(key, list.size()) || isListMember(toValue(key));
        }
        if (object instanceof String string) {
            return isIndex(key, string.length());
        }
        if (object != null && object.getClass().isArray()) {
            return isIndex(key, Array.getLength(object)) || isListMember(key);
        }
        if (object == null) {
            throw new NullPointerException("Cannot use 'in' to search for " + toText(key) + " in null");
        }
        return isInstance(object) && MemberApiUtils.hasMember(object, toText(key));
    }

    /**
     * Does an object itself have a member, so that a spread, a loop and JSON contain it. {@code {...null}} has no members.
     *
     * @param object the object or null
     * @param key    the name of the member, or the key of a map
     * @return true : yes, false : no
     */
    public static boolean hasOwnMember(Object object, Object key) {
        Object source = unwrap(object);
        return source instanceof Map<?, ?> ? hasMember(key, source)
                : source != null && isInstance(source) && MemberApiUtils.hasOwnMember(source, toText(key));
    }

    /**
     * Does an object have the private members of a class.
     *
     * @param value    the object
     * @param owner    the class that declares the member
     * @param isStatic true if the class itself has the member and not its instances
     * @return true : yes, false : no
     */
    public static boolean hasPrivateMember(Object value, Class<?> owner, boolean isStatic) {
        Object object = unwrap(value);
        if (object == null || !isInstance(object)) {
            throw FunctionApiUtils.getTypeError("Cannot use 'in' to search for a private member in " + toText(object));
        }
        return isStatic ? object == owner : owner.isInstance(object);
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
        int index = toIndex(key);
        return index >= 0 && index < length;
    }

    private static boolean isInstance(Object object) {
        return !(object instanceof String || object instanceof Number || object instanceof Boolean
                || object instanceof Character);
    }

    private static boolean isListMember(Object key) {
        return LENGTH.equals(toValue(key)) || key instanceof String name && ArrayListApiUtils.isMethod(name);
    }

    /**
     * Normalize the key of a record. Both zeros are the same key.
     *
     * @param key the key
     * @return the key, or the positive zero for the negative one
     */
    public static Object normalizeKey(Object key) {
        key = toValue(key);
        return key instanceof Double number && number == 0 ? (Object) 0.0
                : key instanceof Float floatNumber && floatNumber == 0 ? (Object) 0.0F : key;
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
            Object actualKey = normalizeKey(key);
            Object otherKey = map.containsKey(actualKey) ? null : getOtherKey(map, actualKey);
            ((Map<Object, Object>) map).put(otherKey == null ? actualKey : otherKey, value);
        } else if (target instanceof List<?> list) {
            if (LENGTH.equals(toValue(key))) {
                ArrayListApiUtils.setLength((List<Object>) list, value);
            } else {
                ArrayListApiUtils.set((List<Object>) list, toIndex(key), value);
            }
        } else if (target != null && target.getClass().isArray()) {
            Array.set(target, toIndex(key), value);
        } else if (target instanceof IndexedValue indexedValue && !MemberApiUtils.isDeclared(target, toText(key))) {
            indexedValue.swc4j$getIndexedMembers().put(toText(key), value);
        } else if (target == null || !isInstance(target) || !MemberApiUtils.setProperty(target, toText(key), value)) {
            throw getAccessException(target, key);
        }
    }

    private static void sortKeys(List<String> keys) {
        List<Long> indexes = new ArrayList<>();
        keys.removeIf(key -> {
            boolean isIndex = !key.isEmpty() && key.length() <= 10 && key.chars().allMatch(c -> c >= '0' && c <= '9')
                    && (key.length() == 1 || key.charAt(0) != '0') && Long.parseLong(key) <= MAX_INDEX;
            if (isIndex) {
                indexes.add(Long.parseLong(key));
            }
            return isIndex;
        });
        Collections.sort(indexes);
        keys.addAll(0, indexes.stream().map(String::valueOf).toList());
    }

    /**
     * Convert a value to the type of the elements of an object or a list.
     *
     * @param value the value
     * @param type  the type of the elements or null
     * @return the element
     */
    static Object toElement(Object value, Class<?> type) {
        if (type == null || value == null || type.isInstance(value)) {
            return value;
        }
        Object element = type.isEnum() ? toEnumMember(value, type) : MemberApiUtils.convert(value, type);
        if (!type.isInstance(element)) {
            throw new ClassCastException(
                    "Cannot convert " + value.getClass().getName() + " to " + type.getName());
        }
        return element;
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
     * Convert a key to an index. A key that is no non-negative integer becomes -1, so it names no element. The text of an
     * index has only one form, so that {@code "01"} is another key.
     */
    private static int toIndex(Object key) {
        if (key instanceof Number number) {
            return toIndex(number.doubleValue());
        }
        String text = toText(key);
        try {
            int index = Integer.parseInt(text);
            return String.valueOf(index).equals(text) ? index : -1;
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
        key = toValue(key);
        if (type == Character.class) {
            return key instanceof String text && text.length() == 1 ? (Object) text.charAt(0) : key;
        }
        if (type == Long.class || type == Integer.class || type == Short.class || type == Byte.class) {
            long value;
            if (key instanceof String text) {
                try {
                    value = Long.parseLong(text);
                } catch (NumberFormatException e) {
                    return key;
                }
                if (!Long.toString(value).equals(text)) {
                    return key;
                }
            } else if (key instanceof Long || key instanceof Integer || key instanceof Short || key instanceof Byte) {
                value = ((Number) key).longValue();
            } else if (key instanceof Number number) {
                double d = number.doubleValue();
                if (d < -0x1p63 || d >= 0x1p63 || d != Math.rint(d)) {
                    return key;
                }
                value = (long) d;
            } else {
                return key;
            }
            if (type == Long.class) {
                return value;
            }
            if (type == Integer.class && (int) value == value) {
                return (int) value;
            }
            if (type == Short.class && (short) value == value) {
                return (short) value;
            }
            if (type == Byte.class && (byte) value == value) {
                return (byte) value;
            }
            return key;
        }
        double number;
        if (key instanceof Number numeric) {
            number = numeric.doubleValue();
        } else if (key instanceof String text) {
            try {
                number = Double.parseDouble(text);
            } catch (NumberFormatException e) {
                return key;
            }
            if (!JsNumberUtils.toString(number).equals(text)) {
                return key;
            }
        } else {
            return key;
        }
        return type == Double.class ? (Object) (number + 0.0) : type == Float.class ? (Object) (float) (number + 0.0) : key;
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

    /** Delegate an adapter's equals method to the actual object behind both interface views. */
    public static boolean equalsAdapted(Object left, Object right) {
        Object value = unwrap(right);
        return left instanceof Map<?, ?> || left instanceof List<?> ? left == value : left.equals(value);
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
        boolean literal = object != null && (object.getClass() == LinkedHashMap.class || object instanceof NumericRecord);
        if (literal && !((Map<?, ?>) object).containsKey("toString")) {
            return "[object Object]";
        }
        if (literal || object != null && MemberApiUtils.isDeclaredInTypeScript(object.getClass())
                && MemberApiUtils.isDeclared(object, "toString")) {
            for (String name : List.of("toString", "valueOf")) {
                Object method = getMember(object, name);
                if (FunctionApiUtils.isFunction(method)) {
                    Object result = FunctionApiUtils.call(method, new Object[0]);
                    if (result == null || result instanceof String || result instanceof Number
                            || result instanceof Boolean || result instanceof Character || result instanceof EnumValue) {
                        return toText(result, outerLists);
                    }
                }
            }
            throw FunctionApiUtils.getTypeError("Cannot convert object to primitive value");
        }
        return String.valueOf(object);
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
     * Get the value that a reference stands for: the object behind an adapter, or the value of a member of an enum.
     *
     * @param object the reference
     * @return the value
     */
    public static Object toValue(Object object) {
        Object value = unwrap(object);
        return value instanceof EnumValue enumValue ? enumValue.getEnumValue() : value;
    }

    /**
     * Get the type of a value as the operator {@code typeof} names it.
     *
     * @param object the value
     * @return the name of the type
     */
    public static String typeOf(Object object) {
        Object value = unwrap(object);
        if (value instanceof String) {
            return "string";
        }
        if (value instanceof BigInteger) {
            return "bigint";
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
        return value instanceof AdaptedValue adaptedValue ? adaptedValue.swc4j$getAdaptedValue() : value;
    }

    /**
     * The record view uses the same storage as bracket access on the object. Declared names occupy
     * positions in the map, but the object itself owns their values.
     */
    private static final class IndexedRecord extends LinkedHashMap<Object, Object> implements AdaptedValue {
        private final Object owner;

        private IndexedRecord(Object owner) {
            this.owner = owner;
            if (!(owner instanceof IndexedValue)) {
                for (String name : MemberApiUtils.getNames(owner)) {
                    super.put(name, null);
                }
            }
        }

        @Override
        public Object get(Object key) {
            String name = toText(key);
            var property = MemberApiUtils.getProperty(owner, name);
            return property.isPresent() ? property.get()[0] : super.get(name);
        }

        @Override
        public Object put(Object key, Object value) {
            String name = toText(key);
            if (!MemberApiUtils.isDeclared(owner, name)) {
                return super.put(name, value);
            }
            Object previous = get(name);
            setMember(owner, name, value);
            return previous;
        }

        @Override
        public Object swc4j$getAdaptedValue() {
            return owner;
        }
    }
}
