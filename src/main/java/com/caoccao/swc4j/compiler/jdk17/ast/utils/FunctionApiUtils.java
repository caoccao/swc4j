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

import java.lang.reflect.Array;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.Arrays;
import java.util.Objects;
import java.util.Optional;

/**
 * Functions at runtime whose static type is erased.
 */
public final class FunctionApiUtils {
    private static final ClassValue<Optional<Method>> FUNCTION_METHODS = new ClassValue<>() {
        @Override
        protected Optional<Method> computeValue(Class<?> clazz) {
            return Optional.ofNullable(findFunctionMethod(clazz));
        }
    };

    private FunctionApiUtils() {
    }

    /**
     * Call a function. Missing arguments are null, and additional ones are ignored.
     *
     * @param function the function
     * @param args     the arguments
     * @return the result, which is null if the function returns nothing
     */
    public static Object call(Object function, Object[] args) {
        if (function instanceof MethodValue methodValue) {
            return callMember(methodValue.object(), methodValue.name(), args);
        }
        Method method = function == null ? null : FUNCTION_METHODS.get(function.getClass()).orElse(null);
        if (method == null) {
            throw function == null ? new NullPointerException("Cannot call null")
                    : new ClassCastException(function.getClass().getName() + " is not a function");
        }
        return invoke(function, method, args);
    }

    /**
     * Call a method of an object. The members of a map can be functions.
     *
     * @param object the object, which can be the function itself
     * @param name   the name of the method
     * @param args   the arguments
     * @return the result, which is null if the method returns nothing
     */
    public static Object callMember(Object object, String name, Object[] args) {
        if (isFunction(object)) {
            return call(object, args);
        }
        if (object != null) {
            // An overload for less arguments calculates the default values of the others
            for (int count = args.length; count >= 0 && (count == args.length || args[count] == null); count--) {
                boolean isLast = count == 0 || args[count - 1] != null;
                Method method = MemberApiUtils.findMethod(object.getClass(), name, count);
                if (method != null && (isLast || MemberApiUtils.findMethod(object.getClass(), name, count - 1) == null)) {
                    return invokeWithDefaults(object, method, name, Arrays.copyOf(args, count));
                }
            }
        }
        return call(ObjectApiUtils.getMember(object, name), args);
    }

    /**
     * Call an optional method of an object.
     *
     * @param object the object, which can be the function itself
     * @param name   the name of the method
     * @param args   the arguments
     * @return the result, which is null if the object has no such method
     */
    public static Object callOptionalMember(Object object, String name, Object[] args) {
        return isFunction(object) || ObjectApiUtils.getMember(object, name) != null ? callMember(object, name, args) : null;
    }

    private static Method findFunctionMethod(Class<?> clazz) {
        for (Class<?> type = clazz; type != null; type = type.getSuperclass()) {
            for (Class<?> interfaceClass : type.getInterfaces()) {
                Method method = Modifier.isPublic(interfaceClass.getModifiers()) ? findSingleMethod(interfaceClass) : null;
                if (method == null) {
                    method = findFunctionMethod(interfaceClass);
                }
                if (method != null) {
                    return method;
                }
            }
        }
        return null;
    }

    private static Method findSingleMethod(Class<?> interfaceClass) {
        Method singleMethod = null;
        for (Method method : interfaceClass.getMethods()) {
            if (Modifier.isAbstract(method.getModifiers()) && !isObjectMethod(method)) {
                if (singleMethod != null) {
                    return null;
                }
                singleMethod = method;
            }
        }
        return singleMethod;
    }

    /**
     * Get the identity of a function, which is the same for all adapters and references of the function.
     *
     * @param function the function
     * @return the identity
     */
    public static Object getIdentity(Object function) {
        Object value = ObjectApiUtils.unwrap(function);
        return value instanceof FunctionValue functionValue ? functionValue.getFunctionIdentity() : value;
    }

    private static Object invoke(Object object, Method method, Object[] args) {
        try {
            return method.invoke(object, MemberApiUtils.convertArguments(method, args));
        } catch (InvocationTargetException e) {
            throw FunctionApiUtils.<RuntimeException>throwUnchecked(e.getCause());
        } catch (IllegalAccessException e) {
            throw new ClassCastException("Cannot call " + method + ": " + e.getMessage());
        }
    }

    /**
     * Call a method. An undefined argument before other ones selects the default value of its parameter.
     */
    private static Object invokeWithDefaults(Object object, Method method, String name, Object[] args) {
        Class<?>[] types = method.getParameterTypes();
        int maskCount = DefaultMaskUtils.getMaskCount(types.length);
        Method defaultMethod = Arrays.stream(args).noneMatch(Objects::isNull) || method.isVarArgs() ? null
                : MemberApiUtils.findSyntheticMethod(object.getClass(),
                DefaultMaskUtils.getMaskedName(JvmNameUtils.encode(name)), types.length + maskCount);
        if (defaultMethod == null) {
            return invoke(object, method, args);
        }
        Object[] maskedArgs = Arrays.copyOf(args, types.length + maskCount);
        int[] masks = new int[maskCount];
        for (int i = 0; i < args.length; i++) {
            if (args[i] == null) {
                masks[i / DefaultMaskUtils.MASK_SIZE] |= DefaultMaskUtils.getBit(i);
                // The value is not used
                maskedArgs[i] = Array.get(Array.newInstance(types[i], 1), 0);
            }
        }
        for (int i = 0; i < maskCount; i++) {
            maskedArgs[types.length + i] = masks[i];
        }
        return invoke(object, defaultMethod, maskedArgs);
    }

    /**
     * Is a value a function, which excludes the instances of classes that implement a functional interface.
     *
     * @param value the value
     * @return true : yes, false : no
     */
    public static boolean isFunction(Object value) {
        Object function = ObjectApiUtils.unwrap(value);
        // The JVM generates hidden classes for the lambda expressions of Java
        return function instanceof FunctionValue || function != null && function.getClass().isHidden()
                && FUNCTION_METHODS.get(function.getClass()).isPresent();
    }

    /**
     * Does {@link Object} implement an abstract method of an interface.
     *
     * @param method the method
     * @return true : yes, false : no
     */
    public static boolean isObjectMethod(Method method) {
        try {
            return Modifier.isPublic(
                    Object.class.getMethod(method.getName(), method.getParameterTypes()).getModifiers());
        } catch (NoSuchMethodException e) {
            return false;
        }
    }

    /**
     * Are two functions the same function.
     *
     * @param function the function
     * @param other    the other value
     * @return true : yes, false : no
     */
    public static boolean isSame(Object function, Object other) {
        return isFunction(other) && getIdentity(function).equals(getIdentity(other));
    }

    @SuppressWarnings("unchecked")
    private static <E extends Throwable> RuntimeException throwUnchecked(Throwable throwable) throws E {
        throw (E) throwable;
    }
}
