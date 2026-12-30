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

import com.caoccao.swc4j.compiler.utils.JvmNameUtils;

import java.lang.reflect.*;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

/**
 * The public members of the instances of any class at runtime. A property is a field or a pair of accessors.
 */
final class MemberApiUtils {
    private static final ClassValue<Map<String, Property>> PROPERTIES = new ClassValue<>() {
        @Override
        protected Map<String, Property> computeValue(Class<?> clazz) {
            return new ConcurrentHashMap<>();
        }
    };

    private MemberApiUtils() {
    }

    /**
     * Convert a value to the type of a parameter, a field or an element of an array.
     *
     * @param value the value
     * @param type  the type
     * @return the value, which is unchanged if it is no number
     */
    static Object convert(Object value, Class<?> type) {
        Object actualValue = value instanceof EnumValue enumValue && !type.isInstance(value)
                ? enumValue.getEnumValue() : value;
        if (type == char.class && actualValue instanceof String string && string.length() == 1) {
            return string.charAt(0);
        }
        if (type == String.class && actualValue instanceof Character) {
            return actualValue.toString();
        }
        if (!(actualValue instanceof Number number)) {
            return actualValue;
        }
        return type == int.class || type == Integer.class ? (Object) number.intValue()
                : type == double.class || type == Double.class ? (Object) number.doubleValue()
                : type == long.class || type == Long.class ? (Object) number.longValue()
                : type == float.class || type == Float.class ? (Object) number.floatValue()
                : type == short.class || type == Short.class ? (Object) number.shortValue()
                : type == byte.class || type == Byte.class ? (Object) number.byteValue() : actualValue;
    }

    /**
     * Convert the arguments to the types of the parameters of a method.
     *
     * @param method the method
     * @param args   the arguments
     * @return one argument for each parameter
     */
    static Object[] convertArguments(Method method, Object[] args) {
        Class<?>[] types = method.getParameterTypes();
        Object[] result = new Object[types.length];
        for (int i = 0; i < types.length; i++) {
            if (method.isVarArgs() && i == types.length - 1
                    && !(args.length == types.length && types[i].isInstance(args[i]))) {
                Object array = Array.newInstance(types[i].getComponentType(), Math.max(0, args.length - i));
                for (int j = i; j < args.length; j++) {
                    Array.set(array, j - i, convert(args[j], types[i].getComponentType()));
                }
                result[i] = array;
            } else {
                result[i] = i < args.length ? convert(args[i], types[i]) : null;
            }
        }
        return result;
    }

    /**
     * Find the declaration of a method in a public class or interface, because the class itself can be hidden.
     */
    private static Method findAccessibleMethod(Class<?> clazz, Method method) {
        Deque<Class<?>> pendingTypes = new ArrayDeque<>(List.of(clazz));
        while (!pendingTypes.isEmpty()) {
            Class<?> type = pendingTypes.remove();
            if (Modifier.isPublic(type.getModifiers())
                    && type.getModule().isExported(type.getPackageName(), MemberApiUtils.class.getModule())) {
                try {
                    return type.getMethod(method.getName(), method.getParameterTypes());
                } catch (NoSuchMethodException e) {
                    // Another type declares the method
                }
            }
            if (type.getSuperclass() != null) {
                pendingTypes.add(type.getSuperclass());
            }
            pendingTypes.addAll(List.of(type.getInterfaces()));
        }
        return null;
    }

    private static Method findAccessor(Class<?> clazz, String name, int parameterCount) {
        Method method = findJvmMethod(clazz, name, parameterCount);
        return method == null || parameterCount == 0 && method.getReturnType() == void.class ? null : method;
    }

    private static Method findJvmMethod(Class<?> clazz, String name, int parameterCount) {
        for (Method method : clazz.getMethods()) {
            if (method.getName().equals(name) && method.getParameterCount() == parameterCount
                    && !Modifier.isStatic(method.getModifiers()) && !method.isBridge()
                    && method.getDeclaringClass() != Object.class) {
                Method accessibleMethod = findAccessibleMethod(clazz, method);
                if (accessibleMethod != null) {
                    return accessibleMethod;
                }
            }
        }
        return null;
    }

    /**
     * Find a method by its name.
     *
     * @param clazz         the class
     * @param name          the name in the source code
     * @param argumentCount the count of the arguments
     * @return the method or null if there is none
     */
    static Method findMethod(Class<?> clazz, String name, int argumentCount) {
        return findJvmMethod(clazz, JvmNameUtils.encode(name), argumentCount);
    }

    private static Property findProperty(Class<?> clazz, String name) {
        return PROPERTIES.get(clazz).computeIfAbsent(name, key -> {
            Field field = null;
            try {
                field = clazz.getField(JvmNameUtils.encode(key));
                if (Modifier.isStatic(field.getModifiers())
                        || !Modifier.isPublic(field.getDeclaringClass().getModifiers())) {
                    field = null;
                }
            } catch (NoSuchFieldException e) {
                // The property can have accessors
            }
            Method getter = findAccessor(clazz, JvmNameUtils.getDistinctAccessorName(key, true), 0);
            getter = getter != null ? getter : findAccessor(clazz, JvmNameUtils.getGetterName(key, false), 0);
            if (getter == null) {
                getter = findAccessor(clazz, JvmNameUtils.getGetterName(key, true), 0);
                if (getter != null && getter.getReturnType() != boolean.class) {
                    getter = null;
                }
            }
            Method setter = findAccessor(clazz, JvmNameUtils.getDistinctAccessorName(key, false), 1);
            return new Property(field, getter,
                    setter != null ? setter : findAccessor(clazz, JvmNameUtils.getSetterName(key), 1));
        });
    }

    /**
     * Find a method that the compiler added.
     *
     * @param clazz         the class
     * @param jvmName       the name in the class file
     * @param argumentCount the count of the arguments
     * @return the method or null if there is none
     */
    static Method findSyntheticMethod(Class<?> clazz, String jvmName, int argumentCount) {
        Method method = findJvmMethod(clazz, jvmName, argumentCount);
        return method == null || !method.isSynthetic() ? null : method;
    }

    /**
     * Get the names of the public properties of an object: the fields of the superclasses first, then the accessors of an
     * object literal. An optional property without a value does not exist.
     *
     * @param object the object
     * @return the names
     */
    static Set<String> getNames(Object object) {
        Deque<Class<?>> classes = new ArrayDeque<>();
        for (Class<?> clazz = object.getClass(); clazz != null; clazz = clazz.getSuperclass()) {
            classes.push(clazz);
        }
        Set<String> names = new LinkedHashSet<>();
        for (Class<?> clazz : classes) {
            for (Field field : clazz.getDeclaredFields()) {
                String name = getPropertyName(field);
                if (Modifier.isPublic(field.getModifiers()) && !Modifier.isStatic(field.getModifiers())
                        && (!field.isSynthetic() || hasOwnMember(object, name))) {
                    names.add(name);
                }
            }
        }
        if (object instanceof IndexedValue indexedValue) {
            indexedValue.getIndexedMembers().keySet().forEach(name -> names.add((String) name));
        }
        return names;
    }

    /**
     * Read a property.
     *
     * @param object the object
     * @param name   the name
     * @return the value or empty if the class has no such property
     */
    static Optional<Object[]> getProperty(Object object, String name) {
        Property property = findProperty(object.getClass(), name);
        try {
            if (property.getter != null) {
                return Optional.of(new Object[]{property.getter.invoke(object)});
            }
            return property.field == null ? Optional.empty() : Optional.of(new Object[]{property.field.get(object)});
        } catch (IllegalAccessException e) {
            return Optional.empty();
        } catch (InvocationTargetException e) {
            throw MemberApiUtils.<RuntimeException>throwUnchecked(e.getCause());
        }
    }

    /**
     * Get the name of the property that a field belongs to. The class of an object literal has fields for the functions of
     * its accessors.
     */
    private static String getPropertyName(Field field) {
        String name = JvmNameUtils.decode(field.getName());
        boolean isAccessor = field.getDeclaringClass().isSynthetic()
                && (name.startsWith(JvmNameUtils.GETTER_PREFIX) || name.startsWith(JvmNameUtils.SETTER_PREFIX));
        return isAccessor ? name.substring(JvmNameUtils.GETTER_PREFIX.length()) : name;
    }

    /**
     * Does a class have a property or a method.
     *
     * @param object the object
     * @param name   the name
     * @return true : yes, false : no
     */
    static boolean hasMember(Object object, String name) {
        Property property = findProperty(object.getClass(), name);
        if (property.field != null) {
            return hasOwnMember(object, name);
        }
        if (property.getter != null && property.getter.isSynthetic()) {
            return getProperty(object, name).orElseThrow()[0] != null;
        }
        return property.getter != null || property.setter != null || hasMethod(object, name)
                || object instanceof IndexedValue && hasOwnMember(object, name);
    }

    /**
     * Does a class have a method, which excludes the methods that the compiler adds for optional members.
     *
     * @param object the object
     * @param name   the name in the source code
     * @return true : yes, false : no
     */
    static boolean hasMethod(Object object, String name) {
        String jvmName = JvmNameUtils.encode(name);
        return Arrays.stream(object.getClass().getMethods()).anyMatch(method -> method.getName().equals(jvmName)
                && !Modifier.isStatic(method.getModifiers()) && !method.isSynthetic()
                && method.getDeclaringClass() != Object.class);
    }

    /**
     * Does an object itself have a property, which excludes the accessors and the methods of its class. The field of an
     * optional property that the source code of the object does not mention is synthetic, and it only counts with a value.
     *
     * @param object the object
     * @param name   the name
     * @return true : yes, false : no
     */
    static boolean hasOwnMember(Object object, String name) {
        Class<?> clazz = object.getClass();
        Field field = findProperty(clazz, name).field;
        if (field == null && object instanceof IndexedValue indexedValue
                && indexedValue.getIndexedMembers().containsKey(name)) {
            return true;
        }
        try {
            return field != null ? !field.isSynthetic() || field.get(object) != null
                    : clazz.isSynthetic() && Arrays.stream(clazz.getFields()).anyMatch(
                    accessorField -> !accessorField.getName().equals(JvmNameUtils.encode(name))
                            && getPropertyName(accessorField).equals(name));
        } catch (IllegalAccessException e) {
            return false;
        }
    }

    /**
     * Does a class declare a property.
     *
     * @param object the object
     * @param name   the name
     * @return true : yes, false : no
     */
    static boolean isDeclared(Object object, String name) {
        Property property = findProperty(object.getClass(), name);
        return property.field != null || property.getter != null || property.setter != null;
    }

    /**
     * Write a property.
     *
     * @param object the object
     * @param name   the name
     * @param value  the value
     * @return false if the class has no such property or the property is read-only
     */
    static boolean setProperty(Object object, String name, Object value) {
        Property property = findProperty(object.getClass(), name);
        try {
            if (property.setter != null) {
                property.setter.invoke(object, convert(value, property.setter.getParameterTypes()[0]));
            } else if (property.field != null && !Modifier.isFinal(property.field.getModifiers())) {
                property.field.set(object, convert(value, property.field.getType()));
            } else {
                return false;
            }
            return true;
        } catch (IllegalAccessException e) {
            return false;
        } catch (IllegalArgumentException e) {
            throw new ClassCastException("Cannot assign " + (value == null ? "null" : value.getClass().getName())
                    + " to the member " + name + " of " + object.getClass().getName());
        } catch (InvocationTargetException e) {
            throw MemberApiUtils.<RuntimeException>throwUnchecked(e.getCause());
        }
    }

    @SuppressWarnings("unchecked")
    private static <E extends Throwable> RuntimeException throwUnchecked(Throwable throwable) throws E {
        throw (E) throwable;
    }

    private record Property(Field field, Method getter, Method setter) {
    }
}
