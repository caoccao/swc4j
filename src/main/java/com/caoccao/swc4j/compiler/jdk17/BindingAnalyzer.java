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

import com.caoccao.swc4j.ast.clazz.Swc4jAstClass;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.miscs.Swc4jAstCatchClause;
import com.caoccao.swc4j.ast.pat.*;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeAnn;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;

import java.util.*;
import java.util.function.Consumer;

/**
 * Resolves the names in a function to their declarations by the scopes of the source. It finds the
 * variables that a nested function shares with its surroundings and the names that a function takes from
 * its surroundings.
 */
public final class BindingAnalyzer {
    private final List<Binding> allBindings = new ArrayList<>();
    private final Set<ISwc4jAst> earlyDeclarations = Collections.newSetFromMap(new IdentityHashMap<>());
    private final Set<String> freeNames = new LinkedHashSet<>();
    private final Set<ISwc4jAst> sharedDeclarations = Collections.newSetFromMap(new IdentityHashMap<>());

    private BindingAnalyzer() {
    }

    /**
     * Find the names that a function uses without declaring them.
     *
     * @param params the parameters
     * @param body   the body
     * @return the names in the order of their first use
     */
    public static Set<String> findFreeNames(List<? extends ISwc4jAst> params, ISwc4jAst body) {
        BindingAnalyzer analyzer = new BindingAnalyzer();
        analyzer.visitFunction(params, body, null, 0);
        return analyzer.freeNames;
    }

    /**
     * Find the declarations of the variables that a function shares with its nested functions.
     *
     * @param params the parameters
     * @param body   the body
     * @return the declarations
     */
    public static SharedDeclarations findSharedDeclarations(List<? extends ISwc4jAst> params, ISwc4jAst body) {
        BindingAnalyzer analyzer = new BindingAnalyzer();
        analyzer.visitFunction(params, body, null, 0);
        for (Binding binding : analyzer.allBindings) {
            if (binding.isCaptured && (binding.isWritten && !binding.isConstant || binding.isEarly)) {
                analyzer.sharedDeclarations.addAll(binding.declarations);
                if (binding.isEarly || binding.isSelfReference) {
                    analyzer.earlyDeclarations.addAll(binding.declarations);
                }
            }
        }
        return new SharedDeclarations(analyzer.sharedDeclarations, analyzer.earlyDeclarations);
    }

    /**
     * Visit the declarations in a pattern.
     *
     * @param ast      the pattern or the parameter
     * @param consumer the consumer of the identifiers that the pattern declares
     */
    public static void forEachDeclaration(ISwc4jAst ast, Consumer<Swc4jAstBindingIdent> consumer) {
        if (ast instanceof Swc4jAstBindingIdent bindingIdent) {
            consumer.accept(bindingIdent);
        } else if (ast instanceof Swc4jAstAssignPat assignPat) {
            forEachDeclaration(assignPat.getLeft(), consumer);
        } else if (ast instanceof Swc4jAstRestPat restPat) {
            forEachDeclaration(restPat.getArg(), consumer);
        } else if (ast instanceof Swc4jAstArrayPat arrayPat) {
            arrayPat.getElems().forEach(elem -> elem.ifPresent(pat -> forEachDeclaration(pat, consumer)));
        } else if (ast instanceof Swc4jAstObjectPat objectPat) {
            objectPat.getProps().forEach(prop -> forEachDeclaration(prop, consumer));
        } else if (ast instanceof Swc4jAstAssignPatProp assignPatProp) {
            consumer.accept(assignPatProp.getKey());
        } else if (ast instanceof Swc4jAstKeyValuePatProp keyValuePatProp) {
            forEachDeclaration(keyValuePatProp.getValue(), consumer);
        } else if (ast instanceof ISwc4jAstParamOrTsParamProp) {
            ast.getChildNodes().forEach(child -> {
                if (child instanceof ISwc4jAstPat) {
                    forEachDeclaration(child, consumer);
                }
            });
        }
    }

    private static boolean isTypeSyntax(ISwc4jAst ast) {
        return ast instanceof ISwc4jAstTsType || ast instanceof Swc4jAstTsTypeAnn
                || ast instanceof Swc4jAstTsTypeParamInstantiation || ast instanceof Swc4jAstTsTypeParamDecl;
    }

    private void declare(Scope scope, ISwc4jAst pat, boolean isConstant, boolean isInitialized) {
        forEachDeclaration(pat, bindingIdent -> {
            Binding binding = scope.declare(bindingIdent.getId().getSym(), bindingIdent, isConstant);
            binding.isInitialized = isInitialized;
            allBindings.add(binding);
        });
    }

    private void declareStatements(Scope scope, List<? extends ISwc4jAst> stmts) {
        for (ISwc4jAst stmt : stmts) {
            if (stmt instanceof Swc4jAstVarDecl varDecl && varDecl.getKind() != Swc4jAstVarDeclKind.Var) {
                varDecl.getDecls().forEach(
                        decl -> declare(scope, decl.getName(), varDecl.getKind() == Swc4jAstVarDeclKind.Const, false));
            } else if (stmt instanceof Swc4jAstUsingDecl usingDecl) {
                usingDecl.getDecls().forEach(decl -> declare(scope, decl.getName(), true, false));
            } else if (stmt instanceof Swc4jAstClassDecl classDecl) {
                scope.declare(classDecl.getIdent().getSym(), classDecl, true);
            } else if (stmt instanceof Swc4jAstFnDecl fnDecl) {
                scope.declare(fnDecl.getIdent().getSym(), fnDecl, true);
            }
        }
    }

    /**
     * Declare the variables of var statements, which belong to the function.
     */
    private void declareVars(Scope scope, ISwc4jAst ast) {
        if (ast instanceof Swc4jAstArrowExpr || ast instanceof Swc4jAstFunction || ast instanceof Swc4jAstClass
                || isTypeSyntax(ast)) {
            return;
        }
        if (ast instanceof Swc4jAstVarDecl varDecl && varDecl.getKind() == Swc4jAstVarDeclKind.Var) {
            varDecl.getDecls().forEach(decl -> {
                declare(scope, decl.getName(), false, true);
                forEachDeclaration(decl.getName(), bindingIdent ->
                        scope.bindings.get(bindingIdent.getId().getSym()).isVar = true);
            });
        }
        ast.getChildNodes().forEach(child -> declareVars(scope, child));
    }

    private void use(Scope scope, String name, boolean isWrite) {
        for (Scope current = scope; current != null; current = current.parent) {
            Binding binding = current.bindings.get(name);
            if (binding != null) {
                boolean isCapture = scope.depth > current.depth;
                binding.isCaptured |= isCapture;
                binding.isWritten |= isWrite;
                binding.isEarly |= isCapture && !binding.isInitialized;
                binding.isSelfReference |= isCapture && binding.isInitializing;
                return;
            }
        }
        freeNames.add(name);
    }

    private void visit(ISwc4jAst ast, Scope scope) {
        if (ast == null || isTypeSyntax(ast)) {
            return;
        }
        if (ast instanceof Swc4jAstIdent ident) {
            use(scope, ident.getSym(), false);
        } else if (ast instanceof Swc4jAstArrowExpr arrowExpr) {
            visitFunction(arrowExpr.getParams(), arrowExpr.getBody(), scope, scope.depth + 1);
        } else if (ast instanceof Swc4jAstFnExpr fnExpr) {
            Scope nameScope = new Scope(scope, scope.depth);
            fnExpr.getIdent().ifPresent(ident -> nameScope.declare(ident.getSym(), ident, true));
            visit(fnExpr.getFunction(), nameScope);
        } else if (ast instanceof Swc4jAstFnDecl fnDecl) {
            visit(fnDecl.getFunction(), scope);
        } else if (ast instanceof Swc4jAstFunction function) {
            visitFunction(function.getParams(), function.getBody().orElse(null), scope, scope.depth + 1);
        } else if (ast instanceof Swc4jAstClassDecl classDecl) {
            visit(classDecl.getClazz(), scope);
        } else if (ast instanceof Swc4jAstClassExpr classExpr) {
            Scope nameScope = new Scope(scope, scope.depth);
            classExpr.getIdent().ifPresent(ident -> nameScope.declare(ident.getSym(), ident, true));
            visit(classExpr.getClazz(), nameScope);
        } else if (ast instanceof Swc4jAstClass clazz) {
            Scope classScope = new Scope(scope, scope.depth + 1);
            clazz.getChildNodes().forEach(child -> visit(child, classScope));
        } else if (ast instanceof Swc4jAstBlockStmt blockStmt) {
            visitBlock(blockStmt.getStmts(), new Scope(scope, scope.depth));
        } else if (ast instanceof Swc4jAstSwitchStmt switchStmt) {
            visit(switchStmt.getDiscriminant(), scope);
            Scope caseScope = new Scope(scope, scope.depth);
            switchStmt.getCases().forEach(switchCase -> declareStatements(caseScope, switchCase.getCons()));
            switchStmt.getCases().forEach(switchCase ->
                    switchCase.getChildNodes().forEach(child -> visit(child, caseScope)));
        } else if (ast instanceof Swc4jAstForStmt || ast instanceof Swc4jAstForInStmt || ast instanceof Swc4jAstForOfStmt) {
            visitLoop(ast, new Scope(scope, scope.depth));
        } else if (ast instanceof Swc4jAstCatchClause catchClause) {
            Scope catchScope = new Scope(scope, scope.depth);
            catchClause.getParam().ifPresent(param -> {
                declare(catchScope, param, false, true);
                visitPatternValues(param, catchScope);
            });
            visit(catchClause.getBody(), catchScope);
        } else if (ast instanceof Swc4jAstLabeledStmt labeledStmt) {
            visit(labeledStmt.getBody(), scope);
        } else if (ast instanceof Swc4jAstBreakStmt || ast instanceof Swc4jAstContinueStmt) {
            return; // The label is no variable
        } else if (ast instanceof Swc4jAstVarDeclarator varDeclarator) {
            visitDeclarator(varDeclarator, scope);
        } else if (ast instanceof Swc4jAstAssignExpr assignExpr) {
            visitTarget(assignExpr.getLeft(), scope);
            visit(assignExpr.getRight(), scope);
        } else if (ast instanceof Swc4jAstUpdateExpr updateExpr) {
            visitTarget(updateExpr.getArg(), scope);
        } else {
            ast.getChildNodes().forEach(child -> visit(child, scope));
        }
    }

    private void visitBlock(List<? extends ISwc4jAst> stmts, Scope scope) {
        declareStatements(scope, stmts);
        stmts.forEach(stmt -> visit(stmt, scope));
    }

    private void visitDeclarator(Swc4jAstVarDeclarator varDeclarator, Scope scope) {
        List<Binding> bindings = new ArrayList<>();
        forEachDeclaration(varDeclarator.getName(), bindingIdent -> {
            Binding binding = scope.bindings.get(bindingIdent.getId().getSym());
            if (binding != null) {
                bindings.add(binding);
            }
        });
        visitPatternValues(varDeclarator.getName(), scope);
        if (varDeclarator.getInit().isPresent()) {
            ISwc4jAstExpr init = varDeclarator.getInit().get();
            // A function that is the value of the variable finds itself without the variable
            boolean isFunction = AstUtils.stripParentheses(init) instanceof Swc4jAstArrowExpr;
            bindings.forEach(binding -> {
                binding.isInitializing = isFunction;
                binding.isInitialized |= isFunction;
            });
            visit(init, scope);
            bindings.forEach(binding -> {
                binding.isInitializing = false;
                // The variable of a var declaration exists already, so its initialization is an assignment
                binding.isWritten |= binding.isVar && binding.isCaptured && !isFunction;
            });
        }
        bindings.forEach(binding -> binding.isInitialized = true);
    }

    private void visitFunction(List<? extends ISwc4jAst> params, ISwc4jAst body, Scope parent, int depth) {
        Scope scope = new Scope(parent, depth);
        params.forEach(param -> declare(scope, param, false, true));
        params.forEach(param -> visitPatternValues(param, scope));
        if (body instanceof Swc4jAstFunctionBody functionBody) {
            declareVars(scope, functionBody);
            visitBlock(functionBody.getStmts(), scope);
        } else {
            visit(body, scope);
        }
    }

    private void visitLoop(ISwc4jAst loop, Scope scope) {
        ISwc4jAst head = loop instanceof Swc4jAstForInStmt forInStmt ? forInStmt.getLeft()
                : loop instanceof Swc4jAstForOfStmt forOfStmt ? forOfStmt.getLeft() : null;
        if (loop instanceof Swc4jAstForStmt forStmt) {
            forStmt.getInit().ifPresent(init -> declareStatements(scope, List.of(init)));
        } else {
            declareStatements(scope, List.of(head));
            scope.bindings.values().forEach(binding -> binding.isInitialized = true);
        }
        List<ISwc4jAst> children = new ArrayList<>(loop.getChildNodes());
        if (loop instanceof Swc4jAstForStmt forStmt) {
            // The variables are initialized before the body uses them
            forStmt.getInit().ifPresent(init -> {
                children.remove(init);
                children.add(0, init);
            });
        }
        for (ISwc4jAst child : children) {
            if (child == head && !(head instanceof Swc4jAstVarDecl)) {
                visitTarget(head, scope);
            } else {
                visit(child, scope);
            }
        }
    }

    /**
     * Visit the default values and the computed keys in a pattern.
     */
    private void visitPatternValues(ISwc4jAst ast, Scope scope) {
        if (ast instanceof Swc4jAstBindingIdent || isTypeSyntax(ast)) {
            return;
        }
        if (ast instanceof ISwc4jAstPat || ast instanceof ISwc4jAstObjectPatProp || ast instanceof ISwc4jAstParamOrTsParamProp) {
            ast.getChildNodes().forEach(child -> visitPatternValues(child, scope));
        } else {
            visit(ast, scope);
        }
    }

    private void visitTarget(ISwc4jAst target, Scope scope) {
        if (target instanceof Swc4jAstIdent ident) {
            use(scope, ident.getSym(), true);
        } else if (target instanceof Swc4jAstParenExpr parenExpr) {
            visitTarget(parenExpr.getExpr(), scope);
        } else if (target instanceof ISwc4jAstPat pat) {
            forEachDeclaration(pat, bindingIdent -> use(scope, bindingIdent.getId().getSym(), true));
            visitPatternValues(pat, scope);
        } else {
            visit(target, scope);
        }
    }

    private static final class Binding {
        private final List<ISwc4jAst> declarations = new ArrayList<>();
        private boolean isCaptured;
        private boolean isConstant;
        /**
         * True if a nested function captures the variable before its declaration is executed.
         */
        private boolean isEarly;
        private boolean isInitialized;
        /**
         * True while the function that is the value of the variable is visited.
         */
        private boolean isInitializing;
        private boolean isSelfReference;
        private boolean isVar;
        private boolean isWritten;
    }

    private static final class Scope {
        private final Map<String, Binding> bindings = new HashMap<>();
        /**
         * The number of functions around the scope.
         */
        private final int depth;
        private final Scope parent;

        private Scope(Scope parent, int depth) {
            this.parent = parent;
            this.depth = depth;
        }

        private Binding declare(String name, ISwc4jAst declaration, boolean isConstant) {
            Binding binding = bindings.computeIfAbsent(name, key -> new Binding());
            binding.declarations.add(declaration);
            binding.isConstant = isConstant;
            binding.isInitialized = true;
            return binding;
        }
    }

    /**
     * The declarations of the variables that a function shares with its nested functions.
     *
     * @param declarations      the variables that a nested function uses and that change after it captured them
     * @param earlyDeclarations those of them that are captured before their declaration is executed
     */
    public record SharedDeclarations(Set<ISwc4jAst> declarations, Set<ISwc4jAst> earlyDeclarations) {
    }
}
