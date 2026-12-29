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

import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;

import java.math.BigDecimal;
import java.math.BigInteger;

/**
 * Evaluates constant numbers without the limits of a primitive type.
 */
public final class ConstantUtils {
    private ConstantUtils() {
    }

    /**
     * Get the exact value of a numeric literal, which may have a sign.
     *
     * @param expr the expression
     * @return the value, or null if the expression is no numeric literal
     */
    public static BigDecimal getNumber(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstUnaryExpr unaryExpr) {
            BigDecimal value = getNumber(unaryExpr.getArg());
            if (value != null && unaryExpr.getOp() == Swc4jAstUnaryOp.Minus) {
                return value.negate();
            }
            return unaryExpr.getOp() == Swc4jAstUnaryOp.Plus ? value : null;
        }
        return innerExpr instanceof Swc4jAstNumber number ? getNumber(number) : null;
    }

    /**
     * Get the exact value of a numeric literal.
     *
     * @param number the literal
     * @return the value, or null if it is infinite
     */
    public static BigDecimal getNumber(Swc4jAstNumber number) {
        String raw = number.getRaw().orElse("").replace("_", "").toLowerCase();
        try {
            if (raw.startsWith("0x")) {
                return new BigDecimal(new BigInteger(raw.substring(2), 16));
            }
            if (raw.startsWith("0o")) {
                return new BigDecimal(new BigInteger(raw.substring(2), 8));
            }
            if (raw.startsWith("0b")) {
                return new BigDecimal(new BigInteger(raw.substring(2), 2));
            }
            if (!raw.isEmpty() && !(raw.length() > 1 && raw.charAt(0) == '0' && Character.isDigit(raw.charAt(1)))) {
                return new BigDecimal(raw);
            }
        } catch (NumberFormatException e) {
            // Fall back to the value of the parser
        }
        double value = number.getValue();
        return Double.isInfinite(value) || Double.isNaN(value) ? null : new BigDecimal(value);
    }

    /**
     * Get the int with the same value.
     *
     * @param value the value
     * @return the int, or null if there is none
     */
    public static Integer toInt(BigDecimal value) {
        try {
            return value.intValueExact();
        } catch (ArithmeticException e) {
            return null;
        }
    }

    /**
     * Get the long with the same value.
     *
     * @param value the value
     * @return the long, or null if there is none
     */
    public static Long toLong(BigDecimal value) {
        try {
            return value.longValueExact();
        } catch (ArithmeticException e) {
            return null;
        }
    }
}
