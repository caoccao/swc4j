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
        for (Method method : clazz.getMethods()) {
            if (method.getName().equals(name) && method.getParameterCount() == parameterCount
                    && !Modifier.isStatic(method.getModifiers()) && !method.isBridge()
                    && (parameterCount > 0 || method.getReturnType() != void.class)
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
        return findAccessor(clazz, JvmNameUtils.encode(name), argumentCount);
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
            Method getter = findAccessor(clazz, JvmNameUtils.getGetterName(key, false), 0);
            if (getter == null) {
                getter = findAccessor(clazz, JvmNameUtils.getGetterName(key, true), 0);
                if (getter != null && getter.getReturnType() != boolean.class) {
                    getter = null;
                }
            }
            return new Property(field, getter, findAccessor(clazz, JvmNameUtils.getSetterName(key), 1));
        });
    }

    /**
     * Get the names of the public properties of an object: the fields of the superclasses first, then the accessors of an
     * interface that the object implements.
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
                if (Modifier.isPublic(field.getModifiers()) && !Modifier.isStatic(field.getModifiers())
                        && !field.isSynthetic()) {
                    names.add(JvmNameUtils.decode(field.getName()));
                }
            }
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
     * Does a class have a property or a method.
     *
     * @param object the object
     * @param name   the name
     * @return true : yes, false : no
     */
    static boolean hasMember(Object object, String name) {
        Property property = findProperty(object.getClass(), name);
        return property.field != null || property.getter != null || property.setter != null
                || Arrays.stream(object.getClass().getMethods()).anyMatch(method ->
                method.getName().equals(JvmNameUtils.encode(name)) && !Modifier.isStatic(method.getModifiers()));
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
