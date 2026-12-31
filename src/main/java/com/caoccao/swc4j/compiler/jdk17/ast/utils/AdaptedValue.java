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
 * Marks the classes that the compiler generates to use an object as an interface that its class does not implement.
 * <p>
 * The method has a name that no method of the program gets, because {@code JvmNameUtils} escapes such names.
 */
public interface AdaptedValue {
    /**
     * Get the object that has the members.
     *
     * @return the object
     */
    Object swc4j$getAdaptedValue();
}
