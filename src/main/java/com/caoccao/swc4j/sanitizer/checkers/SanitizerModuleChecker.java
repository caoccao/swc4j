/*
 * Copyright (c) 2023-2027. caoccao.com Sam Cao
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
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstModuleDecl;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.sanitizer.exceptions.SanitizerException;
import com.caoccao.swc4j.sanitizer.options.SanitizerOptions;

/**
 * Module checker provides the following basic checks to validate if a script is a valid module.
 * 1. Whether `shebang` exists or not per options.
 * 2. `body` is not empty.
 * 3. `export` is allowed or not per options.
 * 4. `import` is allowed or not per options.
 *
 * @since 0.7.0
 */
public class SanitizerModuleChecker extends BaseSanitizerModuleChecker {
    /**
     * Instantiates a new Sanitizer module checker.
     *
     * @since 0.7.0
     */
    public SanitizerModuleChecker() {
        this(SanitizerOptions.Default);
    }

    /**
     * Instantiates a new Sanitizer module checker.
     *
     * @param options the options
     * @since 0.7.0
     */
    public SanitizerModuleChecker(SanitizerOptions options) {
        super(options);
    }

    @Override
    public void check(String codeString) throws SanitizerException {
        super.check(codeString);
        validateShebang(ISwc4jAstStmt.class);
        validateBodyNotEmpty();
        for (ISwc4jAst node : program.getBody()) {
            if (node instanceof ISwc4jAstModuleDecl) {
                validateExportNode(node.as(ISwc4jAstModuleDecl.class));
                validateImportNode(node.as(ISwc4jAstModuleDecl.class));
            } else {
                checkNode(node);
            }
        }
    }

    protected void checkNode(ISwc4jAst node) throws SanitizerException {
        validateNode(node, ISwc4jAstStmt.class);
    }

    @Override
    public String getName() {
        return "Module";
    }
}
