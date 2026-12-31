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
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsEntityName;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsTypeElement;
import com.caoccao.swc4j.ast.stmt.Swc4jAstClassDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsTypeAliasDecl;
import com.caoccao.swc4j.ast.ts.*;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.memory.ScopedTypeAliasRegistry;

import java.util.*;

/**
 * Registers the type aliases of the program. They are resolved when they are used, so their order does not matter.
 */
public final class TypeAliasCollector {
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new Type alias collector.
     *
     * @param compiler the compiler
     */
    public TypeAliasCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Give an alias a JVM interface when a parent list or several signatures need one.
     * Other aliases keep their normal structural representation.
     *
     * @param declarations the declarations, updated before type registration
     */
    public void materializeInterfaces(List<DeclarationCollector.Declaration> declarations) {
        Map<String, Integer> aliases = new HashMap<>();
        Set<String> names = new HashSet<>();
        Queue<String> pending = new ArrayDeque<>();
        for (int i = 0; i < declarations.size(); i++) {
            var declaration = declarations.get(i);
            if (declaration.decl() instanceof Swc4jAstTsTypeAliasDecl alias) {
                String name = declaration.getQualifiedName(alias.getId().getSym());
                aliases.put(name, i);
                names.add(name);
                Set<String> methods = new HashSet<>();
                for (var part : parts(alias.getTypeAnn())) {
                    if (part instanceof Swc4jAstTsTypeLit literal) {
                        for (var member : literal.getMembers()) {
                            if (member instanceof Swc4jAstTsMethodSignature method) {
                                String key = method.getKey() instanceof Swc4jAstIdent id ? id.getSym()
                                        : method.getKey() instanceof Swc4jAstStr text ? text.getValue() : null;
                                if (key != null && !methods.add(key)) {
                                    pending.add(name);
                                }
                            }
                        }
                    }
                }
            } else if (declaration.decl() instanceof Swc4jAstClassDecl clazz) {
                names.add(declaration.getQualifiedName(clazz.getIdent().getSym()));
            } else if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl iface) {
                names.add(declaration.getQualifiedName(iface.getId().getSym()));
            }
        }
        for (var declaration : declarations) {
            for (var expression : declaration.decl().find(Swc4jAstClassExpr.class)) {
                addParents(declaration, expression.getClazz().getImplements(), names, pending);
            }
            if (declaration.decl() instanceof Swc4jAstClassDecl clazz) {
                addParents(declaration, clazz.getClazz().getImplements(), names, pending);
            } else if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl iface) {
                addParents(declaration, iface.getExtends(), names, pending);
            }
        }
        while (!pending.isEmpty()) {
            Integer index = aliases.remove(pending.remove());
            if (index == null) {
                continue;
            }
            var declaration = declarations.get(index);
            var alias = (Swc4jAstTsTypeAliasDecl) declaration.decl();
            var parts = parts(alias.getTypeAnn());
            if (parts.stream().anyMatch(part -> !(part instanceof Swc4jAstTsTypeLit || part instanceof Swc4jAstTsTypeRef))) {
                continue;
            }
            List<ISwc4jAstTsTypeElement> members = new ArrayList<>();
            List<Swc4jAstTsExprWithTypeArgs> parents = new ArrayList<>();
            for (var part : parts) {
                if (part instanceof Swc4jAstTsTypeLit literal) {
                    members.addAll(literal.getMembers());
                } else if (part instanceof Swc4jAstTsTypeRef ref) {
                    parents.add(new Swc4jAstTsExprWithTypeArgs(asExpression(ref.getTypeName()),
                            ref.getTypeParams().orElse(null), ref.getSpan()));
                }
            }
            addParents(declaration, parents, names, pending);
            var iface = new Swc4jAstTsInterfaceDecl(alias.getId(), false, alias.getTypeParams().orElse(null),
                    parents, new Swc4jAstTsInterfaceBody(members, alias.getSpan()), alias.getSpan());
            declarations.set(index, new DeclarationCollector.Declaration(
                    iface, declaration.packageName(), declaration.isExported()));
        }
    }

    private List<ISwc4jAstTsType> parts(ISwc4jAstTsType type) {
        if (type instanceof Swc4jAstTsParenthesizedType paren) {
            return parts(paren.getTypeAnn());
        }
        if (type instanceof Swc4jAstTsIntersectionType intersection) {
            return intersection.getTypes().stream().flatMap(part -> parts(part).stream()).toList();
        }
        return List.of(type);
    }

    private void addParents(DeclarationCollector.Declaration declaration, List<Swc4jAstTsExprWithTypeArgs> parents,
                            Set<String> names, Queue<String> pending) {
        for (var parent : parents) {
            String name = AstUtils.extractQualifiedName(parent.getExpr());
            String namespace = declaration.packageName();
            while (name != null) {
                String fullName = namespace.isEmpty() ? name : namespace + "." + name;
                if (names.contains(fullName)) {
                    pending.add(fullName);
                    break;
                }
                if (namespace.isEmpty()) {
                    break;
                }
                namespace = namespace.substring(0, Math.max(0, namespace.lastIndexOf('.')));
            }
        }
    }

    private ISwc4jAstExpr asExpression(ISwc4jAstTsEntityName name) {
        if (name instanceof Swc4jAstIdent id) {
            return id;
        }
        var qualified = (Swc4jAstTsQualifiedName) name;
        return new Swc4jAstMemberExpr(asExpression(qualified.getLeft()), qualified.getRight(), qualified.getSpan());
    }

    /**
     * Collect the type aliases of the program.
     *
     * @param declarations the declarations
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) {
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstTsTypeAliasDecl typeAliasDecl) {
                String name = typeAliasDecl.getId().getSym();
                compiler.getMemory().getScopedTypeAliasRegistry().registerTypeAlias(
                        declaration.getQualifiedName(name),
                        new ScopedTypeAliasRegistry.TypeAlias(name, typeAliasDecl.getTypeAnn(),
                                typeAliasDecl.getTypeParams().orElse(null),
                                declaration.packageName(), declaration.isExported()));
            }
        }
    }
}
