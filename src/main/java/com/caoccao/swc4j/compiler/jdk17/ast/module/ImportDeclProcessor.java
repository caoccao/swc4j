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


package com.caoccao.swc4j.compiler.jdk17.ast.module;

import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstImportSpecifier;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstModuleExportName;
import com.caoccao.swc4j.ast.module.Swc4jAstImportDecl;
import com.caoccao.swc4j.ast.module.Swc4jAstImportNamedSpecifier;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Processes import declarations and registers the Java classes that they name.
 */
public final class ImportDeclProcessor {
    private final ByteCodeCompiler compiler;

    /**
     * Constructs an ImportDeclProcessor.
     *
     * @param compiler the bytecode compiler
     */
    public ImportDeclProcessor(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private String getImportedName(Swc4jAstImportNamedSpecifier importNamedSpecifier) {
        ISwc4jAstModuleExportName importedName = importNamedSpecifier.getImported().orElse(importNamedSpecifier.getLocal());
        return importedName instanceof Swc4jAstStr str ? str.getValue() : ((Swc4jAstIdent) importedName).getSym();
    }

    private void processImportDecl(Swc4jAstImportDecl importDecl) throws Swc4jByteCodeCompilerException {
        String packageName = importDecl.getSrc().getValue();
        if (importDecl.getSpecifiers().isEmpty() && !importDecl.isTypeOnly()) {
            throw getException(importDecl, "An import needs the names of the Java classes, e.g. "
                    + "import { ArrayList } from \"java.util\"");
        }
        for (ISwc4jAstImportSpecifier specifier : importDecl.getSpecifiers()) {
            if (!(specifier instanceof Swc4jAstImportNamedSpecifier importNamedSpecifier)) {
                throw getException(specifier, "Default imports and namespace imports are not supported. "
                        + "Use a named import, e.g. import { ArrayList } from \"java.util\"");
            }
            String qualifiedName = packageName + "." + getImportedName(importNamedSpecifier);
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveNestedOrNull(qualifiedName);
            if (clazz == null) {
                throw getException(importNamedSpecifier, "The imported class " + qualifiedName + " cannot be found");
            }
            JavaTypeInfo typeInfo = new JavaTypeInfo(
                    importNamedSpecifier.getLocal().getSym(),
                    packageName,
                    clazz.getName().replace('.', '/'),
                    clazz.isInterface() ? JavaType.INTERFACE : JavaType.CLASS);
            typeInfo.setImported(true);
            compiler.getMemory().getScopedJavaTypeRegistry().registerClass(typeInfo.getAlias(), typeInfo);
        }
    }

    /**
     * Processes import declarations from module items.
     *
     * @param moduleItems the list of module items to process
     * @throws Swc4jByteCodeCompilerException if an import cannot be resolved
     */
    public void processImports(List<? extends ISwc4jAst> moduleItems) throws Swc4jByteCodeCompilerException {
        for (ISwc4jAst item : moduleItems) {
            if (item instanceof Swc4jAstImportDecl importDecl) {
                processImportDecl(importDecl);
            }
        }
    }
}
