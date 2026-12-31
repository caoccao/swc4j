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


package com.caoccao.swc4j.compiler.asm;

/**
 * Thrown if the final code of a method can read a local variable that has no value yet.
 */
public final class UnassignedVariableException extends IllegalStateException {
    private final int index;

    /**
     * Instantiates a new exception.
     *
     * @param index the slot of the variable
     */
    public UnassignedVariableException(int index) {
        super("Local variable " + index + " is used before it has a value");
        this.index = index;
    }

    /**
     * Get the slot of the variable.
     *
     * @return the slot index
     */
    public int getIndex() {
        return index;
    }
}
