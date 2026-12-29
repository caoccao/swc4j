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

import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBool;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;

/**
 * Utility class for control flow analysis.
 */
public final class ControlFlowUtils {
    private ControlFlowUtils() {
    }

    /**
     * Checks if the given expression is a constant true value.
     * This includes literal {@code true} and non-zero numeric literals.
     *
     * @param testExpr the expression to check
     * @return {@code true} if the expression is a constant truthy value
     */
    public static boolean isConstantTrue(ISwc4jAstExpr testExpr) {
        if (testExpr instanceof Swc4jAstBool bool) {
            return bool.isValue();
        }
        if (testExpr instanceof Swc4jAstNumber number) {
            // getRaw returns an Optional, so comparing it with a String is always false
            return number.getValue() != 0;
        }
        return false;
    }
}
