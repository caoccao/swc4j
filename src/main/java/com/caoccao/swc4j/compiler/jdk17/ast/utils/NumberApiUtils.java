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

import com.caoccao.swc4j.exceptions.JsRangeError;

import java.math.BigDecimal;
import java.math.BigInteger;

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
    /**
     * The largest number of bits of a BigInt, which is the one of V8.
     */
    private static final int MAX_BIG_INTEGER_SIZE = 1 << 30;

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
        Object leftValue = ObjectApiUtils.toValue(left);
        Object rightValue = ObjectApiUtils.toValue(right);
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

    /** Only integral Java numbers may participate in BigInt operations. */
    private static void checkPair(Number left, Number right) {
        if (left instanceof BigInteger && (right instanceof Double || right instanceof Float)
                || right instanceof BigInteger && (left instanceof Double || left instanceof Float)) {
            throw FunctionApiUtils.getTypeError("Cannot mix BigInt and floating-point values");
        }
    }

    /**
     * Check the number of bits of a result before it is calculated, because the memory is limited.
     */
    private static void checkSize(BigInteger bitCount) {
        if (bitCount.compareTo(BigInteger.valueOf(MAX_BIG_INTEGER_SIZE)) > 0) {
            throw ErrorApiUtils.getUnchecked(new JsRangeError("Maximum BigInt size exceeded"));
        }
    }

    /**
     * Compare two numbers or two strings. A member of an enum is compared by its value.
     *
     * @param left  the left operand
     * @param right the right operand
     * @return the comparison result as a double, or NaN if one of them is NaN
     */
    public static double compare(Object left, Object right) {
        Object leftObject = ObjectApiUtils.toValue(left);
        Object rightObject = ObjectApiUtils.toValue(right);
        if (isText(leftObject) && isText(rightObject)
                && (leftObject instanceof String || rightObject instanceof String)) {
            return leftObject.toString().compareTo(rightObject.toString());
        }
        Number leftNumber = toNumber(leftObject);
        Number rightNumber = toNumber(rightObject);
        double leftValue = leftNumber.doubleValue();
        double rightValue = rightNumber.doubleValue();
        if (Double.isNaN(leftValue) || Double.isNaN(rightValue)) {
            return Double.NaN;
        }
        boolean isExact = isExact(leftNumber) && isExact(rightNumber);
        if (!isExact && (Double.isInfinite(leftValue) || Double.isInfinite(rightValue))) {
            // A BigInt can be outside of the range of a double, but it is less than infinity
            return isInfinite(leftNumber) || isInfinite(rightNumber)
                    ? Double.compare(isInfinite(leftNumber) ? leftValue : 0, isInfinite(rightNumber) ? rightValue : 0)
                    : toBigDecimal(leftNumber).compareTo(toBigDecimal(rightNumber));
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
     * @param value the number, or a member of an enum with a number
     * @param delta 1 or -1
     * @return the new number, which has the type of the old one
     */
    public static Object increment(Object value, int delta) {
        Object number = ObjectApiUtils.toValue(value);
        if (number instanceof Integer integerValue) {
            return integerValue + delta;
        }
        if (number instanceof Byte byteValue) {
            return (byte) (byteValue + delta);
        }
        if (number instanceof Short shortValue) {
            return (short) (shortValue + delta);
        }
        if (number instanceof Character characterValue) {
            return (char) (characterValue + delta);
        }
        if (number instanceof Number) {
            return calculate(number, delta, '+');
        }
        throw new IllegalArgumentException("Cannot apply " + (delta > 0 ? "++" : "--") + " to a value of type "
                + (value == null ? "null" : value.getClass().getName()));
    }

    /**
     * Are two values equal as the operator {@code ===} says. Numbers of different Java types can be equal, but a BigInt is
     * never equal to another number. A member of an enum is equal to its value, a function to its adapters, and an object
     * only to itself.
     *
     * @param left  the left value
     * @param right the right value
     * @return true : yes, false : no
     */
    public static boolean isEqual(Object left, Object right) {
        Object leftValue = ObjectApiUtils.toValue(left);
        Object rightValue = ObjectApiUtils.toValue(right);
        if (leftValue == rightValue) {
            return !isNaN(leftValue);
        }
        if (leftValue instanceof Number leftNumber && rightValue instanceof Number rightNumber) {
            return leftNumber instanceof BigInteger == rightNumber instanceof BigInteger
                    && compare(leftNumber, rightNumber) == 0;
        }
        if (isText(leftValue) && isText(rightValue)) {
            return leftValue.toString().equals(rightValue.toString());
        }
        return leftValue instanceof Boolean ? leftValue.equals(rightValue)
                : leftValue instanceof FunctionValue && FunctionApiUtils.isSame(leftValue, rightValue);
    }

    private static boolean isExact(Number number) {
        return !(number instanceof Double) && !(number instanceof Float);
    }

    private static boolean isInfinite(Number number) {
        return !isExact(number) && Double.isInfinite(number.doubleValue());
    }

    /**
     * Are two values equal as the operator {@code ==} says. Unlike {@code ===}, a BigInt is equal to the same number.
     *
     * @param left  the left value
     * @param right the right value
     * @return true : yes, false : no
     */
    public static boolean isLooselyEqual(Object left, Object right) {
        Object leftValue = ObjectApiUtils.toValue(left);
        Object rightValue = ObjectApiUtils.toValue(right);
        return leftValue instanceof Number && rightValue instanceof Number
                ? compare(leftValue, rightValue) == 0 : isEqual(leftValue, rightValue);
    }

    private static boolean isNaN(Object value) {
        return value instanceof Double number && number.isNaN() || value instanceof Float floatNumber && floatNumber.isNaN();
    }

    /**
     * Are two values the same as the method includes() says. Unlike {@code ===}, NaN is the same as itself.
     *
     * @param left  the left value
     * @param right the right value
     * @return true : yes, false : no
     */
    public static boolean isSame(Object left, Object right) {
        return isEqual(left, right) || isNaN(left) && isNaN(right);
    }

    private static boolean isText(Object value) {
        return value instanceof String || value instanceof Character;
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
        checkPair(leftNumber, rightNumber);
        return leftNumber instanceof BigInteger leftValue ? power(leftValue, rightNumber)
                : (Object) Math.pow(leftNumber.doubleValue(), rightNumber.doubleValue());
    }

    /**
     * Calculate a power of a BigInt.
     *
     * @param base     the base
     * @param exponent the exponent
     * @return the power
     */
    public static BigInteger power(BigInteger base, Object exponent) {
        return power(base, toCount(exponent), MAX_BIG_INTEGER_SIZE);
    }

    /** Bound the magnitude of the result and each intermediate product. */
    static BigInteger power(BigInteger base, BigInteger count, int maxBits) {
        if (count.signum() < 0) {
            throw ErrorApiUtils.getUnchecked(new JsRangeError("Exponent must be non-negative"));
        }
        if (base.bitLength() <= 1 && base.abs().compareTo(BigInteger.ONE) <= 0) {
            // 0, 1 and -1 have a power for each exponent
            return count.signum() == 0 || base.signum() < 0 && !count.testBit(0) ? BigInteger.ONE : base;
        }
        int bits = base.abs().bitLength();
        // The magnitude needs at least (bits - 1) * count + 1 bits, with equality for powers of two.
        if (count.compareTo(BigInteger.valueOf((maxBits - 1L) / (bits - 1))) > 0) {
            throw ErrorApiUtils.getUnchecked(new JsRangeError("Maximum BigInt size exceeded"));
        }
        int exponent = count.intValue();
        if ((long) bits * exponent <= maxBits || base.abs().bitCount() == 1) {
            return base.pow(exponent);
        }
        BigInteger result = BigInteger.ONE;
        for (int remaining = exponent; remaining > 0; remaining >>>= 1) {
            if ((remaining & 1) != 0) {
                result = multiplyBounded(result, base, maxBits);
            }
            if (remaining > 1) {
                base = multiplyBounded(base, base, maxBits);
            }
        }
        return result;
    }

    private static BigInteger multiplyBounded(BigInteger left, BigInteger right, int maxBits) {
        if ((long) left.abs().bitLength() + right.abs().bitLength() - 1 <= maxBits) {
            BigInteger result = left.multiply(right);
            if (result.abs().bitLength() <= maxBits) {
                return result;
            }
        }
        throw ErrorApiUtils.getUnchecked(new JsRangeError("Maximum BigInt size exceeded"));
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
        checkPair(number, toNumber(distance));
        if (number instanceof BigInteger bigInteger) {
            BigInteger count = toCount(distance);
            return shift(bigInteger, operator == '<' ? count : count.negate());
        }
        int bits = toInt32(distance);
        boolean isNumber = getRank(number) >= RANK_FLOAT || getRank(toNumber(distance)) >= RANK_FLOAT;
        int intValue = toInt32(number);
        int result = switch (operator) {
            case '<' -> intValue << bits;
            case '>' -> intValue >> bits;
            default -> intValue >>> bits;
        };
        long longResult = operator == 'u' ? Integer.toUnsignedLong(result) : result;
        return isNumber ? (Object) (double) longResult : number instanceof Long ? (Object) longResult : result;
    }

    /**
     * Shift a BigInt.
     *
     * @param value the BigInt
     * @param count the number of bits to the left, or to the right if it is negative
     * @return the result
     */
    private static BigInteger shift(BigInteger value, BigInteger count) {
        if (count.signum() > 0) {
            if (value.signum() != 0) {
                checkSize(count.add(BigInteger.valueOf(value.bitLength())));
            }
            return value.signum() == 0 ? value : value.shiftLeft(count.intValue());
        }
        // Only the sign is left if all bits are shifted out
        return count.negate().compareTo(BigInteger.valueOf(value.bitLength())) > 0
                ? BigInteger.valueOf(value.signum() < 0 ? -1 : 0) : value.shiftRight(count.negate().intValue());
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
     * Shift a BigInt to the left.
     *
     * @param value    the BigInt
     * @param distance the number of bits
     * @return the result
     */
    public static BigInteger shiftLeft(BigInteger value, Object distance) {
        return shift(value, toCount(distance));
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
     * Shift a BigInt to the right.
     *
     * @param value    the BigInt
     * @param distance the number of bits
     * @return the result
     */
    public static BigInteger shiftRight(BigInteger value, Object distance) {
        return shift(value, toCount(distance).negate());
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
        if (number instanceof Double || number instanceof Float) {
            throw FunctionApiUtils.getTypeError("Cannot mix BigInt and floating-point values");
        }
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
     * Convert the right operand of a shift or a power of a BigInt.
     */
    private static BigInteger toCount(Object value) {
        Number number = toNumber(value);
        return toBigInteger(number);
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
     * Apply the number alternative of a union to a dynamically typed value.
     *
     * @param value the value being stored
     * @return the number as a double, or the original value for a bigint or a nonnumeric value
     */
    public static Object widenNumber(Object value) {
        return value instanceof Number number && !(number instanceof java.math.BigInteger) ? number.doubleValue() : value;
    }

    /**
     * Preserve fractions and non-finite values until the built-in applies its own conversion.
     *
     * @param value        the argument
     * @param defaultValue the fallback for a missing argument
     * @return the numeric argument or its fallback
     */
    public static double toDouble(Object value, int defaultValue) {
        return value == null ? defaultValue : toNumber(value).doubleValue();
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
        return value == null ? defaultValue : (int) toNumber(value).doubleValue();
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
     * Convert a value of an unknown type to an integer of 32 bits as the bit operators of JavaScript do.
     *
     * @param value the number
     * @return the integer
     */
    public static int toInt32(Object value) {
        Number number = toNumber(value);
        return getRank(number) == RANK_FLOAT || getRank(number) == RANK_DOUBLE
                ? toInt32(number.doubleValue()) : number.intValue();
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
        if (value instanceof EnumValue enumValue) {
            return toNumber(enumValue.getEnumValue());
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
