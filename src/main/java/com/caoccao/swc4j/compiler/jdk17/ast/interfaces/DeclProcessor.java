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


package com.caoccao.swc4j.compiler.jdk17.ast.interfaces;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstDecl;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Processes the declarations of a program that become a class of their own (classes, interfaces and enums).
 */
public final class DeclProcessor extends BaseAstProcessor<ISwc4jAstDecl> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public DeclProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(CodeBuilder code, ClassWriter classWriter, ISwc4jAstDecl decl, ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        if (decl instanceof Swc4jAstClassDecl classDecl) {
            compiler.getClassProcessor().generate(code, classWriter, classDecl, returnTypeInfo);
        } else if (decl instanceof Swc4jAstTsEnumDecl tsEnumDecl) {
            compiler.getTsEnumDeclProcessor().generate(code, classWriter, tsEnumDecl, returnTypeInfo);
        } else if (decl instanceof Swc4jAstTsInterfaceDecl tsInterfaceDecl) {
            compiler.getTsInterfaceDeclProcessor().generate(code, classWriter, tsInterfaceDecl, returnTypeInfo);
        } else if (!(decl instanceof Swc4jAstFnDecl) && !(decl instanceof Swc4jAstVarDecl)
                && !(decl instanceof Swc4jAstTsTypeAliasDecl)) {
            // Functions and variables are members of a class per namespace, and a type alias has no code
            throw new Swc4jByteCodeCompilerException(getSourceCode(), decl,
                    "Unsupported top-level declaration: " + decl.getType().name());
        }
    }
}
