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

import java.math.BigInteger;

/**
 * Decides at runtime if a value that is no boolean is true as a condition. The generated code calls it.
 */
public final class TruthinessApiUtils {
    private TruthinessApiUtils() {
    }

    /**
     * Check if a number is true as a condition.
     *
     * @param value the number
     * @return false for zero and NaN
     */
    public static boolean isTruthy(double value) {
        return value != 0 && !Double.isNaN(value);
    }

    /**
     * Check if an object is true as a condition.
     *
     * @param object the object
     * @return false for null, false, zero, NaN and an empty string, also as the value of a member of an enum
     */
    public static boolean isTruthy(Object object) {
        Object value = ObjectApiUtils.toValue(object);
        if (value instanceof Boolean booleanValue) {
            return booleanValue;
        }
        if (value instanceof BigInteger number) {
            return number.signum() != 0;
        }
        if (value instanceof Number number) {
            return isTruthy(number.doubleValue());
        }
        if (value instanceof Character character) {
            return character != 0;
        }
        if (value instanceof CharSequence charSequence) {
            return !charSequence.isEmpty();
        }
        return value != null;
    }
}
