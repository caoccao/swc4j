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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstDecl;
import com.caoccao.swc4j.ast.module.Swc4jAstExportDecl;
import com.caoccao.swc4j.ast.module.Swc4jAstTsModuleBlock;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsModuleDecl;

import java.util.ArrayList;
import java.util.List;

/**
 * Lists the declarations of a program together with their namespaces.
 */
public final class DeclarationCollector {
    private DeclarationCollector() {
    }

    /**
     * Collect the declarations of a program, those of nested namespaces included.
     *
     * @param nodes       the module items or statements of the program
     * @param packageName the package of the program
     * @return the declarations in source order
     */
    public static List<Declaration> collect(List<? extends ISwc4jAst> nodes, String packageName) {
        List<Declaration> declarations = new ArrayList<>();
        // Without a namespace there is no outside
        collect(nodes, packageName == null ? "" : packageName, true, declarations);
        return declarations;
    }

    private static void collect(
            List<? extends ISwc4jAst> nodes,
            String packageName,
            boolean isTopLevel,
            List<Declaration> declarations) {
        for (ISwc4jAst node : nodes) {
            boolean isExported = node instanceof Swc4jAstExportDecl;
            ISwc4jAst decl = node instanceof Swc4jAstExportDecl exportDecl ? exportDecl.getDecl() : node;
            if (decl instanceof Swc4jAstTsModuleDecl tsModuleDecl) {
                if (tsModuleDecl.getBody().isPresent()
                        && tsModuleDecl.getBody().get() instanceof Swc4jAstTsModuleBlock tsModuleBlock) {
                    String moduleName = tsModuleDecl.getId().toString();
                    collect(tsModuleBlock.getBody(),
                            packageName.isEmpty() ? moduleName : packageName + "." + moduleName, false, declarations);
                }
            } else if (decl instanceof ISwc4jAstDecl astDecl) {
                declarations.add(new Declaration(astDecl, packageName, isTopLevel || isExported));
            }
        }
    }

    /**
     * A declaration.
     *
     * @param decl        the declaration
     * @param packageName the package that its namespaces stand for
     * @param isExported  true if it can be used outside of its namespace
     */
    public record Declaration(ISwc4jAstDecl decl, String packageName, boolean isExported) {
        /**
         * Get the qualified name of a type or function in the namespace of the declaration.
         *
         * @param name the simple name
         * @return the qualified name
         */
        public String getQualifiedName(String name) {
            return packageName.isEmpty() ? name : packageName + "." + name;
        }
    }
}
