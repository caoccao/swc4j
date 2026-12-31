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
import com.caoccao.swc4j.ast.stmt.Swc4jAstClassDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstFnDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsEnumDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.compiler.jdk17.DeclarationCollector;
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.memory.InferredTypeRegistry;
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
    private List<DeclarationCollector.Declaration> collect(List<? extends ISwc4jAst> nodes)
            throws Swc4jByteCodeCompilerException {
        importDeclProcessor.processImports(nodes);
        List<DeclarationCollector.Declaration> declarations = DeclarationCollector.collect(
                memory.getScopedSourceCode().getSourceCode(), nodes, options.packagePrefix());
        typeAliasCollector.materializeInterfaces(declarations);
        registerTypes(declarations);
        typeAliasCollector.collect(declarations);
        functionDeclarationProcessor.collect(declarations);
        classCollector.collect(declarations);
        return declarations;
    }

    private void compileOnce(String code, ISwc4jAstProgram<?> program) throws Swc4jByteCodeCompilerException {
        memory.resetCompilationContexts();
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
            for (DeclarationCollector.Declaration declaration : collect(program.getBody())) {
                memory.getScopedPackage().enterPackage(declaration.packageName());
                try {
                    declProcessor.generate(null, null, declaration.decl(), null);
                } finally {
                    memory.getScopedPackage().exitScope();
                }
            }
            functionDeclarationProcessor.generate(null, null, (Swc4jAstFnDecl) null, null);
        } finally {
            // Always exit the scope, even if an exception occurs
            memory.exitScope();
            // Exit package prefix scope if it was entered
            if (packagePrefix != null && !packagePrefix.isEmpty()) {
                memory.getScopedPackage().exitScope();
            }
        }
    }

    @Override
    void compileProgram(String code, ISwc4jAstProgram<?> program) throws Swc4jByteCodeCompilerException {
        InferredTypeRegistry inferredTypes = memory.getInferredTypes();
        inferredTypes.clear();
        boolean isCompleted = false;
        while (!isCompleted) {
            ByteCodeCompilerMemory.Checkpoint checkpoint = memory.createCheckpoint();
            inferredTypes.start();
            try {
                compileOnce(code, program);
                isCompleted = !inferredTypes.isChanged();
            } catch (PendingTypeException e) {
                throw new Swc4jByteCodeCompilerException(code, program, e.getMessage() + ". Add a type annotation");
            } catch (Swc4jByteCodeCompilerException e) {
                // The error can come from a variable whose type is too narrow
                if (!inferredTypes.isChanged()) {
                    throw e;
                }
            } finally {
                if (!isCompleted) {
                    memory.restore(checkpoint);
                }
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
                var type = classCollector.registerType(declaration, name, JavaType.CLASS);
                classDecl.getClazz().getTypeParams().ifPresent(params -> type.getTypeParams().addAll(params.getParams()));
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
