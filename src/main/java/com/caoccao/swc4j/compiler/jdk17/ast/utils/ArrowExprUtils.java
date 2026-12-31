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
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeNarrowing;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Utility class for arrow expressions.
 */
public final class ArrowExprUtils {
    private ArrowExprUtils() {
    }

    /**
     * Get the type of the result of an arrow function.
     *
     * @param compiler   the compiler
     * @param arrowExpr  the arrow function
     * @param paramTypes the types of the parameters
     * @return the return type info
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static ReturnTypeInfo analyzeReturnType(
            ByteCodeCompiler compiler, Swc4jAstArrowExpr arrowExpr, List<GenericTypeInfo.ElementType> paramTypes)
            throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        if (arrowExpr.getReturnType().isPresent()) {
            return typeResolver.analyzeReturnTypeFromAnnotation(arrowExpr.getReturnType().get());
        }
        CompilationContext outerContext = compiler.getMemory().getCompilationContext();
        Map<CapturedVariable, GenericTypeInfo.ElementType> narrowedTypes = new HashMap<>();
        List<CapturedVariable> capturedVariables = new ArrayList<>();
        for (String name : BindingAnalyzer.findFreeNames(arrowExpr.getParams(), arrowExpr.getBody())) {
            String type = outerContext.getInferredType(name, null);
            GenericTypeInfo.ElementType laterType =
                    type != null ? null : compiler.getVariableAnalyzer().inferLaterType(name);
            if (laterType != null) {
                // The function can only run after the declaration of the variable
                capturedVariables.add(new CapturedVariable(name, null, laterType.type(), false, laterType.type(), false,
                        new LocalVariable.Details(laterType.genericTypeInfo(), null, null)));
            }
            if (type != null) {
                CapturedVariable capturedVariable = new CapturedVariable(
                        name, null, type, false, type, false, outerContext.getVariableDetails(name));
                capturedVariables.add(capturedVariable);
                GenericTypeInfo.ElementType narrowedType = VariableUtils.getNarrowedType(compiler, name);
                if (narrowedType != null) {
                    narrowedTypes.put(capturedVariable, narrowedType);
                }
            }
        }
        // The body can only see the variables that it captures, and its variables do not need slots
        CompilationContext context = compiler.getMemory().pushCompilationContext(false);
        try {
            context.enterNestedFunction(
                    outerContext, outerContext.getCurrentClassInternalName(), outerContext.isStaticContext());
            capturedVariables.forEach(capturedVariable ->
                    context.getCapturedVariables().put(capturedVariable.name(), capturedVariable));
            enterNarrowedTypes(context, narrowedTypes);
            compiler.getVariableAnalyzer().analyzeParameters(arrowExpr.getParams(), paramTypes);
            if (arrowExpr.getBody() instanceof Swc4jAstFunctionBody functionBody) {
                return typeResolver.analyzeReturnType(null, functionBody);
            }
            GenericTypeInfo.ElementType returnType =
                    typeResolver.inferElementType((ISwc4jAstExpr) arrowExpr.getBody());
            return typeResolver.createReturnTypeInfo(returnType.type() == null
                    ? GenericTypeInfo.ElementType.NULL_RESULT : returnType);
        } finally {
            compiler.getMemory().popCompilationContext();
        }
    }

    /**
     * Give the variables that a function captures the types of the type guards around the function.
     *
     * @param context       the compilation context of the function
     * @param narrowedTypes the types by captured variable
     */
    public static void enterNarrowedTypes(
            CompilationContext context, Map<CapturedVariable, GenericTypeInfo.ElementType> narrowedTypes) {
        Map<List<Object>, TypeNarrowing.NarrowedType> types = new HashMap<>();
        narrowedTypes.forEach((capturedVariable, type) -> types.put(
                List.of(capturedVariable), new TypeNarrowing.NarrowedType(type, List.of(capturedVariable.name()))));
        context.getTypeNarrowing().enterScope(types);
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
