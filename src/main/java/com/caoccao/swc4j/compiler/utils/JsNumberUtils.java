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

package com.caoccao.swc4j.compiler.utils;

import java.math.BigDecimal;
import java.math.MathContext;
import java.math.RoundingMode;
import java.util.function.Predicate;

/**
 * Converts numbers to strings the way JavaScript does.
 * <p>
 * JavaScript renders a number without a fractional part as an integer ({@code 1.0} becomes
 * {@code "1"}), keeps the fraction otherwise ({@code 1.5} becomes {@code "1.5"}), and switches to
 * exponent notation outside of {@code [1e-6, 1e21)} ({@code 1e21} becomes {@code "1e+21"}).
 * Java's own {@code Double.toString} disagrees on every one of those points.
 */
public final class JsNumberUtils {
    /**
     * All numbers with so many digits have different doubles, so a text with so many digits is the only one.
     */
    private static final int DOUBLE_DIGITS = 15;
    private static final int FLOAT_DIGITS = 6;
    /**
     * The largest integer up to which all integers are exact.
     */
    private static final double MAX_SAFE_INTEGER = 0x1p53;

    private JsNumberUtils() {
    }

    /**
     * Write a positive number as JavaScript does: without an exponent from 1e-6 to 1e21.
     */
    private static String format(BigDecimal value) {
        BigDecimal number = value.stripTrailingZeros();
        String digits = number.unscaledValue().toString();
        int count = digits.length();
        // The position of the decimal point
        int position = count - number.scale();
        if (position > 21 || position <= -6) {
            int exponent = position - 1;
            return digits.charAt(0) + (count == 1 ? "" : "." + digits.substring(1))
                    + "e" + (exponent < 0 ? "-" : "+") + Math.abs(exponent);
        }
        if (position >= count) {
            return digits + "0".repeat(position - count);
        }
        return position > 0 ? digits.substring(0, position) + "." + digits.substring(position)
                : "0." + "0".repeat(-position) + digits;
    }

    /**
     * Get the number with a count of digits that is the closest one to a value and that is read as the value again.
     *
     * @return the number or null if there is none
     */
    private static BigDecimal getClosest(BigDecimal exactValue, int digits, Predicate<BigDecimal> filter) {
        BigDecimal lower = exactValue.round(new MathContext(digits, RoundingMode.DOWN));
        BigDecimal upper = exactValue.round(new MathContext(digits, RoundingMode.UP));
        boolean isLower = filter.test(lower);
        boolean isUpper = filter.test(upper);
        if (!isLower || !isUpper) {
            return isLower ? lower : isUpper ? upper : null;
        }
        int comparison = exactValue.subtract(lower).compareTo(upper.subtract(exactValue));
        return comparison < 0 || comparison == 0 && !lower.unscaledValue().testBit(0) ? lower : upper;
    }

    /**
     * Get the shortest number that is read as a value again, and the closest one of them. Java writes more digits than
     * necessary for some numbers.
     *
     * @param text       the text of Java
     * @param exactValue the exact value
     * @param isUnique   true if a text with a few digits is the shortest one
     * @param maxDigits  the count of the digits that are always different numbers
     * @param filter     tests if a number is read as the value
     */
    private static BigDecimal getShortest(
            String text, BigDecimal exactValue, boolean isUnique, int maxDigits, Predicate<BigDecimal> filter) {
        BigDecimal number = new BigDecimal(text).stripTrailingZeros();
        if (isUnique && number.precision() <= maxDigits) {
            return number;
        }
        for (int digits = number.precision(); digits > 0; digits--) {
            BigDecimal shorterNumber = getClosest(exactValue, digits, filter);
            if (shorterNumber == null) {
                break;
            }
            number = shorterNumber;
        }
        return number;
    }

    /**
     * Converts a double to its JavaScript string representation.
     *
     * @param value the value
     * @return the JavaScript string representation
     */
    public static String toString(double value) {
        if (Double.isNaN(value)) {
            return "NaN";
        }
        if (value == Double.POSITIVE_INFINITY) {
            return "Infinity";
        }
        if (value == Double.NEGATIVE_INFINITY) {
            return "-Infinity";
        }
        if (value == 0) {
            // JavaScript renders both zeroes as "0"
            return "0";
        }
        double absoluteValue = Math.abs(value);
        if (value == Math.rint(value) && absoluteValue <= MAX_SAFE_INTEGER) {
            return Long.toString((long) value);
        }
        return (value < 0 ? "-" : "") + format(getShortest(Double.toString(absoluteValue),
                new BigDecimal(absoluteValue), absoluteValue >= Double.MIN_NORMAL, DOUBLE_DIGITS,
                number -> number.doubleValue() == absoluteValue));
    }

    /**
     * Convert a number of the type float to the shortest text that JavaScript would use for it.
     *
     * @param value the number
     * @return the text
     */
    public static String toString(float value) {
        if (Float.isNaN(value) || Float.isInfinite(value) || value == 0) {
            return toString((double) value);
        }
        float absoluteValue = Math.abs(value);
        return (value < 0 ? "-" : "") + format(getShortest(Float.toString(absoluteValue),
                new BigDecimal(absoluteValue), absoluteValue >= Float.MIN_NORMAL, FLOAT_DIGITS,
                number -> number.floatValue() == absoluteValue));
    }
}
