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

import com.caoccao.swc4j.ast.clazz.Swc4jAstClass;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.swc4j.ast.clazz.Swc4jAstSuper;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSuperPropExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Utility class for arrow expressions.
 */
public final class ArrowExprUtils {
    private ArrowExprUtils() {
    }

    /**
     * Analyzes the return type of an arrow function with parameters of the given types.
     *
     * @param compiler   the bytecode compiler
     * @param arrowExpr  the arrow expression AST
     * @param paramTypes the parameter type descriptors
     * @return the return type information
     * @throws Swc4jByteCodeCompilerException if return type analysis fails
     */
    public static ReturnTypeInfo analyzeReturnType(
            ByteCodeCompiler compiler, Swc4jAstArrowExpr arrowExpr, List<String> paramTypes)
            throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        if (arrowExpr.getReturnType().isPresent()) {
            return typeResolver.analyzeReturnTypeFromAnnotation(arrowExpr.getReturnType().get());
        }
        // The body has its own variables, which must not change those of the surrounding method
        CompilationContext outerContext = compiler.getMemory().getCompilationContext();
        CompilationContext context = compiler.getMemory().pushCompilationContext(false);
        try {
            context.enterNestedFunction(
                    outerContext, outerContext.getCurrentClassInternalName(), outerContext.isStaticContext());
            for (String name : BindingAnalyzer.findFreeNames(arrowExpr.getParams(), arrowExpr.getBody())) {
                String type = outerContext.getInferredType(name, null);
                if (type != null) {
                    context.getCapturedVariables().put(name, new CapturedVariable(
                            name, null, type, false, type, false, outerContext.getVariableDetails(name)));
                }
            }
            compiler.getVariableAnalyzer().analyzeParameters(arrowExpr.getParams(), paramTypes);
            if (arrowExpr.getBody() instanceof Swc4jAstFunctionBody functionBody) {
                return typeResolver.analyzeReturnType(null, functionBody);
            }
            return typeResolver.createReturnTypeInfoFromDescriptor(
                    typeResolver.inferTypeFromExpr((ISwc4jAstExpr) arrowExpr.getBody()));
        } finally {
            compiler.getMemory().popCompilationContext();
        }
    }

    /**
     * Check if a function body uses the this of its surroundings.
     *
     * @param ast the body or a part of it
     * @return true if the body or an arrow function in it uses this or super
     */
    public static boolean referencesThis(ISwc4jAst ast) {
        if (ast instanceof Swc4jAstThisExpr || ast instanceof Swc4jAstSuper || ast instanceof Swc4jAstSuperPropExpr) {
            return true;
        }
        if (ast instanceof Swc4jAstFunction || ast instanceof Swc4jAstClass) {
            return false; // Functions and classes have a this of their own
        }
        return ast.getChildNodes().stream().anyMatch(ArrowExprUtils::referencesThis);
    }
}
