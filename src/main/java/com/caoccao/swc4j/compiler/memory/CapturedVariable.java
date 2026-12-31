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


package com.caoccao.swc4j.compiler.memory;

import com.caoccao.swc4j.compiler.jdk17.LocalVariable;

/**
 * A variable of an outer function that a closure uses.
 *
 * @param name         the variable name in the outer function
 * @param fieldName    the field name in the closure class, null for the closure itself
 * @param type         the type descriptor of the field, which is the holder type if the variable has a holder
 * @param isHolder     true if the field contains the holder of the variable
 * @param originalType the type descriptor of the variable
 * @param isMutable    true if the closure can assign the variable
 * @param details      what is known beyond the type
 */
public record CapturedVariable(
        String name,
        String fieldName,
        String type,
        boolean isHolder,
        String originalType,
        boolean isMutable,
        LocalVariable.Details details) {
    /**
     * Constructs a variable that is captured by its value.
     *
     * @param name      the variable name in the outer function
     * @param fieldName the field name in the closure class
     * @param type      the type descriptor
     */
    public CapturedVariable(String name, String fieldName, String type) {
        this(name, fieldName, type, false, type, false, LocalVariable.Details.EMPTY);
    }
}
