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

import com.caoccao.swc4j.ast.stmt.Swc4jAstTsTypeAliasDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.memory.ScopedTypeAliasRegistry;

import java.util.List;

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
