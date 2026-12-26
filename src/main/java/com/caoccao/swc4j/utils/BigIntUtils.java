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

package com.caoccao.swc4j.utils;

import com.caoccao.swc4j.ast.enums.Swc4jAstBigIntSign;
import com.caoccao.swc4j.constants.ISwc4jConstants;

import java.math.BigInteger;

/**
 * Conversion of BigInt literals to signs and numeric values.
 *
 * @since 3.0.0
 */
public final class BigIntUtils {
    private BigIntUtils() {
    }

    /**
     * Parse the raw text of a BigInt literal, such as {@code 1n} or the literal type {@code -1n}, into its sign.
     * <p>
     * By design, this only looks for a leading minus sign. It does not validate the text, which {@link #parseValue(String)} does,
     * and zero is no special case.
     *
     * @param raw the literal, or null if absent
     * @return minus if the text starts with a minus sign, or else plus, or no sign if the raw text is absent
     * @since 3.0.0
     */
    public static Swc4jAstBigIntSign parseSign(String raw) {
        if (raw == null) {
            return Swc4jAstBigIntSign.NoSign;
        }
        return raw.startsWith("-") ? Swc4jAstBigIntSign.Minus : Swc4jAstBigIntSign.Plus;
    }

    /**
     * Parse the raw text of a BigInt literal, such as {@code 1_000n} or {@code 0xFFn}, into its value.
     * <p>
     * By design, this ignores a leading minus sign, as in the literal type {@code -1n}. {@link #parseSign(String)} returns the
     * sign, so the value is never negative.
     *
     * @param raw the literal with the {@code n} suffix, optional digit separators, an optional radix prefix and an optional minus sign, or null if absent
     * @return the value without the sign, or zero if the raw text is absent
     * @throws NumberFormatException if the supplied text is empty or malformed
     * @since 3.0.0
     */
    public static BigInteger parseValue(String raw) {
        if (raw == null) {
            return BigInteger.ZERO;
        }
        if (!raw.endsWith(ISwc4jConstants.N)) {
            throw new NumberFormatException("BigInt " + raw + " does not end with " + ISwc4jConstants.N);
        }
        String digits = raw.substring(raw.startsWith("-") ? 1 : 0, raw.length() - ISwc4jConstants.N.length());
        int radix = 10;
        if (digits.length() > 2 && digits.charAt(0) == '0') {
            radix = switch (Character.toLowerCase(digits.charAt(1))) {
                case 'x' -> 16;
                case 'o' -> 8;
                case 'b' -> 2;
                default -> 10;
            };
            if (radix != 10) {
                digits = digits.substring(2);
            }
        }
        if (digits.isEmpty() || (radix == 10 && digits.length() > 1 && digits.startsWith("0"))) {
            throw new NumberFormatException("Invalid BigInt " + raw);
        }
        boolean afterDigit = false;
        for (int i = 0; i < digits.length(); ++i) {
            char c = digits.charAt(i);
            if (c == '_' && afterDigit && i + 1 < digits.length()) {
                afterDigit = false;
            } else if (c <= 127 && Character.digit(c, radix) >= 0) {
                afterDigit = true;
            } else {
                throw new NumberFormatException("Invalid BigInt " + raw);
            }
        }
        return new BigInteger(digits.replace("_", ""), radix);
    }
}
