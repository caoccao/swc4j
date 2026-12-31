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

/**
 * Marks the classes that the compiler generates for functions.
 * <p>
 * A function keeps its identity when it is converted to another function type or when its name is used several times.
 * <p>
 * The method has a name that no method of the program gets, because {@code JvmNameUtils} escapes such names.
 */
public interface FunctionValue {
    /**
     * Get the object that is the same for all values that stand for this function.
     *
     * @return the identity
     */
    default Object swc4j$getFunctionIdentity() {
        return this;
    }
}
