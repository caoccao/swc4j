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
     * @return the message
     */
    public static String getMessage(Throwable throwable) {
        return throwable.getMessage();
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
     * Get the name of an exception.
     *
     * @param throwable the exception
     * @return the name of a JavaScript error, otherwise the simple name of the class
     */
    public static String getName(Throwable throwable) {
        return throwable instanceof JsError jsError ? jsError.getName() : throwable.getClass().getSimpleName();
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
}
