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

/**
 * A property that is read and written by methods: the accessors of a class or a property of an interface.
 *
 * @param getter the method that returns the value or null if the property cannot be read
 * @param setter the method that sets the value or null if the property cannot be assigned
 */
public record PropertyInfo(MethodInfo getter, MethodInfo setter) {
    /**
     * Combine the accessors of two declarations.
     *
     * @param other the other declaration, whose accessors are used where this one has none
     * @return the property with all accessors
     */
    public PropertyInfo merge(PropertyInfo other) {
        return other == null ? this
                : new PropertyInfo(getter == null ? other.getter : getter, setter == null ? other.setter : setter);
    }
}
