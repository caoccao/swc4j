/*
 * Copyright (c) 2023-2025. caoccao.com Sam Cao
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

package com.caoccao.swc4j.sanitizer.checkers;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstProgram;
import com.caoccao.swc4j.sanitizer.exceptions.SanitizerException;
import com.caoccao.swc4j.sanitizer.options.SanitizerOptions;

/**
 * The interface Sanitizer checker.
 *
 * @since 0.7.0
 */
public interface ISanitizerChecker {
    /**
     * Check the given code string.
     *
     * @param codeString the code string
     * @throws SanitizerException the sanitizer exception
     * @since 0.7.0
     */
    void check(String codeString) throws SanitizerException;

    /**
     * Gets option.
     *
     * @return the option
     * @since 0.7.0
     */
    SanitizerOptions getOptions();

    /**
     * Gets program.
     *
     * @param <AST> the type parameter
     * @return the program
     * @since 0.7.0
     */
    <AST extends ISwc4jAst> ISwc4jAstProgram<AST> getProgram();

    /**
     * Set options.
     *
     * @param options the options
     * @since 0.7.0
     */
    void setOptions(SanitizerOptions options);
}
