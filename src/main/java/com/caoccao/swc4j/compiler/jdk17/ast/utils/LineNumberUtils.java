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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;

/**
 * Adds the line numbers of the source code to the debug information.
 */
public final class LineNumberUtils {
    private LineNumberUtils() {
    }

    /**
     * Let the following instructions belong to the line where an AST node starts.
     *
     * @param compiler the compiler
     * @param code     the code
     * @param ast      the AST node or null
     */
    public static void setLineNumber(ByteCodeCompiler compiler, CodeBuilder code, ISwc4jAst ast) {
        if (compiler.getOptions().debug() && ast != null && ast.getSpan() != null && ast.getSpan().getLine() > 0) {
            code.setLineNumber(ast.getSpan().getLine());
        }
    }
}
