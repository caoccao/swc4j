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

import com.caoccao.swc4j.compiler.utils.json.JsonUtils;
import com.caoccao.swc4j.exceptions.JsSyntaxError;
import com.caoccao.swc4j.exceptions.JsTypeError;

/**
 * Runtime implementations of the methods of JSON. The provider reports its errors as Java exceptions, and the program gets
 * the errors that JavaScript throws.
 */
public final class JsonApiUtils {
    private JsonApiUtils() {
    }

    /**
     * Parse a text.
     *
     * @param json the text
     * @return the value
     */
    public static Object parse(String json) {
        try {
            return JsonUtils.parse(json);
        } catch (RuntimeException e) {
            throw ErrorApiUtils.getUnchecked(new JsSyntaxError(e.getMessage(), e));
        }
    }

    /**
     * Convert a value to a text.
     *
     * @param value the value
     * @return the text
     */
    public static String stringify(Object value) {
        try {
            return JsonUtils.stringify(value);
        } catch (RuntimeException e) {
            throw ErrorApiUtils.getUnchecked(new JsTypeError(e.getMessage(), e));
        }
    }

    /**
     * Convert a value to a text. An error of the replacer reaches the program unchanged.
     *
     * @param value    the value
     * @param replacer the function or the names of the members, or null
     * @param space    the indentation or null
     * @return the text
     */
    public static String stringify(Object value, Object replacer, Object space) {
        return JsonUtils.stringify(value, replacer, space);
    }
}
