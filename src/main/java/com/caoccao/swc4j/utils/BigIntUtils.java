/*
 * Copyright (c) 2026. caoccao.com Sam Cao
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

import com.caoccao.swc4j.constants.ISwc4jConstants;

import java.math.BigInteger;

/**
 * Conversion of BigInt literals to numeric values.
 *
 * @since 3.0.0
 */
public final class BigIntUtils {
    private BigIntUtils() {
    }

    /**
     * Parse the raw text of a BigInt literal, such as {@code 1_000n} or {@code 0xFFn}, into its value.
     *
     * @param raw the literal with the {@code n} suffix, optional digit separators and an optional radix prefix, or null if absent
     * @return the value, or zero if the raw text is absent
     * @throws NumberFormatException if the supplied text is empty or malformed
     * @since 3.0.0
     */
    public static BigInteger parseRaw(String raw) {
        if (raw == null) {
            return BigInteger.ZERO;
        }
        if (!raw.endsWith(ISwc4jConstants.N)) {
            throw new NumberFormatException("BigInt " + raw + " does not end with " + ISwc4jConstants.N);
        }
        String digits = raw.substring(0, raw.length() - ISwc4jConstants.N.length());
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
