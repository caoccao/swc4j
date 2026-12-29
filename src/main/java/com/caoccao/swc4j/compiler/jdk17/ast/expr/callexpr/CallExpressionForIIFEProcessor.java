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

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArrowExprUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generates bytecode for IIFE (Immediately Invoked Function Expression) patterns.
 * <p>
 * Handles patterns like: {@code ((x: int): int => x * 2)(5)}
 * <p>
 * IIFE is compiled to a custom interface with naming convention $interfaceN where N is an integer,
 * implemented by an anonymous inner class, which is immediately instantiated and invoked.
 */
public final class CallExpressionForIIFEProcessor extends BaseAstProcessor<Swc4jAstCallExpr> {
    private final CallExpressionForFunctionalInterfaceProcessor functionalInterfaceProcessor;

    /**
     * Constructs a new CallExpressionForIIFEProcessor.
     *
     * @param compiler                     the bytecode compiler instance
     * @param functionalInterfaceProcessor the processor that calls the function
     */
    public CallExpressionForIIFEProcessor(
            ByteCodeCompiler compiler, CallExpressionForFunctionalInterfaceProcessor functionalInterfaceProcessor) {
        super(compiler);
        this.functionalInterfaceProcessor = functionalInterfaceProcessor;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        Swc4jAstArrowExpr arrowExpr = getArrowExpr(callExpr);
        if (arrowExpr.isAsync()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Async IIFE are not supported");
        }
        if (arrowExpr.isGenerator()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), arrowExpr, "Generator IIFE are not supported");
        }
        // The function gets an interface with exactly its types, then it is an arrow function like any other
        List<String> paramTypes = getParamTypes(arrowExpr);
        String interfaceDescriptor = compiler.getTypeResolver().generateFunctionalInterface(paramTypes,
                TypeConversionUtils.getReturnDescriptor(ArrowExprUtils.analyzeReturnType(compiler, arrowExpr, paramTypes)));
        if (AstUtils.extractFunctionExpr((ISwc4jAstExpr) callExpr.getCallee()) != null) {
            compiler.getMemory().getCompilationContext().pushCaptureThisOverride(false);
        }
        compiler.getArrowExpressionProcessor().generate(code, classWriter, arrowExpr,
                ReturnTypeInfo.of(getSourceCode(), arrowExpr, interfaceDescriptor));
        functionalInterfaceProcessor.generateCall(code, classWriter, callExpr, interfaceDescriptor, callExpr.getArgs());
    }

    private Swc4jAstArrowExpr getArrowExpr(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr callee = (ISwc4jAstExpr) callExpr.getCallee();
        Swc4jAstArrowExpr arrowExpr = AstUtils.extractArrowExpr(callee);
        if (arrowExpr != null) {
            return arrowExpr;
        }
        Swc4jAstFnExpr fnExpr = AstUtils.extractFunctionExpr(callee);
        return compiler.getFunctionExpressionProcessor().toArrowExpr(fnExpr);
    }

    private List<String> getParamTypes(Swc4jAstArrowExpr arrowExpr) throws Swc4jByteCodeCompilerException {
        List<String> paramTypes = new ArrayList<>();
        for (ISwc4jAstPat pat : arrowExpr.getParams()) {
            paramTypes.add(compiler.getTypeResolver().extractParameterType(pat));
        }
        return paramTypes;
    }

    /**
     * Infer the type of the result of an immediately invoked function.
     *
     * @param callExpr the call
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public String inferType(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        Swc4jAstArrowExpr arrowExpr = getArrowExpr(callExpr);
        return TypeConversionUtils.getReturnDescriptor(
                ArrowExprUtils.analyzeReturnType(compiler, arrowExpr, getParamTypes(arrowExpr)));
    }
}
