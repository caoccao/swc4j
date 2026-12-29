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
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.stmt.Swc4jAstFnDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDeclarator;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.DeclarationCollector;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LineNumberUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.MethodGenerationUtils;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Processes the functions and the variables that are declared outside of classes. Each namespace gets one class for
 * them, with a static method for each function and a static field for each variable. The variables are initialized in
 * source order when the program uses the class for the first time.
 */
public final class FunctionDeclarationProcessor extends BaseAstProcessor<Swc4jAstFnDecl> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public FunctionDeclarationProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static String getInternalName(String packageName, String className) {
        return packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
    }

    private static String getName(Swc4jAstVarDeclarator declarator) {
        return ((Swc4jAstBindingIdent) declarator.getName()).getId().getSym();
    }

    /**
     * Collects the functions and the variables, and creates the class that has them in each namespace.
     *
     * @param declarations the declarations of the program, whose types are registered
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) {
        ScopedStandaloneFunctionRegistry registry = getRegistry();
        for (DeclarationCollector.Declaration declaration : declarations) {
            // A function without a body is an overload signature or a declaration
            if (declaration.decl() instanceof Swc4jAstFnDecl fnDecl && fnDecl.getFunction().getBody().isPresent()) {
                registry.addFunction(declaration.packageName(), fnDecl);
            } else if (declaration.decl() instanceof Swc4jAstVarDecl varDecl && !varDecl.isDeclare()) {
                registry.addVariable(declaration.packageName(), varDecl);
            }
        }
        var javaTypeRegistry = compiler.getMemory().getScopedJavaTypeRegistry();
        Map<String, Set<String>> hiddenNames = new HashMap<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            Set<String> names = hiddenNames.computeIfAbsent(declaration.packageName(), key -> new HashSet<>());
            if (!declaration.isExported() && declaration.decl() instanceof Swc4jAstFnDecl fnDecl) {
                names.add(fnDecl.getIdent().getSym());
            } else if (!declaration.isExported() && declaration.decl() instanceof Swc4jAstVarDecl varDecl) {
                varDecl.getDecls().forEach(declarator -> names.add(getName(declarator)));
            }
        }
        for (String packageName : registry.getPackages()) {
            String className = "$";
            for (int i = 1; javaTypeRegistry.resolveByInternalName(getInternalName(packageName, className)) != null; i++) {
                className = "$" + i;
            }
            registry.setDummyClassName(packageName, className);
            JavaTypeInfo typeInfo = new JavaTypeInfo(className, packageName, getInternalName(packageName, className));
            typeInfo.setDeclaredInTypeScript(true);
            hiddenNames.getOrDefault(packageName, Set.of()).forEach(typeInfo::addHiddenName);
            javaTypeRegistry.registerClass(typeInfo.getInternalName().replace('/', '.'), typeInfo);
            for (Swc4jAstVarDecl varDecl : registry.getVariables(packageName)) {
                for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
                    // The name is known, but its type is collected later
                    typeInfo.addField(getName(declarator), new FieldInfo(getName(declarator), null, true));
                }
            }
        }
    }

    /**
     * Generates the classes of all functions and variables.
     *
     * @param code           not used
     * @param classWriter    not used
     * @param fnDecl         not used
     * @param returnTypeInfo not used
     * @throws Swc4jByteCodeCompilerException if a function or a variable cannot be generated
     */
    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstFnDecl fnDecl,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ScopedStandaloneFunctionRegistry registry = getRegistry();
        for (String packageName : registry.getPackages()) {
            generateClass(packageName, registry.getDummyClassName(packageName),
                    registry.getFunctions(packageName), registry.getVariables(packageName));
        }
    }

    private void generateClass(
            String packageName, String className, List<Swc4jAstFnDecl> fnDecls, List<Swc4jAstVarDecl> varDecls)
            throws Swc4jByteCodeCompilerException {
        String internalName = getInternalName(packageName, className);
        ISwc4jAst ast = fnDecls.isEmpty() ? varDecls.get(0) : fnDecls.get(0);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        ScopedTemplateCacheRegistry templateCacheRegistry = compiler.getMemory().getScopedTemplateCacheRegistry();
        ClassWriter classWriter = new ClassWriter(internalName, ConstantJavaType.JAVA_LANG_OBJECT);
        compiler.getMemory().getScopedPackage().enterPackage(packageName);
        context.pushClass(internalName);
        compiler.getMemory().getClassWriters().put(internalName, classWriter);
        templateCacheRegistry.enterScope();
        try {
            generateDefaultConstructor(classWriter);
            for (Swc4jAstFnDecl fnDecl : fnDecls) {
                String name = fnDecl.getIdent().getSym();
                List<Swc4jAstFunction> functions = fnDecls.stream()
                        .filter(otherFnDecl -> name.equals(otherFnDecl.getIdent().getSym()))
                        .map(Swc4jAstFnDecl::getFunction).toList();
                MethodGenerationUtils.generateFunction(compiler, classWriter, fnDecl.getFunction(),
                        MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC,
                        JvmNameUtils.encode(name), functions, fnDecl);
            }
            generateVariables(classWriter, ast, varDecls);
            compiler.getMemory().addByteCode(internalName, classWriter.toByteArray(), ast);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast,
                    "Failed to generate bytecode for standalone functions in "
                            + internalName.replace('/', '.') + ": " + e.getMessage(), e);
        } finally {
            templateCacheRegistry.exitScope();
            compiler.getMemory().getClassWriters().remove(internalName);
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

    /**
     * Generate the fields of the variables and the static initializer.
     */
    private void generateVariables(ClassWriter classWriter, ISwc4jAst ast, List<Swc4jAstVarDecl> varDecls)
            throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(classWriter.getClassName());
        compiler.getMemory().resetCompilationContext(true);
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
        boolean hasCode = false;
        for (Swc4jAstVarDecl varDecl : varDecls) {
            for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
                String name = getName(declarator);
                FieldInfo fieldInfo = typeInfo.getField(name);
                classWriter.addField(MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_STATIC,
                        name, fieldInfo.descriptor());
                if (declarator.getInit().isPresent()) {
                    LineNumberUtils.setLineNumber(compiler, code, declarator);
                    compiler.getExpressionProcessor().generateValue(code, classWriter, declarator.getInit().get(),
                            fieldInfo.descriptor(), fieldInfo.genericTypeInfo());
                    code.putstatic(classWriter.getConstantPool().addFieldRef(
                            classWriter.getClassName(), name, fieldInfo.descriptor()));
                    hasCode = true;
                }
            }
        }
        compiler.getClassProcessor().addStaticInitializer(classWriter, ast, code, hasCode);
    }

    private ScopedStandaloneFunctionRegistry getRegistry() {
        return compiler.getMemory().getScopedStandaloneFunctionRegistry();
    }
}
