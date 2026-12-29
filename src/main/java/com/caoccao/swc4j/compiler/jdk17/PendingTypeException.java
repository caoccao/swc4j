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

/**
 * Reports that the type of an expression depends on the result of a function whose return type is being inferred.
 * <p>
 * The exception never leaves the compiler. It carries no stack trace, because it is part of the inference.
 */
public final class PendingTypeException extends RuntimeException {
    /**
     * Instantiates a new pending type exception.
     *
     * @param name the name of the function
     */
    public PendingTypeException(String name) {
        super("The type of " + name + " is not known yet", null, false, false);
    }
}
