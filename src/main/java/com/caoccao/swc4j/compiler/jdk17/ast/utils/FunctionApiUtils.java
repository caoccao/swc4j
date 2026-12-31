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

import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.exceptions.JsTypeError;

import java.lang.reflect.Array;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.Proxy;
import java.util.Arrays;
import java.util.BitSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Functions at runtime whose static type is erased.
 */
public final class FunctionApiUtils {
    /**
     * Stands for an argument that a call omits, which selects the default value of the parameter. Unlike it, null can be a
     * value of the parameter.
     */
    public static final Object OMITTED = new Object() {
        @Override
        public String toString() {
            return "undefined";
        }
    };
    private static final ClassValue<Optional<Method>> FUNCTION_METHODS = new ClassValue<>() {
        @Override
        protected Optional<Method> computeValue(Class<?> clazz) {
            return Optional.ofNullable(findFunctionMethod(clazz));
        }
    };
    private static final ThreadLocal<Omission> OMISSION = new ThreadLocal<>();
    private static final Map<String, List<String>> PARAMETER_TYPES = new ConcurrentHashMap<>();
    /**
     * Is there a call with an omitted argument in the program. A stale value only costs time.
     */
    private static boolean isOmissionUsed;

    private FunctionApiUtils() {
    }

    /**
     * Get a function as the member of another object. The {@code this} of a method of an object literal is the object that
     * has the method.
     *
     * @param value    the value of the member
     * @param receiver the object that gets the member
     * @return the function for the object, or the value itself if it is something else
     */
    static Object bind(Object value, Object receiver) {
        return value instanceof ReceiverFunction function ? function.swc4j$withReceiver(receiver) : value;
    }

    /**
     * Call a function. Missing arguments are undefined, and additional ones are ignored.
     *
     * @param function the function
     * @param args     the arguments
     * @return the result, which is null if the function returns nothing
     */
    public static Object call(Object function, Object[] args) {
        if (function instanceof MethodValue methodValue) {
            return callMember(methodValue.object(), methodValue.name(), args, null);
        }
        Method method = function == null ? null : FUNCTION_METHODS.get(function.getClass()).orElse(null);
        if (method == null) {
            throw function == null ? new NullPointerException("Cannot call null")
                    : new ClassCastException(function.getClass().getName() + " is not a function");
        }
        Object[] actualArgs = args.clone();
        BitSet omittedArguments = new BitSet();
        for (int i = 0; i < method.getParameterCount(); i++) {
            if (i >= args.length || args[i] == OMITTED) {
                omittedArguments.set(i);
            }
            if (i < args.length && args[i] == OMITTED) {
                actualArgs[i] = null;
            }
        }
        omitArguments(function, omittedArguments);
        return invoke(function, method, actualArgs);
    }

    /**
     * Call a method of an object. The members of a map can be functions.
     *
     * @param object     the object, which can be the function itself
     * @param name       the name of the method
     * @param args       the arguments, omitted ones are {@link #OMITTED}
     * @param descriptor the descriptor with the declared types of the arguments or null
     * @return the result, which is null if the method returns nothing
     */
    public static Object callMember(Object object, String name, Object[] args, String descriptor) {
        if (isFunction(object)) {
            return call(object, args);
        }
        Method method = object == null ? null : MemberApiUtils.findMethod(object.getClass(), name, args,
                descriptor == null ? null : PARAMETER_TYPES.computeIfAbsent(descriptor, ScoreUtils::parseParameterDescriptors));
        if (method != null) {
            return invokeWithDefaults(object, method, args);
        }
        // The member is read once, because a getter can return another function the next time
        Object member = ObjectApiUtils.getMember(object, name);
        boolean isSameMethod = member instanceof MethodValue methodValue
                && methodValue.object() == object && methodValue.name().equals(name);
        if (member == null || isSameMethod) {
            throw getTypeError(member == null ? name + " is not a function"
                    : "The method " + name + " of " + object.getClass().getName() + " does not accept the arguments");
        }
        return call(member, args);
    }

    /** Resolve a callable property now. Real overloads still need the values of the arguments. */
    public static Object prepareMember(Object receiver, String name, Class<?> type) {
        if (receiver == null) {
            throw new NullPointerException("Cannot read " + name + " of null");
        }
        if (receiver instanceof AdaptedValue adapted) {
            Object object = adapted.swc4j$getAdaptedValue();
            if (!isFunction(object) && !MemberApiUtils.hasMethod(object, name)) {
                Object member = ObjectApiUtils.getMember(object, name);
                if (isFunction(member)) {
                    return MemberApiUtils.adapt(member, type);
                }
                // Evaluate the arguments before reporting a non-callable value, without reading the getter again.
                return Proxy.newProxyInstance(type.getClassLoader(), new Class<?>[]{type},
                        (proxy, method, args) -> {
                            throw getTypeError(name + " is not a function");
                        });
            }
        }
        return receiver;
    }

    /**
     * Read an optional member once, before the arguments. A method retains its receiver so the
     * selected overload handles the call. A getter's result takes the place of the receiver.
     */
    public static Object prepareOptionalMember(Object receiver, String name, Class<?> type) {
        Object member = ObjectApiUtils.getMember(receiver, name);
        if (member == null) {
            return null;
        }
        if (member instanceof MethodValue method && method.object() == ObjectApiUtils.unwrap(receiver)
                && name.equals(method.name())) {
            return receiver;
        }
        return MemberApiUtils.adapt(member, type);
    }

    /** Forward omitted trailing arguments from a generated interface overload. */
    public static void omitTrailingArguments(Object function, int start, int end) {
        BitSet arguments = new BitSet();
        arguments.set(start, end);
        omitArguments(function, arguments);
    }

    /** Merge positions past the actual rest length with explicit omissions from the caller. */
    public static void omitMissingArguments(Object function, Object rest, int start, int end) {
        int count = start + (rest == null ? 0 : Array.getLength(rest));
        if (count < end) {
            BitSet omitted = takeOmittedArguments(function);
            if (omitted == null) {
                omitted = new BitSet();
            }
            omitted.set(count, end);
            omitArguments(function, omitted);
        }
    }

    /**
     * Get one argument from a rest array, including primitive arrays.
     *
     * @param args  the rest array
     * @param index the zero-based parameter index
     * @return the boxed argument or null if omitted
     */
    public static Object getArgument(Object args, int index) {
        return args == null || index >= Array.getLength(args) ? null : Array.get(args, index);
    }

    /**
     * Copy the remaining arguments and preserve the component type of the original array.
     *
     * @param args the rest arguments
     * @param start the first argument after the fixed parameters
     * @return the remaining array, or null if the input is null
     */
    public static Object getRemainingArguments(Object args, int start) {
        if (args == null) {
            return null;
        }
        int count = Math.max(0, Array.getLength(args) - start);
        Object result = Array.newInstance(args.getClass().getComponentType(), count);
        if (count > 0) {
            System.arraycopy(args, start, result, 0, count);
        }
        return result;
    }

    /**
     * Expand the last, packed array of an adapter call before forwarding it to a function.
     *
     * @param args the fixed arguments and the rest array
     * @return the arguments in source order
     */
    public static Object[] expandRest(Object[] args) {
        int fixed = args.length - 1;
        Object tail = args[fixed];
        int length = tail == null || tail == OMITTED ? 0 : Array.getLength(tail);
        Object[] expanded = Arrays.copyOf(args, fixed + length);
        for (int i = 0; i < length; i++) {
            expanded[fixed + i] = Array.get(tail, i);
        }
        return expanded;
    }

    private static Method findFunctionMethod(Class<?> clazz) {
        boolean isFunction = FunctionValue.class.isAssignableFrom(clazz) || clazz.isHidden();
        for (Class<?> type = clazz; type != null; type = type.getSuperclass()) {
            for (Class<?> interfaceClass : type.getInterfaces()) {
                // The only method of an interface such as Comparable does not make an object a function
                Method method = Modifier.isPublic(interfaceClass.getModifiers())
                        && (isFunction || isFunctionType(interfaceClass)) ? findSingleMethod(interfaceClass) : null;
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
        return value instanceof FunctionValue functionValue ? functionValue.swc4j$getFunctionIdentity() : value;
    }

    /**
     * Throw a TypeError.
     *
     * @param message the message
     * @return nothing, so that a caller can write {@code throw getTypeError(message)}
     */
    static RuntimeException getTypeError(String message) {
        return ErrorApiUtils.getUnchecked(new JsTypeError(message));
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
     * Call a method. An omitted argument before other ones selects the default value of its parameter, and so does null if
     * the parameter has a primitive type. The method itself decides about null for the other parameters.
     */
    private static Object invokeWithDefaults(Object object, Method method, Object[] args) {
        Class<?>[] types = method.getParameterTypes();
        int maskCount = DefaultMaskUtils.getMaskCount(types.length);
        int[] masks = new int[maskCount];
        Object[] actualArgs = args.clone();
        boolean isMasked = false;
        int fixedCount = method.isVarArgs() ? types.length - 1 : types.length;
        for (int i = 0; i < args.length; i++) {
            boolean isOmitted = args[i] == OMITTED;
            actualArgs[i] = isOmitted ? null : args[i];
            if (i < fixedCount && (isOmitted || args[i] == null && types[i].isPrimitive())) {
                isMasked = true;
                masks[i / DefaultMaskUtils.MASK_SIZE] |= DefaultMaskUtils.getBit(i);
                actualArgs[i] = Array.get(Array.newInstance(types[i], 1), 0);
            }
        }
        Method defaultMethod = !isMasked ? null : MemberApiUtils.findDefaultMethod(method, maskCount);
        if (defaultMethod == null) {
            return invoke(object, method, actualArgs);
        }
        Object[] maskedArgs = Arrays.copyOf(MemberApiUtils.convertArguments(method, actualArgs), types.length + maskCount);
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
     * Is an interface the type of functions.
     *
     * @param interfaceClass the interface
     * @return true : yes, false : no
     */
    static boolean isFunctionType(Class<?> interfaceClass) {
        Method method = findSingleMethod(interfaceClass);
        return method != null && (interfaceClass.isAnnotationPresent(FunctionalInterface.class)
                || MemberApiUtils.isDeclaredInTypeScript(interfaceClass) && MemberApiUtils.getSourceName(method).isMethod());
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

    /**
     * Tell a function that the next call omits arguments. A functional interface has one method with all parameters, so an
     * omitted argument is null there, which can also be a value.
     *
     * @param function  the function
     * @param arguments the bits of the arguments that the call omits
     */
    public static void omitArguments(Object function, BitSet arguments) {
        if (arguments != null && !arguments.isEmpty()) {
            isOmissionUsed = true;
            OMISSION.set(new Omission(function, arguments));
        }
    }

    /**
     * Get the arguments that a call omits. The function calls this method before any other code runs.
     *
     * @param function the function that is called
     * @return the bits of the arguments that the call omits
     */
    public static BitSet takeOmittedArguments(Object function) {
        Omission omission = isOmissionUsed ? OMISSION.get() : null;
        if (omission == null || omission.function != function) {
            return null;
        }
        OMISSION.remove();
        return omission.arguments;
    }

    /** An absent bit set means all arguments were supplied. */
    public static boolean isOmitted(BitSet arguments, int index) {
        return arguments != null && arguments.get(index);
    }

    @SuppressWarnings("unchecked")
    private static <E extends Throwable> RuntimeException throwUnchecked(Throwable throwable) throws E {
        throw (E) throwable;
    }

    private record Omission(Object function, BitSet arguments) {
    }
}
