/*
 * Copyright (c) 2024-2027. caoccao.com Sam Cao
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

package com.caoccao.swc4j.sanitizer.visitors;

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.module.*;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitor;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitorResponse;
import com.caoccao.swc4j.sanitizer.exceptions.SanitizerException;
import com.caoccao.swc4j.sanitizer.matchers.SanitizerBuiltInObjectMatcher;
import com.caoccao.swc4j.sanitizer.matchers.SanitizerIdentifierMatcher;
import com.caoccao.swc4j.sanitizer.options.SanitizerOptions;
import com.caoccao.swc4j.utils.AssertionUtils;

/**
 * Visitor that validates AST nodes against sanitizer rules.
 */
public class SanitizerVisitor extends Swc4jAstVisitor implements ISanitizerVisitor {
    /**
     * Keyword constant: "async"
     */
    protected static final String ASYNC = "async";
    /**
     * Keyword constant: "await"
     */
    protected static final String AWAIT = "await";
    /**
     * Keyword constant: "debugger"
     */
    protected static final String DEBUGGER = "debugger";
    /**
     * Keyword constant: "export"
     */
    protected static final String EXPORT = "export";
    /**
     * Keyword constant: "import"
     */
    protected static final String IMPORT = "import";
    /**
     * Keyword constant: "var"
     */
    protected static final String VAR = "var";
    /**
     * Keyword constant: "with"
     */
    protected static final String WITH = "with";
    /**
     * Keyword constant: "yield"
     */
    protected static final String YIELD = "yield";
    /**
     * The exception if validation fails
     */
    protected SanitizerException exception;
    /**
     * The sanitizer options
     */
    protected SanitizerOptions options;

    /**
     * Constructs a visitor with the given options.
     *
     * @param options the sanitizer options
     */
    public SanitizerVisitor(SanitizerOptions options) {
        this.options = AssertionUtils.notNull(options, "options");
    }

    @Override
    public SanitizerException getException() {
        return exception;
    }

    /**
     * Gets the sanitizer options.
     *
     * @return the sanitizer options
     */
    public SanitizerOptions getOptions() {
        return options;
    }

    /**
     * Raises an error and stores it in this visitor.
     *
     * @param exception the exception
     * @param node      the AST node
     */
    protected void raiseError(SanitizerException exception, ISwc4jAst node) {
        this.exception = AssertionUtils.notNull(exception, "Exception").setNode(node);
        throw new RuntimeException("Sanity check error.", exception);
    }

    /**
     * Validates that the node doesn't reference a disallowed built-in object.
     *
     * @param options the sanitizer options
     * @param node    the AST node
     */
    protected void validateBuiltInObject(SanitizerOptions options, ISwc4jAst node) {
        ISwc4jAst matchedNode = SanitizerBuiltInObjectMatcher.getInstance().matches(options, node);
        if (matchedNode != null) {
            raiseError(SanitizerException.identifierNotAllowed(matchedNode.as(Swc4jAstIdent.class).getSym()), matchedNode);
        }
    }

    /**
     * Validates that the identifier is allowed.
     *
     * @param node the AST node
     */
    protected void validateIdentifier(ISwc4jAst node) {
        ISwc4jAst matchedNode = SanitizerIdentifierMatcher.getInstance().matches(options, node);
        if (matchedNode != null) {
            raiseError(SanitizerException.identifierNotAllowed(node.as(Swc4jAstIdent.class).getSym()), matchedNode);
        }
    }

    /**
     * Validates that the identifier name is allowed.
     *
     * @param node the AST node
     */
    protected void validateIdentifierName(ISwc4jAst node) {
        ISwc4jAst matchedNode = SanitizerIdentifierMatcher.getInstance().matches(options, node);
        if (matchedNode != null) {
            raiseError(SanitizerException.identifierNotAllowed(node.as(Swc4jAstIdentName.class).getSym()), matchedNode);
        }
    }

    @Override
    public Swc4jAstVisitorResponse visitArrowExpr(Swc4jAstArrowExpr node) {
        if (!options.isKeywordAsyncEnabled() && node.isAsync()) {
            raiseError(SanitizerException.keywordNotAllowed(ASYNC), node);
        }
        return super.visitArrowExpr(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitAssignExpr(Swc4jAstAssignExpr node) {
        validateBuiltInObject(options, node);
        return super.visitAssignExpr(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitAwaitExpr(Swc4jAstAwaitExpr node) {
        if (!options.isKeywordAwaitEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(AWAIT), node);
        }
        return super.visitAwaitExpr(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitClassDecl(Swc4jAstClassDecl node) {
        validateBuiltInObject(options, node);
        return super.visitClassDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitDebuggerStmt(Swc4jAstDebuggerStmt node) {
        if (!options.isKeywordDebuggerEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(DEBUGGER), node);
        }
        return super.visitDebuggerStmt(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitExportAll(Swc4jAstExportAll node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitExportAll(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitExportDecl(Swc4jAstExportDecl node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitExportDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitExportDefaultDecl(Swc4jAstExportDefaultDecl node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitExportDefaultDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitExportDefaultExpr(Swc4jAstExportDefaultExpr node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitExportDefaultExpr(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitExportDefaultSpecifier(Swc4jAstExportDefaultSpecifier node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitExportDefaultSpecifier(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitExportNamedSpecifier(Swc4jAstExportNamedSpecifier node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitExportNamedSpecifier(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitExportNamespaceSpecifier(Swc4jAstExportNamespaceSpecifier node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitExportNamespaceSpecifier(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitFnDecl(Swc4jAstFnDecl node) {
        validateBuiltInObject(options, node);
        return super.visitFnDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitForOfStmt(Swc4jAstForOfStmt node) {
        if (!options.isKeywordAwaitEnabled() && node.isAwait()) {
            raiseError(SanitizerException.keywordNotAllowed(AWAIT), node);
        }
        return super.visitForOfStmt(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitFunction(Swc4jAstFunction node) {
        if (!options.isKeywordAsyncEnabled() && node.isAsync()) {
            raiseError(SanitizerException.keywordNotAllowed(ASYNC), node);
        }
        return super.visitFunction(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitIdent(Swc4jAstIdent node) {
        validateIdentifier(node);
        return super.visitIdent(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitIdentName(Swc4jAstIdentName node) {
        validateIdentifierName(node);
        return super.visitIdentName(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitImport(Swc4jAstImport node) {
        if (!options.isKeywordImportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(IMPORT), node);
        }
        return super.visitImport(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitImportDecl(Swc4jAstImportDecl node) {
        if (!options.isKeywordImportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(IMPORT), node);
        }
        return super.visitImportDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitImportDefaultSpecifier(Swc4jAstImportDefaultSpecifier node) {
        if (!options.isKeywordImportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(IMPORT), node);
        }
        return super.visitImportDefaultSpecifier(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitImportNamedSpecifier(Swc4jAstImportNamedSpecifier node) {
        if (!options.isKeywordImportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(IMPORT), node);
        }
        return super.visitImportNamedSpecifier(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitImportStarAsSpecifier(Swc4jAstImportStarAsSpecifier node) {
        if (!options.isKeywordImportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(IMPORT), node);
        }
        return super.visitImportStarAsSpecifier(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitNamedExport(Swc4jAstNamedExport node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitNamedExport(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitTsExportAssignment(Swc4jAstTsExportAssignment node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitTsExportAssignment(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitTsNamespaceExportDecl(Swc4jAstTsNamespaceExportDecl node) {
        if (!options.isKeywordExportEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(EXPORT), node);
        }
        return super.visitTsNamespaceExportDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitUsingDecl(Swc4jAstUsingDecl node) {
        if (!options.isKeywordAwaitEnabled() && node.isAwait()) {
            raiseError(SanitizerException.keywordNotAllowed(AWAIT), node);
        }
        return super.visitUsingDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitVarDecl(Swc4jAstVarDecl node) {
        if (!options.isKeywordVarEnabled() && node.getKind() == Swc4jAstVarDeclKind.Var) {
            raiseError(SanitizerException.keywordNotAllowed(VAR), node);
        }
        return super.visitVarDecl(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitVarDeclarator(Swc4jAstVarDeclarator node) {
        validateBuiltInObject(options, node);
        return super.visitVarDeclarator(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitWithStmt(Swc4jAstWithStmt node) {
        if (!options.isKeywordWithEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(WITH), node);
        }
        return super.visitWithStmt(node);
    }

    @Override
    public Swc4jAstVisitorResponse visitYieldExpr(Swc4jAstYieldExpr node) {
        if (!options.isKeywordYieldEnabled()) {
            raiseError(SanitizerException.keywordNotAllowed(YIELD), node);
        }
        return super.visitYieldExpr(node);
    }
}
