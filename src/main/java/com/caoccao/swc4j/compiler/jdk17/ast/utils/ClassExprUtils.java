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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.expr.Swc4jAstClassExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.ClassCollector;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Utility class for compiling and preparing class expressions.
 */
public final class ClassExprUtils {
    private ClassExprUtils() {
    }

    /**
     * Generate a class expression, unless its class exists already. A finally block and a field initializer are
     * generated several times, but their class expression is one class.
     *
     * @param compiler  the compiler
     * @param classExpr the class expression
     * @return the class
     * @throws Swc4jByteCodeCompilerException if the class cannot be generated
     */
    public static JavaTypeInfo ensureClassGenerated(ByteCodeCompiler compiler, Swc4jAstClassExpr classExpr)
            throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = prepareClassExpr(compiler, classExpr);
        ClassExprInfo classExprInfo = compiler.getMemory().getClassExprInfos().get(classExpr);
        if (classExprInfo.isGenerated()) {
            return typeInfo;
        }
        // The analysis does not know which variables are shared with closures
        typeInfo.getCapturedVariables().clear();
        typeInfo.getCapturedVariables().addAll(findCapturedVariables(compiler, classExpr));
        compiler.getMemory().getClassExprInfos().put(classExpr, new ClassExprInfo(typeInfo, true));
        String localName = classExpr.getIdent().map(Swc4jAstIdent::getSym).orElse(null);
        var registry = compiler.getMemory().getScopedJavaTypeRegistry();
        // A constructor resets the context of the method that is generated at the moment
        CompilationContext outerContext = compiler.getMemory().getCompilationContext();
        compiler.getMemory().pushCompilationContext(true).inheritTypeParameters(outerContext);
        if (localName != null) {
            registry.enterLocalType(localName, typeInfo);
        }
        try {
            compiler.getClassProcessor().generateClass(classExpr.getClazz(), typeInfo);
        } finally {
            if (localName != null) {
                registry.exitLocalType();
            }
            compiler.getMemory().popCompilationContext();
        }
        return typeInfo;
    }

    /**
     * Find the variables around a class expression that its members use.
     */
    private static List<CapturedVariable> findCapturedVariables(ByteCodeCompiler compiler, Swc4jAstClassExpr classExpr) {
        List<CapturedVariable> capturedVariables = new ArrayList<>();
        for (String name : BindingAnalyzer.findFreeNames(List.of(), classExpr)) {
            CapturedVariable capturedVariable = VariableUtils.resolveCapture(compiler, null, null, name);
            if (capturedVariable != null && !"this".equals(name)) {
                capturedVariables.add(new CapturedVariable(name, "captured$" + name, capturedVariable.type(),
                        capturedVariable.isHolder(), capturedVariable.originalType(), capturedVariable.isMutable(),
                        capturedVariable.details()));
            }
        }
        return capturedVariables;
    }

    /**
     * Get the class of a class expression. The class gets a name that nothing else uses. The name in the source code
     * is only known inside the class.
     *
     * @param compiler  the compiler
     * @param classExpr the class expression
     * @return the class
     * @throws Swc4jByteCodeCompilerException if the members of the class cannot be collected
     */
    public static JavaTypeInfo prepareClassExpr(ByteCodeCompiler compiler, Swc4jAstClassExpr classExpr)
            throws Swc4jByteCodeCompilerException {
        Map<Swc4jAstClassExpr, ClassExprInfo> classExprInfos = compiler.getMemory().getClassExprInfos();
        ClassExprInfo classExprInfo = classExprInfos.get(classExpr);
        if (classExprInfo == null) {
            String localName = classExpr.getIdent().map(Swc4jAstIdent::getSym).orElse(null);
            String currentPackage = compiler.getMemory().getScopedPackage().getCurrentPackage();
            String prefix = currentPackage.isEmpty() ? "$ClassExpr" : currentPackage.replace('.', '/') + "/$ClassExpr";
            // The name in the source code only helps to read a stack trace
            String internalName =
                    compiler.getMemory().getUniqueClassName(prefix) + (localName == null ? "" : "$" + localName);
            classExprInfo = new ClassExprInfo(new ClassCollector(compiler).registerClassExpr(classExpr.getClazz(),
                    localName, currentPackage, internalName, findCapturedVariables(compiler, classExpr)), false);
            classExprInfos.put(classExpr, classExprInfo);
        }
        return classExprInfo.typeInfo();
    }

    /**
     * A class expression that is registered.
     *
     * @param typeInfo    the class
     * @param isGenerated true if its code is generated
     */
    public record ClassExprInfo(JavaTypeInfo typeInfo, boolean isGenerated) {
    }
}
