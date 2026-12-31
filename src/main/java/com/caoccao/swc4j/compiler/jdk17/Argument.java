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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;

/**
 * An argument of a call. The type of a literal is not final before the method is known, e.g. {@code [1, 2]} can be
 * a list or a Java array, so the expression is needed as well.
 *
 * @param expr the expression without parentheses, or null if only the type is known
 * @param type the type descriptor, {@link CodeBuilder#TYPE_NULL}, {@link #TYPE_UNDEFINED} or
 *             {@link #TYPE_FUNCTION}
 * @param undefinedOnly true if a null argument can only mean undefined
 */
public record Argument(ISwc4jAstExpr expr, String type, boolean undefinedOnly) {
    public Argument(ISwc4jAstExpr expr, String type) {
        this(expr, type, false);
    }

    /**
     * The type of a function literal or the name of a function, which gets its type from the parameter.
     */
    public static final String TYPE_FUNCTION = "function";
    /**
     * The type of {@code undefined}, which selects the default value of a parameter.
     */
    public static final String TYPE_UNDEFINED = "undefined";

    /**
     * Get an argument of a known type.
     *
     * @param type the type descriptor
     * @return the argument
     */
    public static Argument ofType(String type) {
        return new Argument(null, type);
    }

    /**
     * Check if the argument has no value.
     *
     * @return true for null and undefined
     */
    public boolean isNull() {
        return CodeBuilder.TYPE_NULL.equals(type) || TYPE_UNDEFINED.equals(type);
    }

    /**
     * Get the name of the type for messages.
     *
     * @return the name
     */
    @Override
    public String toString() {
        return isNull() || TYPE_FUNCTION.equals(type) ? type : TypeConversionUtils.descriptorToTypeName(type);
    }
}
