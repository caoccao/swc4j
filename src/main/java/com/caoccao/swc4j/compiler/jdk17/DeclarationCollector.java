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

import com.caoccao.swc4j.ast.expr.Swc4jAstClassExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.module.*;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

/**
 * Finds the declarations of a program with the namespace that they belong to.
 * <p>
 * The compiler works with this list only, so everything that it does not contain is reported here.
 */
public final class DeclarationCollector {
    private final List<Declaration> declarations = new ArrayList<>();
    private final String sourceCode;

    private DeclarationCollector(String sourceCode) {
        this.sourceCode = sourceCode;
    }

    /**
     * Collect the declarations of a program, including the content of all namespaces.
     *
     * @param sourceCode  the source code
     * @param nodes       the items of a module or a script
     * @param packageName the package of the top level
     * @return the declarations in source order
     * @throws Swc4jByteCodeCompilerException if an item cannot be compiled
     */
    public static List<Declaration> collect(
            String sourceCode, List<? extends ISwc4jAst> nodes, String packageName)
            throws Swc4jByteCodeCompilerException {
        DeclarationCollector declarationCollector = new DeclarationCollector(sourceCode);
        declarationCollector.collect(nodes, packageName == null ? "" : packageName, true);
        return declarationCollector.declarations;
    }

    private static String getQualifiedName(String packageName, String name) {
        return packageName.isEmpty() ? name : packageName + "." + name;
    }

    private void collect(List<? extends ISwc4jAst> nodes, String packageName, boolean isTopLevel)
            throws Swc4jByteCodeCompilerException {
        for (ISwc4jAst node : nodes) {
            if (node instanceof Swc4jAstExportDecl exportDecl) {
                collectDecl(exportDecl.getDecl(), packageName, true);
            } else if (node instanceof Swc4jAstExportDefaultDecl exportDefaultDecl) {
                collectDecl(getDefaultDecl(exportDefaultDecl), packageName, true);
            } else if (node instanceof ISwc4jAstDecl decl) {
                // There is no export at the top level of a script, so everything there is accessible
                collectDecl(decl, packageName, isTopLevel);
            } else if (!isIgnored(node)) {
                throw getUnsupportedException(node);
            }
        }
    }

    private void collectDecl(ISwc4jAstDecl decl, String packageName, boolean isExported)
            throws Swc4jByteCodeCompilerException {
        if (decl instanceof Swc4jAstTsModuleDecl tsModuleDecl) {
            String name = tsModuleDecl.getId() instanceof Swc4jAstStr str
                    ? str.getValue() : tsModuleDecl.getId().toString();
            if (tsModuleDecl.getBody().isPresent()) {
                collectNamespace(tsModuleDecl.getBody().get(), getQualifiedName(packageName, name));
            }
        } else if (decl instanceof Swc4jAstUsingDecl) {
            throw getUnsupportedException(decl);
        } else {
            if (decl instanceof Swc4jAstVarDecl varDecl) {
                for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
                    if (!(declarator.getName() instanceof Swc4jAstBindingIdent)) {
                        throw new Swc4jByteCodeCompilerException(sourceCode, declarator,
                                "Destructuring is not supported outside of functions and classes");
                    }
                }
            }
            declarations.add(new Declaration(decl, packageName, isExported));
        }
    }

    private void collectNamespace(ISwc4jAstTsNamespaceBody body, String packageName)
            throws Swc4jByteCodeCompilerException {
        if (body instanceof Swc4jAstTsModuleBlock tsModuleBlock) {
            collect(tsModuleBlock.getBody(), packageName, false);
        } else if (body instanceof Swc4jAstTsNamespaceDecl tsNamespaceDecl) {
            // namespace a.b {} is a namespace b in the body of a
            collectNamespace(tsNamespaceDecl.getBody(),
                    getQualifiedName(packageName, tsNamespaceDecl.getId().getSym()));
        } else {
            throw getUnsupportedException(body);
        }
    }

    private ISwc4jAstDecl getDefaultDecl(Swc4jAstExportDefaultDecl exportDefaultDecl)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstDefaultDecl decl = exportDefaultDecl.getDecl();
        if (decl instanceof ISwc4jAstDecl namedDecl) {
            return namedDecl;
        }
        Optional<Swc4jAstIdent> ident = decl instanceof Swc4jAstClassExpr classExpr ? classExpr.getIdent()
                : decl instanceof Swc4jAstFnExpr fnExpr ? fnExpr.getIdent() : Optional.empty();
        if (ident.isEmpty()) {
            throw new Swc4jByteCodeCompilerException(sourceCode, exportDefaultDecl,
                    "A default export needs a name, which becomes the name of the class or the method");
        }
        return decl instanceof Swc4jAstClassExpr classExpr
                ? new Swc4jAstClassDecl(ident.get(), false, classExpr.getClazz(), exportDefaultDecl.getSpan())
                : new Swc4jAstFnDecl(
                ident.get(), false, ((Swc4jAstFnExpr) decl).getFunction(), exportDefaultDecl.getSpan());
    }

    private Swc4jByteCodeCompilerException getUnsupportedException(ISwc4jAst node) {
        return new Swc4jByteCodeCompilerException(sourceCode, node,
                node instanceof ISwc4jAstStmt
                        ? "Statements are not supported outside of functions and classes"
                        : "Unsupported top-level declaration: " + node.getType().name());
    }

    /**
     * Check if a node needs no code: the imports are processed separately, the declarations that a list of
     * exports names are accessible anyway, and a directive has no effect.
     */
    private boolean isIgnored(ISwc4jAst node) {
        if (node instanceof Swc4jAstNamedExport namedExport) {
            return namedExport.getSrc().isEmpty() && namedExport.getSpecifiers().stream().allMatch(
                    specifier -> specifier instanceof Swc4jAstExportNamedSpecifier exportNamedSpecifier
                            && exportNamedSpecifier.getExported().isEmpty());
        }
        return node instanceof Swc4jAstImportDecl
                || node instanceof Swc4jAstEmptyStmt
                || node instanceof Swc4jAstExprStmt exprStmt && exprStmt.getExpr() instanceof Swc4jAstStr;
    }

    /**
     * A declaration and the namespace that it belongs to.
     *
     * @param decl        the declaration
     * @param packageName the namespace
     * @param isExported  true if other namespaces can use the declaration
     */
    public record Declaration(ISwc4jAstDecl decl, String packageName, boolean isExported) {
        /**
         * Get the name with the namespace.
         *
         * @param name the simple name
         * @return the qualified name
         */
        public String getQualifiedName(String name) {
            return DeclarationCollector.getQualifiedName(packageName, name);
        }
    }
}
