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

import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;

import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.Proxy;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Reads and writes the members of instances whose class is only known at runtime.
 * <p>
 * The classes of the program tell which of their methods are accessors. The classes of Java follow the naming convention of
 * JavaBeans.
 */
final class MemberApiUtils {
    private static final int COST_ADAPTATION = 20;
    private static final int COST_CONVERSION = 4;
    private static final int COST_LOSS = 40;
    private static final int COST_MISSING_ARGUMENT = 10000;
    private static final int COST_SUPER_TYPE = 2;
    private static final int COST_SURPLUS_ARGUMENT = 1000;
    private static final ClassValue<Map<String, List<Method>>> METHODS = new ClassValue<>() {
        @Override
        protected Map<String, List<Method>> computeValue(Class<?> clazz) {
            return new ConcurrentHashMap<>();
        }
    };
    private static final List<Class<?>> NUMBER_TYPES = List.of(
            Byte.class, Short.class, Integer.class, Long.class, Float.class, Double.class);
    private static final ClassValue<Map<String, Property>> PROPERTIES = new ClassValue<>() {
        @Override
        protected Map<String, Property> computeValue(Class<?> clazz) {
            return new ConcurrentHashMap<>();
        }
    };
    private static final ClassValue<Optional<Map<String, SourceName>>> SOURCE_NAMES = new ClassValue<>() {
        @Override
        protected Optional<Map<String, SourceName>> computeValue(Class<?> clazz) {
            return readSourceNames(clazz);
        }
    };

    private MemberApiUtils() {
    }

    /**
     * Use an object as an interface that its class does not implement.
     *
     * @param object the object or the function
     * @param type   the interface
     * @return the adapter
     */
    static Object adapt(Object object, Class<?> type) {
        ClassLoader loader = type.getClassLoader() == null ? AdaptedValue.class.getClassLoader() : type.getClassLoader();
        return Proxy.newProxyInstance(loader, FunctionApiUtils.isFunction(object)
                        ? new Class<?>[]{type, AdaptedValue.class, FunctionValue.class}
                        : new Class<?>[]{type, AdaptedValue.class},
                new InterfaceInvocationHandler(object));
    }

    /**
     * Convert a value to the type of a parameter, a field or an element of an array.
     *
     * @param value the value
     * @param type  the type
     * @return the value, which is unchanged if there is no conversion
     */
    static Object convert(Object value, Class<?> type) {
        if (value == null || type.isInstance(value)) {
            return value;
        }
        Object object = ObjectApiUtils.unwrap(value);
        if (type.isInstance(object)) {
            return object;
        }
        if (type.isArray()) {
            return ArrayStaticApiUtils.toArray(object, type);
        }
        if (object.getClass().isArray() && type.isAssignableFrom(ArrayList.class)) {
            return ArrayStaticApiUtils.ofArray(object);
        }
        if (type.isEnum() && EnumValue.class.isAssignableFrom(type)) {
            return ObjectApiUtils.toEnumMember(object, type);
        }
        if (isAdaptable(object, type)) {
            return adapt(object, type);
        }
        Object actualValue = ObjectApiUtils.toValue(object);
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
        String argument = "an argument of " + method.getName();
        Object[] result = new Object[types.length];
        for (int i = 0; i < types.length; i++) {
            if (method.isVarArgs() && i == types.length - 1
                    && !(args.length == types.length && types[i].isInstance(args[i]))) {
                Object array = Array.newInstance(types[i].getComponentType(), Math.max(0, args.length - i));
                for (int j = i; j < args.length; j++) {
                    Array.set(array, j - i, convertChecked(argument, args[j], types[i].getComponentType()));
                }
                result[i] = array;
            } else {
                result[i] = i < args.length ? convertChecked(argument, args[i], types[i]) : null;
            }
        }
        return result;
    }

    /**
     * Delete a member of an object. Only the field of an optional property that the source code of the object does not
     * mention can lose its value.
     *
     * @param object the object
     * @param name   the name
     * @return false if the object has a member that cannot be deleted
     */
    static boolean deleteMember(Object object, String name) {
        Field field = findProperty(object.getClass(), name).field;
        try {
            if (field != null && field.isSynthetic()) {
                field.set(object, null);
                if (object instanceof IndexedValue indexed) {
                    indexed.swc4j$getIndexedMembers().remove(name);
                }
            }
        } catch (IllegalAccessException e) {
            return false;
        }
        return !hasOwnMember(object, name);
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

    private static Method findAccessor(Class<?> clazz, String name, boolean isGetter) {
        Method accessor = null;
        String getterName = JvmNameUtils.getGetterName(name, false);
        for (Method method : getMethods(clazz, isGetter ? 0 : 1)) {
            if (isGetter == (method.getReturnType() == void.class)) {
                continue;
            }
            Map<String, SourceName> sourceNames = SOURCE_NAMES.get(method.getDeclaringClass()).orElse(null);
            boolean isAccessor;
            if (sourceNames != null) {
                SourceName sourceName = getSourceName(method);
                isAccessor = sourceName.isAccessor() && sourceName.name.equals(name);
            } else if (isGetter) {
                isAccessor = method.getName().equals(getterName) || accessor == null
                        && method.getReturnType() == boolean.class
                        && method.getName().equals(JvmNameUtils.getGetterName(name, true));
            } else {
                isAccessor = method.getName().equals(JvmNameUtils.getSetterName(name));
            }
            Method accessibleMethod = isAccessor ? findAccessibleMethod(clazz, method) : null;
            accessor = accessibleMethod == null ? accessor : accessibleMethod;
        }
        return accessor;
    }

    /**
     * Find the method that fits the arguments best.
     *
     * @param clazz the class
     * @param name  the name in the source code
     * @param args  the arguments, omitted ones are {@link FunctionApiUtils#OMITTED}
     * @param types the descriptors of the reference types that the caller declares for the arguments, or null
     * @return the method or null if there is none
     */
    static Method findMethod(Class<?> clazz, String name, Object[] args, List<String> types) {
        Method bestMethod = null;
        int bestCost = -1;
        boolean isAmbiguous = false;
        for (Method method : getMethods(clazz, name)) {
            int cost = getCost(method, args, types);
            if (cost >= 0 && (bestCost < 0 || cost < bestCost)) {
                bestMethod = method;
                bestCost = cost;
                isAmbiguous = false;
            } else if (cost >= 0 && cost == bestCost) {
                isAmbiguous |= !Arrays.equals(method.getParameterTypes(), bestMethod.getParameterTypes());
            }
        }
        if (isAmbiguous) {
            throw FunctionApiUtils.getTypeError("Several methods " + name + " of " + clazz.getName()
                    + " fit the arguments");
        }
        return bestMethod;
    }

    private static Property findProperty(Class<?> clazz, String name) {
        return PROPERTIES.get(clazz).computeIfAbsent(name, key -> {
            Field field = null;
            try {
                field = clazz.getField(JvmNameUtils.encode(key));
                if (Modifier.isStatic(field.getModifiers())) {
                    field = clazz.getField(JvmNameUtils.getOptionalFieldName(key));
                }
                if (Modifier.isStatic(field.getModifiers())
                        || !Modifier.isPublic(field.getDeclaringClass().getModifiers())) {
                    field = null;
                }
            } catch (NoSuchFieldException e) {
                // The property can have accessors
            }
            return new Property(field, findAccessor(clazz, key, true), findAccessor(clazz, key, false));
        });
    }

    /** Resolve the helper of the exact selected overload, including the packed rest parameter. */
    static Method findDefaultMethod(Method method, int maskCount) {
        Class<?>[] types = Arrays.copyOf(method.getParameterTypes(), method.getParameterCount() + maskCount);
        Arrays.fill(types, method.getParameterCount(), types.length, int.class);
        try {
            Method helper = method.getDeclaringClass().getMethod(DefaultMaskUtils.getMaskedName(method.getName()), types);
            return helper.isSynthetic() ? helper : null;
        } catch (NoSuchMethodException e) {
            return null;
        }
    }

    /**
     * Get the cost of passing a value to a parameter.
     *
     * @return the cost, which is higher for a worse conversion and negative if there is none
     */
    private static int getCost(Object arg, String argType, Class<?> type) {
        Class<?> targetType = getWrapperClass(type);
        if (type.descriptorString().equals(argType)) {
            // The caller declares the same type
            return 0;
        }
        if (argType != null && argType.length() == 1 && type.isPrimitive() && arg instanceof Number number) {
            int distance = NUMBER_TYPES.indexOf(targetType) - NUMBER_TYPES.indexOf(number.getClass());
            if (distance > 0) {
                return distance;
            }
        }
        if (arg == null || arg == FunctionApiUtils.OMITTED) {
            return type.isPrimitive() ? COST_LOSS : COST_SUPER_TYPE;
        }
        Object object = ObjectApiUtils.unwrap(arg);
        if (targetType.isInstance(arg) || targetType.isInstance(object)) {
            int boxing = argType != null && (argType.length() == 1) != type.isPrimitive() ? COST_ADAPTATION : 0;
            return boxing + (targetType == object.getClass() ? 1 : targetType == Object.class ? 2 * COST_SUPER_TYPE : COST_SUPER_TYPE);
        }
        Object value = ObjectApiUtils.toValue(object);
        if (value != object && targetType.isInstance(value)) {
            return COST_CONVERSION;
        }
        if (value instanceof Number number && NUMBER_TYPES.contains(targetType)) {
            int distance = NUMBER_TYPES.indexOf(targetType) - NUMBER_TYPES.indexOf(number.getClass());
            return distance > 0 && NUMBER_TYPES.contains(number.getClass()) ? COST_CONVERSION + distance
                    : NumberApiUtils.isEqual(number, convert(number, targetType))
                    ? 2 * COST_CONVERSION - distance : COST_LOSS;
        }
        if (value instanceof Character && targetType == String.class
                || value instanceof String text && targetType == Character.class && text.length() == 1) {
            return COST_CONVERSION;
        }
        if (type.isArray() && (object instanceof List<?> || object.getClass().isArray())
                || object.getClass().isArray() && type.isAssignableFrom(ArrayList.class)
                || EnumValue.class.isAssignableFrom(type) && (value instanceof Number || value instanceof String)) {
            return COST_ADAPTATION;
        }
        return isAdaptable(object, type) ? COST_ADAPTATION : -1;
    }

    private static int getCost(Method method, Object[] args, List<String> argTypes) {
        Class<?>[] types = method.getParameterTypes();
        int fixedCount = method.isVarArgs() ? types.length - 1 : types.length;
        int cost = method.isVarArgs() ? COST_LOSS : 0;
        int count = args.length;
        while (count > 0 && args[count - 1] == FunctionApiUtils.OMITTED) {
            count--;
        }
        for (int i = 0; i < Math.max(count, fixedCount); i++) {
            if (i >= args.length) {
                if (types[i].isPrimitive()) {
                    return -1;
                }
                cost += COST_MISSING_ARGUMENT;
                continue;
            }
            String argType = argTypes == null ? null : argTypes.get(i);
            if (i >= count) {
                // An overload with fewer parameters calculates the default value
                cost += COST_LOSS;
            } else if (i < fixedCount || method.isVarArgs()) {
                int argCost = i < fixedCount ? getCost(args[i], argType, types[i])
                        : args.length == types.length && types[i].isInstance(args[i])
                        ? 0 : getCost(args[i], argType, types[fixedCount].getComponentType());
                if (argCost < 0) {
                    return -1;
                }
                cost += argCost;
            } else {
                cost += COST_SURPLUS_ARGUMENT;
            }
        }
        return cost;
    }

    /**
     * Get the public instance methods that are no method of {@link Object}.
     */
    private static List<Method> getMethods(Class<?> clazz, int parameterCount) {
        return Arrays.stream(clazz.getMethods()).filter(method ->
                (parameterCount < 0 || method.getParameterCount() == parameterCount)
                        && !Modifier.isStatic(method.getModifiers()) && !method.isBridge()
                        && method.getDeclaringClass() != Object.class).toList();
    }

    /**
     * Get the methods with a name in the source code, which excludes the methods that the compiler adds.
     */
    private static List<Method> getMethods(Class<?> clazz, String name) {
        return METHODS.get(clazz).computeIfAbsent(name, key -> getMethods(clazz, -1).stream().filter(method -> {
            SourceName sourceName = getSourceName(method);
            return !method.isSynthetic() && sourceName.isMethod() && sourceName.name.equals(key);
        }).map(method -> findAccessibleMethod(clazz, method)).filter(Objects::nonNull).toList());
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
        Map<Object, Object> indexedMembers =
                object instanceof IndexedValue indexedValue ? indexedValue.swc4j$getIndexedMembers() : Map.of();
        if (object.getClass().isSynthetic()) {
            // An object literal with a spread knows the order of its members
            indexedMembers.keySet().stream().map(String.class::cast)
                    .filter(name -> hasOwnMember(object, name)).forEach(names::add);
        }
        for (Class<?> clazz : classes) {
            for (Field field : clazz.getDeclaredFields()) {
                String name = getPropertyName(field);
                if (Modifier.isPublic(field.getModifiers()) && !Modifier.isStatic(field.getModifiers())
                        && (!field.isSynthetic() || hasOwnMember(object, name))) {
                    names.add(name);
                }
            }
        }
        indexedMembers.keySet().stream().map(String.class::cast)
                .filter(name -> !names.contains(name) && hasOwnMember(object, name)).forEach(names::add);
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
        for (boolean isGetter : new boolean[]{true, false}) {
            String prefix = JvmNameUtils.getAccessorFieldPrefix(isGetter);
            if (field.getName().startsWith(prefix)) {
                return JvmNameUtils.decode(field.getName().substring(prefix.length()));
            }
        }
        String prefix = JvmNameUtils.getOptionalFieldName("");
        return JvmNameUtils.decode(field.getName().startsWith(prefix)
                ? field.getName().substring(prefix.length()) : field.getName());
    }

    /**
     * Get the name of a method in the source code.
     *
     * @param method the method
     * @return the name
     */
    static SourceName getSourceName(Method method) {
        SourceName sourceName = SOURCE_NAMES.get(method.getDeclaringClass()).map(
                sourceNames -> sourceNames.get(method.getName() + ";" + method.getParameterCount())).orElse(null);
        return sourceName != null ? sourceName
                : new SourceName(ClassWriter.SourceNameKind.METHOD, JvmNameUtils.decode(method.getName()), false);
    }

    private static Class<?> getWrapperClass(Class<?> type) {
        return type.isPrimitive() && type != void.class ? Array.get(Array.newInstance(type, 1), 0).getClass() : type;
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
     * Has an object all members that an interface of the program requires.
     *
     * @param object the object
     * @param type   the interface
     * @return true : yes, false : no
     */
    static boolean hasMembers(Object object, Class<?> type) {
        return type.isInterface() && isDeclaredInTypeScript(type) && ObjectApiUtils.isAdaptable(object)
                && Arrays.stream(type.getMethods())
                .filter(method -> Modifier.isAbstract(method.getModifiers()) && !FunctionApiUtils.isObjectMethod(method))
                .map(MemberApiUtils::getSourceName).allMatch(sourceName -> sourceName.isIndex()
                        || sourceName.isOptional || ObjectApiUtils.hasMember(sourceName.name, object));
    }

    /**
     * Does a class have a method, which excludes the methods that the compiler adds for optional members.
     *
     * @param object the object
     * @param name   the name in the source code
     * @return true : yes, false : no
     */
    static boolean hasMethod(Object object, String name) {
        return !getMethods(object.getClass(), name).isEmpty();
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
        try {
            if (field != null && (!field.isSynthetic() || field.get(object) != null
                    || object instanceof IndexedValue indexed && indexed.swc4j$getIndexedMembers().containsKey(name))) {
                return true;
            }
        } catch (IllegalAccessException e) {
            return false;
        }
        return clazz.isSynthetic() && Arrays.stream(clazz.getFields()).anyMatch(accessorField ->
                accessorField.getName().equals(JvmNameUtils.getAccessorFieldName(name, true))
                        || accessorField.getName().equals(JvmNameUtils.getAccessorFieldName(name, false)))
                || field == null && object instanceof IndexedValue indexedValue
                && indexedValue.swc4j$getIndexedMembers().containsKey(name);
    }

    /** Does the interface require only a numeric length? */
    private static boolean isLengthInterface(Class<?> type) {
        boolean getter = false;
        for (Method method : type.getMethods()) {
            SourceName member = getSourceName(method);
            if (member.isOptional || !Modifier.isAbstract(method.getModifiers())) {
                continue;
            }
            if (member.isMethod() || !"length".equals(member.name)) {
                return false;
            }
            if (method.getReturnType() != void.class) {
                Class<?> result = getWrapperClass(method.getReturnType());
                if (result != Object.class && !Number.class.isAssignableFrom(result)) {
                    return false;
                }
                getter = true;
            }
        }
        return getter;
    }

    /**
     * Can an object be used as an interface that its class does not implement.
     */
    private static boolean isAdaptable(Object object, Class<?> type) {
        return type.isInterface() && (FunctionApiUtils.isFunction(object) ? FunctionApiUtils.isFunctionType(type)
                : SOURCE_NAMES.get(type).isPresent() && (ObjectApiUtils.isAdaptable(object)
                || ObjectApiUtils.hasLength(object) && isLengthInterface(type)));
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
     * Did the compiler generate an interface from the source code of a program.
     *
     * @param clazz the class
     * @return true : yes, false : no
     */
    static boolean isDeclaredInTypeScript(Class<?> clazz) {
        return SOURCE_NAMES.get(clazz).isPresent();
    }

    private static Optional<Map<String, SourceName>> readSourceNames(Class<?> clazz) {
        SourceNames annotation = clazz.getDeclaredAnnotation(SourceNames.class);
        if (annotation == null) {
            // A class of Java, or a class whose names are clear
            return Optional.empty();
        }
        Map<String, SourceName> sourceNames = new HashMap<>();
        for (String entry : annotation.value()) {
            String[] parts = entry.split(";", -1);
            for (ClassWriter.SourceNameKind kind : ClassWriter.SourceNameKind.values()) {
                if (kind.getSymbol().equals(parts[2])) {
                    sourceNames.put(parts[0] + ";" + parts[1],
                            new SourceName(kind, JvmNameUtils.decode(parts[3]), parts.length > 4));
                }
            }
        }
        return Optional.of(sourceNames);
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
                property.setter.invoke(object, convertChecked(name, value, property.setter.getParameterTypes()[0]));
            } else if (property.field != null && !Modifier.isFinal(property.field.getModifiers())) {
                property.field.set(object, convertChecked(name, value, property.field.getType()));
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

    /** A reflected argument or write must fit the actual integer type of the member. */
    static Object convertChecked(String name, Object value, Class<?> type) {
        Object converted = convert(value, type);
        if (value instanceof Number number && converted instanceof Number result && value != converted
                && type != float.class && type != Float.class && type != double.class && type != Double.class
                && !NumberApiUtils.isEqual(number, result)) {
            throw FunctionApiUtils.getTypeError("The value " + number + " cannot be stored in " + name
                    + " without losing precision");
        }
        return converted;
    }

    @SuppressWarnings("unchecked")
    private static <E extends Throwable> RuntimeException throwUnchecked(Throwable throwable) throws E {
        throw (E) throwable;
    }

    private record Property(Field field, Method getter, Method setter) {
    }

    /**
     * The name of a method in the source code.
     *
     * @param kind       the kind of the member
     * @param name       the name of the method or the property
     * @param isOptional true if an object does not have to have the member
     */
    record SourceName(ClassWriter.SourceNameKind kind, String name, boolean isOptional) {
        boolean isAccessor() {
            return kind == ClassWriter.SourceNameKind.ACCESSOR;
        }

        boolean isIndex() {
            return kind == ClassWriter.SourceNameKind.INDEX;
        }

        boolean isMethod() {
            return kind == ClassWriter.SourceNameKind.METHOD;
        }
    }
}
