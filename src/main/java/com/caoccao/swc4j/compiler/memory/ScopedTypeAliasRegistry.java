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


package com.caoccao.swc4j.compiler.memory;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamDecl;

import java.util.HashMap;
import java.util.Map;
import java.util.Stack;

/**
 * Manages type aliases in a scoped manner.
 * Each scope represents a file being compiled, preventing type alias leakage between files.
 * <p>
 * There are two kinds of aliases: the names of Java types in the compiler options, and the declarations
 * {@code type A = ...} of the program, which are resolved when they are used.
 */
public final class ScopedTypeAliasRegistry {
    /**
     * The aliases of the compiler options.
     */
    private final Map<String, String> globalAliases;
    private final Stack<Map<String, TypeAlias>> scopeStack;

    /**
     * Instantiates a new Scoped type alias registry.
     */
    public ScopedTypeAliasRegistry() {
        globalAliases = new HashMap<>();
        scopeStack = new Stack<>();
        scopeStack.push(new HashMap<>());
    }

    /**
     * Clears all scopes and the aliases of the compiler options.
     */
    public void clear() {
        scopeStack.clear();
        scopeStack.push(new HashMap<>());
        globalAliases.clear();
    }

    /**
     * Enters a new scope (typically for a new file).
     */
    public void enterScope() {
        scopeStack.push(new HashMap<>());
    }

    /**
     * Exits the current scope (typically after finishing a file).
     * The global scope is never removed.
     */
    public void exitScope() {
        if (scopeStack.size() > 1) {
            scopeStack.pop();
        }
    }

    /**
     * Gets the aliases of the compiler options.
     *
     * @return the map from the name to the Java type
     */
    public Map<String, String> getGlobalAliases() {
        return globalAliases;
    }

    /**
     * Gets the current scope depth.
     *
     * @return the number of scopes (1 = global only)
     */
    public int getScopeDepth() {
        return scopeStack.size();
    }

    /**
     * Get a declared alias, searching from innermost to outermost scope.
     *
     * @param qualifiedName the qualified name of the alias
     * @return the alias or null if there is none
     */
    public TypeAlias getTypeAlias(String qualifiedName) {
        for (int i = scopeStack.size() - 1; i >= 0; i--) {
            TypeAlias typeAlias = scopeStack.get(i).get(qualifiedName);
            if (typeAlias != null) {
                return typeAlias;
            }
        }
        return null;
    }

    /**
     * Registers a declared alias in the current scope.
     *
     * @param qualifiedName the qualified name of the alias
     * @param typeAlias     the alias
     */
    public void registerTypeAlias(String qualifiedName, TypeAlias typeAlias) {
        scopeStack.peek().put(qualifiedName, typeAlias);
    }

    /**
     * A declaration {@code type A = ...}.
     *
     * @param name          the name of the alias
     * @param type          the type that it stands for
     * @param typeParamDecl the type parameters or null
     * @param packageName   the namespace of the declaration, where the names in the type are looked up
     * @param isExported    true if other namespaces can use the alias
     */
    public record TypeAlias(
            String name,
            ISwc4jAstTsType type,
            Swc4jAstTsTypeParamDecl typeParamDecl,
            String packageName,
            boolean isExported) {
    }
}
