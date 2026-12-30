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
 * A method of an object as a value, for example the optional method in {@code if (plugin.start) ...}.
 *
 * @param object the object
 * @param name   the name of the method in the source code
 */
public record MethodValue(Object object, String name) implements FunctionValue {
    @Override
    public boolean equals(Object other) {
        return other instanceof MethodValue methodValue && object == methodValue.object && name.equals(methodValue.name);
    }

    @Override
    public int hashCode() {
        return 31 * System.identityHashCode(object) + name.hashCode();
    }
}
