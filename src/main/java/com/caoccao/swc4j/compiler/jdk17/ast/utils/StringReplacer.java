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
 * The callback of String.replace() and String.replaceAll().
 */
@FunctionalInterface
public interface StringReplacer {
    /**
     * Get the replacement of a match.
     *
     * @param match  the match
     * @param offset the index of the match
     * @param string the whole string
     * @return the replacement
     */
    Object call(String match, int offset, String string);
}
