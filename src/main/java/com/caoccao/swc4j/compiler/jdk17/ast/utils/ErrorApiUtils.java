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

import com.caoccao.swc4j.compiler.constants.ConstantJavaField;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.exceptions.JsError;
import com.caoccao.swc4j.exceptions.JsRangeError;
import com.caoccao.swc4j.exceptions.JsTypeError;

import java.util.Arrays;

/**
 * Runtime implementations of the properties of JavaScript errors for all Java exceptions.
 */
public final class ErrorApiUtils {
    private ErrorApiUtils() {
    }

    /**
     * Get the cause of an exception.
     *
     * @param throwable the exception
     * @return the cause
     */
    public static Throwable getCause(Throwable throwable) {
        return throwable.getCause();
    }

    /**
     * Get the message of an exception.
     *
     * @param throwable the exception
     * @return the message, which is empty for an error without a message
     */
    public static String getMessage(Throwable throwable) {
        String message = throwable.getMessage();
        return message == null && throwable instanceof JsError ? "" : message;
    }

    /**
     * Get the name of the method of this class that returns a property.
     *
     * @param name the name of the property
     * @return the method name
     */
    public static String getMethodName(String name) {
        return "get" + Character.toUpperCase(name.charAt(0)) + name.substring(1);
    }

    /**
     * Get the name of an exception. The exceptions that the JVM throws where JavaScript throws an error have the name of
     * this error.
     *
     * @param throwable the exception
     * @return the name
     */
    public static String getName(Throwable throwable) {
        if (throwable instanceof JsError jsError) {
            return jsError.getName();
        }
        if (throwable instanceof NullPointerException || throwable instanceof ClassCastException) {
            return JsTypeError.NAME;
        }
        return throwable instanceof ArithmeticException || throwable instanceof NegativeArraySizeException
                || throwable instanceof StackOverflowError ? JsRangeError.NAME : throwable.getClass().getSimpleName();
    }

    /**
     * Get the type of a property.
     *
     * @param name the name of the property
     * @return the type descriptor or null if errors do not have the property
     */
    public static String getPropertyType(String name) {
        return switch (name) {
            case ConstantJavaField.PROPERTY_MESSAGE, ConstantJavaField.PROPERTY_STACK,
                 ConstantJavaField.PROPERTY_NAME -> ConstantJavaType.LJAVA_LANG_STRING;
            case ConstantJavaField.PROPERTY_CAUSE -> ConstantJavaType.LJAVA_LANG_THROWABLE;
            default -> null;
        };
    }

    /**
     * Get the stack trace of an exception.
     *
     * @param throwable the exception
     * @return the stack trace as text
     */
    public static String getStack(Throwable throwable) {
        return Arrays.toString(throwable.getStackTrace());
    }

    /**
     * Throw an error out of a method that does not declare it. The bytecode has no checked exceptions.
     *
     * @param throwable the error
     * @param <E>       the type of the exception as the caller sees it
     * @return nothing, so that a caller can write {@code throw getUnchecked(error)}
     * @throws E the error
     */
    @SuppressWarnings("unchecked")
    public static <E extends Throwable> RuntimeException getUnchecked(Throwable throwable) throws E {
        throw (E) throwable;
    }

    /**
     * Can the program assign a value to a property of an error.
     *
     * @param name the name of the property
     * @return true : yes, false : no
     */
    public static boolean isAssignable(String name) {
        return ConstantJavaField.PROPERTY_MESSAGE.equals(name) || ConstantJavaField.PROPERTY_NAME.equals(name);
    }

    /**
     * Is a value an instance of a JavaScript error type. Every exception is an {@code Error}, and the exceptions of the
     * JVM have the type that their name says.
     *
     * @param value the value
     * @param clazz the class of the error type
     * @return true : yes, false : no
     */
    public static boolean isInstance(Object value, Class<?> clazz) {
        return clazz == JsError.class ? value instanceof Throwable : clazz.isInstance(value)
                || value instanceof Throwable throwable && !(value instanceof JsError)
                && clazz.getSimpleName().equals("Js" + getName(throwable));
    }

    /**
     * Is a class one of the JavaScript error types.
     *
     * @param internalName the internal name of the class
     * @return true : yes, false : no
     */
    public static boolean isJsError(String internalName) {
        return internalName.startsWith("com/caoccao/swc4j/exceptions/Js");
    }

    private static JsError writable(Throwable throwable) throws JsTypeError {
        if (throwable instanceof JsError error) {
            return error;
        }
        throw new JsTypeError("Cannot change the properties of a Java exception");
    }

    /**
     * Set the message of a writable JavaScript error.
     *
     * @param throwable the error
     * @param message the new message
     * @throws JsTypeError if the error is a Java exception
     */
    public static void setMessage(Throwable throwable, String message) throws JsTypeError {
        writable(throwable).setMessage(message);
    }

    /**
     * Set the name of a writable JavaScript error.
     *
     * @param throwable the error
     * @param name the new name
     * @throws JsTypeError if the error is a Java exception
     */
    public static void setName(Throwable throwable, String name) throws JsTypeError {
        writable(throwable).setName(name);
    }
}
