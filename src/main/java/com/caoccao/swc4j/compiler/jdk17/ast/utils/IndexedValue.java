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

import java.util.Map;

/**
 * An instance of a class with an index signature, which can have members with any name.
 * <p>
 * The method has a name that no method of the program gets, because {@code JvmNameUtils} escapes such names.
 */
public interface IndexedValue {
    /**
     * Get the members that the class does not declare.
     *
     * @return the modifiable values by name
     */
    Map<Object, Object> swc4j$getIndexedMembers();
}
