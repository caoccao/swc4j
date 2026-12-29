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

package com.caoccao.swc4j.compiler.jdk17.ast.stmt;

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.stmt.Swc4jAstFnDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.DeclarationCollector;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.ScopedStandaloneFunctionRegistry;
import com.caoccao.swc4j.compiler.memory.ScopedTemplateCacheRegistry;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.List;

/**
 * Collects standalone function declarations and determines the dummy class name for each package.
 * <p>
 * Standalone functions (not inside a class) are compiled into a dummy class named `$`.
 * If `$` already exists as a class name, `$1`, `$2`, etc. are tried until an available name is found.
 * <p>
 * This collector is stateless - all state is stored in the scoped registry in memory.
 */
public final class FunctionDeclarationProcessor extends BaseAstProcessor<Swc4jAstFnDecl> {
    /**
     * Constructs a new FunctionDeclarationProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public FunctionDeclarationProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static String getInternalName(String packageName, String className) {
        return packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
    }

    /**
     * Collect the standalone functions of a program. The functions of a package become the static methods of a
     * class, whose name does not clash with a declared class.
     *
     * @param declarations the declarations
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) {
        ScopedStandaloneFunctionRegistry registry = getRegistry();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstFnDecl fnDecl && fnDecl.getFunction().getBody().isPresent()) {
                registry.addFunction(declaration.packageName(), fnDecl);
            }
        }
        var javaTypeRegistry = compiler.getMemory().getScopedJavaTypeRegistry();
        for (String packageName : registry.getPackagesWithFunctions()) {
            String className = "$";
            for (int i = 1; javaTypeRegistry.resolveByInternalName(getInternalName(packageName, className)) != null; i++) {
                className = "$" + i;
            }
            registry.setDummyClassName(packageName, className);
            JavaTypeInfo typeInfo = new JavaTypeInfo(className, packageName, getInternalName(packageName, className));
            typeInfo.setDeclaredInTypeScript(true);
            javaTypeRegistry.registerClass(typeInfo.getInternalName().replace('/', '.'), typeInfo);
        }
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstFnDecl fnDecl,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ScopedStandaloneFunctionRegistry registry = getRegistry();
        for (String packageName : registry.getPackagesWithFunctions()) {
            generateClass(packageName, registry.getDummyClassName(packageName), registry.getFunctions(packageName));
        }
    }

    private void generateClass(String packageName, String className, List<Swc4jAstFnDecl> fnDecls)
            throws Swc4jByteCodeCompilerException {
        String internalName = getInternalName(packageName, className);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        ScopedTemplateCacheRegistry templateCacheRegistry = compiler.getMemory().getScopedTemplateCacheRegistry();
        ClassWriter classWriter = new ClassWriter(internalName, ConstantJavaType.JAVA_LANG_OBJECT);
        compiler.getMemory().getScopedPackage().enterPackage(packageName);
        context.pushClass(internalName);
        templateCacheRegistry.enterScope();
        try {
            generateDefaultConstructor(classWriter);
            for (Swc4jAstFnDecl fnDecl : fnDecls) {
                String name = fnDecl.getIdent().getSym();
                List<Swc4jAstFunction> functions = fnDecls.stream()
                        .filter(otherFnDecl -> name.equals(otherFnDecl.getIdent().getSym()))
                        .map(Swc4jAstFnDecl::getFunction).toList();
                MethodGenerationUtils.generateFunction(compiler, classWriter, fnDecl.getFunction(),
                        MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC, name, functions, fnDecl);
            }
            if (!templateCacheRegistry.getCurrentCaches().isEmpty()) {
                compiler.getClassProcessor().generateTemplateCaches(classWriter, fnDecls.get(0), null);
            }
            compiler.getMemory().getByteCodeMap().put(internalName.replace('/', '.'), classWriter.toByteArray());
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), fnDecls.get(0),
                    "Failed to generate bytecode for standalone functions in "
                            + internalName.replace('/', '.') + ": " + e.getMessage(), e);
        } finally {
            templateCacheRegistry.exitScope();
            context.popClass();
            compiler.getMemory().getScopedPackage().exitScope();
        }
    }

    private void generateDefaultConstructor(ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.invokespecial(classWriter.getConstantPool().addMethodRef(ConstantJavaType.JAVA_LANG_OBJECT,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        code.returnVoid();
        MethodGenerationUtils.addMethod(compiler, classWriter, code, MethodGenerationUtils.ACC_PUBLIC,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V, null, null);
    }

    private ScopedStandaloneFunctionRegistry getRegistry() {
        return compiler.getMemory().getScopedStandaloneFunctionRegistry();
    }
}
