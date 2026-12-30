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

import java.math.BigDecimal;
import java.math.BigInteger;
import java.util.Objects;

/**
 * Arithmetic at runtime for values whose static type is erased, such as the elements of a list. The result has
 * the type that Java gives to the same operation on the primitive types.
 */
public final class NumberApiUtils {
    private static final int RANK_BIG_INTEGER = 4;
    private static final int RANK_DOUBLE = 3;
    private static final int RANK_FLOAT = 2;
    private static final int RANK_INTEGER = 0;
    private static final int RANK_LONG = 1;

    private NumberApiUtils() {
    }

    /**
     * Add two values. Anything but two numbers is concatenated as text.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the result
     */
    public static Object add(Object left, Object right) {
        Object leftValue = getEnumValue(left);
        Object rightValue = getEnumValue(right);
        return leftValue instanceof Number && rightValue instanceof Number
                ? calculate(leftValue, rightValue, '+')
                : ObjectApiUtils.toText(leftValue) + ObjectApiUtils.toText(rightValue);
    }

    /**
     * Calculate the bitwise and.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the result
     */
    public static Object and(Object left, Object right) {
        return calculateBits(left, right, '&');
    }

    private static Object calculate(Object left, Object right, char operator) {
        Number leftNumber = toNumber(left);
        Number rightNumber = toNumber(right);
        switch (Math.max(getRank(leftNumber), getRank(rightNumber))) {
            case RANK_BIG_INTEGER -> {
                BigInteger leftValue = toBigInteger(leftNumber);
                BigInteger rightValue = toBigInteger(rightNumber);
                return switch (operator) {
                    case '+' -> leftValue.add(rightValue);
                    case '-' -> leftValue.subtract(rightValue);
                    case '*' -> leftValue.multiply(rightValue);
                    case '/' -> leftValue.divide(rightValue);
                    default -> leftValue.remainder(rightValue);
                };
            }
            case RANK_DOUBLE -> {
                double leftValue = leftNumber.doubleValue();
                double rightValue = rightNumber.doubleValue();
                return switch (operator) {
                    case '+' -> leftValue + rightValue;
                    case '-' -> leftValue - rightValue;
                    case '*' -> leftValue * rightValue;
                    case '/' -> leftValue / rightValue;
                    default -> leftValue % rightValue;
                };
            }
            case RANK_FLOAT -> {
                float leftValue = leftNumber.floatValue();
                float rightValue = rightNumber.floatValue();
                return switch (operator) {
                    case '+' -> leftValue + rightValue;
                    case '-' -> leftValue - rightValue;
                    case '*' -> leftValue * rightValue;
                    case '/' -> leftValue / rightValue;
                    default -> leftValue % rightValue;
                };
            }
            case RANK_LONG -> {
                long leftValue = leftNumber.longValue();
                long rightValue = rightNumber.longValue();
                return switch (operator) {
                    case '+' -> leftValue + rightValue;
                    case '-' -> leftValue - rightValue;
                    case '*' -> leftValue * rightValue;
                    case '/' -> leftValue / rightValue;
                    default -> leftValue % rightValue;
                };
            }
            default -> {
                int leftValue = leftNumber.intValue();
                int rightValue = rightNumber.intValue();
                return switch (operator) {
                    case '+' -> leftValue + rightValue;
                    case '-' -> leftValue - rightValue;
                    case '*' -> leftValue * rightValue;
                    case '/' -> leftValue / rightValue;
                    default -> leftValue % rightValue;
                };
            }
        }
    }

    private static Object calculateBits(Object left, Object right, char operator) {
        Number leftNumber = toNumber(left);
        Number rightNumber = toNumber(right);
        int rank = Math.max(getRank(leftNumber), getRank(rightNumber));
        if (rank == RANK_BIG_INTEGER) {
            BigInteger leftValue = toBigInteger(leftNumber);
            BigInteger rightValue = toBigInteger(rightNumber);
            return switch (operator) {
                case '&' -> leftValue.and(rightValue);
                case '|' -> leftValue.or(rightValue);
                default -> leftValue.xor(rightValue);
            };
        }
        if (rank >= RANK_FLOAT) {
            int leftValue = toInt32(leftNumber.doubleValue());
            int rightValue = toInt32(rightNumber.doubleValue());
            return (double) switch (operator) {
                case '&' -> leftValue & rightValue;
                case '|' -> leftValue | rightValue;
                default -> leftValue ^ rightValue;
            };
        }
        // Without a declared type, a long is only a large number of the program
        int leftValue = leftNumber.intValue();
        int rightValue = rightNumber.intValue();
        int value = switch (operator) {
            case '&' -> leftValue & rightValue;
            case '|' -> leftValue | rightValue;
            default -> leftValue ^ rightValue;
        };
        return rank == RANK_LONG ? (Object) (long) value : value;
    }

    /**
     * Compare two numbers.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the comparison result as a double, or NaN if one of them is NaN
     */
    public static double compare(Object left, Object right) {
        if (left instanceof String leftString && right instanceof String rightString) {
            return leftString.compareTo(rightString);
        }
        Number leftNumber = toNumber(left);
        Number rightNumber = toNumber(right);
        double leftValue = leftNumber.doubleValue();
        double rightValue = rightNumber.doubleValue();
        if (Double.isNaN(leftValue) || Double.isNaN(rightValue)) {
            return Double.NaN;
        }
        if (Double.isInfinite(leftValue) || Double.isInfinite(rightValue)) {
            return Double.compare(leftValue, rightValue);
        }
        return toBigDecimal(leftNumber).compareTo(toBigDecimal(rightNumber));
    }

    /**
     * Divide two numbers.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the quotient, which is an integer if both operands are
     */
    public static Object divide(Object left, Object right) {
        return calculate(left, right, '/');
    }

    private static Object getEnumValue(Object value) {
        return value instanceof EnumValue enumValue ? enumValue.getEnumValue() : value;
    }

    private static int getRank(Number number) {
        if (number instanceof BigInteger) {
            return RANK_BIG_INTEGER;
        }
        if (number instanceof Integer || number instanceof Short || number instanceof Byte) {
            return RANK_INTEGER;
        }
        if (number instanceof Long) {
            return RANK_LONG;
        }
        return number instanceof Float ? RANK_FLOAT : RANK_DOUBLE;
    }

    /**
     * Increment or decrement a number.
     *
     * @param value the number
     * @param delta 1 or -1
     * @return the new number, which has the type of the old one
     */
    public static Object increment(Object value, int delta) {
        if (value instanceof Integer integerValue) {
            return integerValue + delta;
        }
        if (value instanceof Byte byteValue) {
            return (byte) (byteValue + delta);
        }
        if (value instanceof Short shortValue) {
            return (short) (shortValue + delta);
        }
        if (value instanceof Character characterValue) {
            return (char) (characterValue + delta);
        }
        if (value instanceof Number) {
            return calculate(value, delta, '+');
        }
        throw new IllegalArgumentException("Cannot apply " + (delta > 0 ? "++" : "--") + " to a value of type "
                + (value == null ? "null" : value.getClass().getName()));
    }

    /**
     * Are two values equal. Numbers of different types can be equal, an enum member is equal to its value, and a
     * function is equal to its adapters.
     *
     * @param left  the left value
     * @param right the right value
     * @return true : yes, false : no
     */
    public static boolean isEqual(Object left, Object right) {
        if (left == right) {
            return !(left instanceof Double number && number.isNaN() || left instanceof Float value && value.isNaN());
        }
        if (left instanceof EnumValue && right instanceof EnumValue) {
            return false;
        }
        Object leftValue = getEnumValue(ObjectApiUtils.unwrap(left));
        Object rightValue = getEnumValue(ObjectApiUtils.unwrap(right));
        if (leftValue instanceof Number && rightValue instanceof Number) {
            return compare(leftValue, rightValue) == 0;
        }
        if (leftValue instanceof Character && rightValue instanceof String
                || leftValue instanceof String && rightValue instanceof Character) {
            return leftValue.toString().equals(rightValue.toString());
        }
        return leftValue instanceof FunctionValue
                ? FunctionApiUtils.isSame(leftValue, rightValue) : Objects.equals(leftValue, rightValue);
    }

    /**
     * Multiply two numbers.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the product
     */
    public static Object multiply(Object left, Object right) {
        return calculate(left, right, '*');
    }

    /**
     * Negate a number.
     *
     * @param value the number
     * @return the negated number
     */
    public static Object negate(Object value) {
        Number number = toNumber(value);
        return getRank(number) == RANK_FLOAT || getRank(number) == RANK_DOUBLE
                ? calculate(number, -1, '*') // Negates zero
                : calculate(0, number, '-');
    }

    /**
     * Calculate the bitwise not.
     *
     * @param value the number
     * @return the result
     */
    public static Object not(Object value) {
        return calculateBits(value, -1, '^');
    }

    /**
     * Calculate the bitwise or.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the result
     */
    public static Object or(Object left, Object right) {
        return calculateBits(left, right, '|');
    }

    /**
     * Get the value of the unary plus.
     *
     * @param value the operand
     * @return the number
     */
    public static Object plus(Object value) {
        return toNumber(value);
    }

    /**
     * Calculate a power.
     *
     * @param left  the base
     * @param right the exponent
     * @return the power as a double, or as a big integer if the base is one
     */
    public static Object power(Object left, Object right) {
        Number leftNumber = toNumber(left);
        Number rightNumber = toNumber(right);
        if (leftNumber instanceof BigInteger leftValue) {
            return leftValue.pow(rightNumber.intValue());
        }
        return Math.pow(leftNumber.doubleValue(), rightNumber.doubleValue());
    }

    /**
     * Calculate the remainder of a division.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the remainder
     */
    public static Object remainder(Object left, Object right) {
        return calculate(left, right, '%');
    }

    private static Object shift(Object value, Object distance, char operator) {
        Number number = toNumber(value);
        int bits = getRank(toNumber(distance)) >= RANK_FLOAT
                ? toInt32(toNumber(distance).doubleValue()) : toNumber(distance).intValue();
        if (number instanceof BigInteger bigInteger) {
            return operator == '<' ? bigInteger.shiftLeft(bits) : bigInteger.shiftRight(bits);
        }
        boolean isNumber = getRank(number) >= RANK_FLOAT || getRank(toNumber(distance)) >= RANK_FLOAT;
        int intValue = getRank(number) >= RANK_FLOAT ? toInt32(number.doubleValue()) : number.intValue();
        int result = switch (operator) {
            case '<' -> intValue << bits;
            case '>' -> intValue >> bits;
            default -> intValue >>> bits;
        };
        long longResult = operator == 'u' ? Integer.toUnsignedLong(result) : result;
        return isNumber ? (Object) (double) longResult : number instanceof Long ? (Object) longResult : result;
    }

    /**
     * Shift a number to the left.
     *
     * @param value    the number
     * @param distance the number of bits
     * @return the result
     */
    public static Object shiftLeft(Object value, Object distance) {
        return shift(value, distance, '<');
    }

    /**
     * Shift a number to the right and keep its sign.
     *
     * @param value    the number
     * @param distance the number of bits
     * @return the result
     */
    public static Object shiftRight(Object value, Object distance) {
        return shift(value, distance, '>');
    }

    /**
     * Shift a number to the right and fill it with zeros.
     *
     * @param value    the number
     * @param distance the number of bits
     * @return the result
     */
    public static Object shiftRightUnsigned(Object value, Object distance) {
        return shift(value, distance, 'u');
    }

    /**
     * Subtract two numbers.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the difference
     */
    public static Object subtract(Object left, Object right) {
        return calculate(left, right, '-');
    }

    private static BigDecimal toBigDecimal(Number number) {
        if (number instanceof BigDecimal bigDecimal) {
            return bigDecimal;
        }
        return number instanceof Double || number instanceof Float
                ? new BigDecimal(number.doubleValue())
                : new BigDecimal(number.toString());
    }

    private static BigInteger toBigInteger(Number number) {
        return number instanceof BigInteger bigInteger ? bigInteger : BigInteger.valueOf(number.longValue());
    }

    /**
     * Convert a number.
     *
     * @param value the number or null
     * @return the number as a byte or null
     */
    public static Byte toByte(Object value) {
        return value == null ? null : Byte.valueOf(toNumber(value).byteValue());
    }

    /**
     * Convert a number.
     *
     * @param value the number or null
     * @return the number as a double or null
     */
    public static Double toDouble(Object value) {
        return value == null ? null : Double.valueOf(toNumber(value).doubleValue());
    }

    /**
     * Convert a number.
     *
     * @param value the number or null
     * @return the number as a float or null
     */
    public static Float toFloat(Object value) {
        return value == null ? null : Float.valueOf(toNumber(value).floatValue());
    }

    /**
     * Convert an argument to an integer.
     *
     * @param value        the argument
     * @param defaultValue the value of an undefined argument
     * @return the integer
     */
    public static int toInt(Object value, int defaultValue) {
        return value == null ? defaultValue : toNumber(getEnumValue(value)).intValue();
    }

    /**
     * Convert a number to an integer of 32 bits as the bit operators of JavaScript do: the fraction is removed, and the
     * higher bits are lost.
     *
     * @param value the number
     * @return the integer, which is 0 for NaN and the infinite numbers
     */
    public static int toInt32(double value) {
        // The remainder is exact, and it is NaN if the number is not finite
        return (int) (long) (value % 4294967296.0);
    }

    /**
     * Convert a number.
     *
     * @param value the number or null
     * @return the number as an int or null
     */
    public static Integer toInteger(Object value) {
        return value == null ? null : Integer.valueOf(toNumber(value).intValue());
    }

    /**
     * Convert a number.
     *
     * @param value the number or null
     * @return the number as a long or null
     */
    public static Long toLong(Object value) {
        return value == null ? null : Long.valueOf(toNumber(value).longValue());
    }

    private static Number toNumber(Object value) {
        if (value instanceof Number number) {
            return number;
        }
        if (value instanceof Character character) {
            return (int) character;
        }
        if (value instanceof Boolean booleanValue) {
            return booleanValue ? 1 : 0;
        }
        throw new IllegalArgumentException(
                "A number is required, but got " + (value == null ? "null" : value.getClass().getName()));
    }

    /**
     * Convert a number.
     *
     * @param value the number or null
     * @return the number as a short or null
     */
    public static Short toShort(Object value) {
        return value == null ? null : Short.valueOf(toNumber(value).shortValue());
    }

    /**
     * Calculate the bitwise exclusive or.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the result
     */
    public static Object xor(Object left, Object right) {
        return calculateBits(left, right, '^');
    }
}
