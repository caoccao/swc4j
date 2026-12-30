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
 * A method of an object literal, whose {@code this} is the object that has the method.
 * <p>
 * The names of the methods that the runtime calls start with {@code swc4j$}. No member of a program has such a name in the
 * class file.
 */
public interface ReceiverFunction extends FunctionValue {
    /**
     * Get the same function for another object, which is a copy of the object that has the method.
     *
     * @param receiver the object
     * @return the function
     */
    Object swc4j$withReceiver(Object receiver);
}
