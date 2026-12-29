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

package com.caoccao.swc4j.compiler;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstDecl;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstProgram;
import com.caoccao.swc4j.ast.program.Swc4jAstModule;
import com.caoccao.swc4j.ast.program.Swc4jAstScript;
import com.caoccao.swc4j.ast.stmt.Swc4jAstClassDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstFnDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsEnumDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.compiler.jdk17.DeclarationCollector;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * JDK 17+ implementation of the bytecode compiler.
 */
public final class ByteCodeCompiler17 extends ByteCodeCompiler {
    /**
     * Instantiates a new Byte code compiler 17.
     *
     * @param options the options
     */
    ByteCodeCompiler17(ByteCodeCompilerOptions options) {
        super(options);
    }

    /**
     * Collect the types and the signatures of the whole program before any code is generated, so that the order of
     * the declarations does not matter.
     */
    private void collect(List<? extends ISwc4jAst> nodes, String packagePrefix) throws Swc4jByteCodeCompilerException {
        importDeclProcessor.processImports(nodes);
        List<DeclarationCollector.Declaration> declarations = DeclarationCollector.collect(nodes, packagePrefix);
        registerTypes(declarations);
        typeAliasCollector.collect(declarations);
        functionDeclarationProcessor.collect(declarations);
        tsInterfaceCollector.collect(declarations);
        classCollector.collect(declarations);
    }

    @Override
    void compileProgram(String code, ISwc4jAstProgram<?> program) throws Swc4jByteCodeCompilerException {
        // Initialize package scope with package prefix if present
        String packagePrefix = options.packagePrefix();
        if (packagePrefix != null && !packagePrefix.isEmpty()) {
            memory.getScopedPackage().enterScope(packagePrefix);
        }
        // Enter a new scope for this file
        memory.enterScope();
        // Store source code for error reporting (after entering the scope so that the
        // source code is visible to the scope in which the compilation happens)
        memory.getScopedSourceCode().setSourceCode(code);
        try {
            if (program instanceof Swc4jAstModule module) {
                collect(module.getBody(), packagePrefix);
                moduleItemProcessor.generate(null, null, module.getBody(), null);
                functionDeclarationProcessor.generate(null, null, (Swc4jAstFnDecl) null, null);
            } else if (program instanceof Swc4jAstScript script) {
                collect(script.getBody(), packagePrefix);
                stmtProcessor.generate(null, null, script.getBody(), null);
                functionDeclarationProcessor.generate(null, null, (Swc4jAstFnDecl) null, null);
            }
        } finally {
            // Always exit the scope, even if an exception occurs
            memory.exitScope();
            // Exit package prefix scope if it was entered
            if (packagePrefix != null && !packagePrefix.isEmpty()) {
                memory.getScopedPackage().exitScope();
            }
        }
    }

    private void registerTypes(List<DeclarationCollector.Declaration> declarations) throws Swc4jByteCodeCompilerException {
        Map<String, ISwc4jAstDecl> decls = new HashMap<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            ISwc4jAstDecl decl = declaration.decl();
            String name;
            if (decl instanceof Swc4jAstClassDecl classDecl) {
                name = classDecl.getIdent().getSym();
                classCollector.registerType(declaration, name, JavaType.CLASS);
            } else if (decl instanceof Swc4jAstTsInterfaceDecl tsInterfaceDecl && !tsInterfaceDecl.isDeclare()) {
                name = tsInterfaceDecl.getId().getSym();
                classCollector.registerType(declaration, name, JavaType.INTERFACE);
            } else if (decl instanceof Swc4jAstTsEnumDecl tsEnumDecl && !tsEnumDecl.isDeclare()) {
                name = tsEnumDecl.getId().getSym();
                enumCollector.collect(declaration, tsEnumDecl);
            } else {
                continue;
            }
            String qualifiedName = declaration.getQualifiedName(name);
            ISwc4jAstDecl otherDecl = decls.put(qualifiedName, decl);
            if (otherDecl != null) {
                // Both declarations would become the same class file
                throw new Swc4jByteCodeCompilerException(memory.getScopedSourceCode().getSourceCode(), decl,
                        "Duplicate declaration of " + qualifiedName + ", which is declared at line "
                                + otherDecl.getSpan().getLine() + " already");
            }
        }
    }
}
