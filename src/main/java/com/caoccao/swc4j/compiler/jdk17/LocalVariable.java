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


package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;

/**
 * Represents a local variable in the compilation context.
 *
 * @param name        the variable name
 * @param type        the JVM type descriptor
 * @param index       the local variable slot index
 * @param mutable     true if declared with 'let' or 'var' (can be reassigned)
 * @param holderIndex the slot index for the array that holds the value of a variable that closures share, or -1
 * @param details     what is known beyond the type
 */
public record LocalVariable(
        String name, String type, int index, boolean mutable, int holderIndex, Details details) {
    /**
     * Gets the holder type descriptor for this variable's type.
     * For example, "I" (int) becomes "[I" (int[]).
     *
     * @return the holder array type descriptor
     */
    public String getHolderType() {
        return ConstantJavaType.ARRAY_PREFIX + type;
    }

    /**
     * Check if the value is in an array, because closures share the variable and it changes.
     *
     * @return true if the variable has a holder
     */
    public boolean needsHolder() {
        return holderIndex >= 0;
    }

    /**
     * What is known about a variable beyond its type.
     *
     * @param genericTypeInfo the declared content of a collection or null
     * @param constantExpr    the initial value of a constant or null
     * @param declaration     the declaration of a variable whose type was inferred and can become wider, or null
     */
    public record Details(GenericTypeInfo genericTypeInfo, ISwc4jAstExpr constantExpr, ISwc4jAst declaration) {
        /**
         * The details of a variable of which only the type is known.
         */
        public static final Details EMPTY = new Details(null, null, null);
    }
}
