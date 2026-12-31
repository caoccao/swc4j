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
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.expr.CallExpressionProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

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
        GenericTypeInfo.ElementType functionType = compiler.getTypeResolver().inferElementType(arrowExpr);
        if (AstUtils.extractFunctionExpr((ISwc4jAstExpr) CallExpressionProcessor.getCallee(callExpr)) != null) {
            compiler.getMemory().getCompilationContext().pushCaptureThisOverride(false);
        }
        compiler.getArrowExpressionProcessor().generate(code, classWriter, arrowExpr,
                ReturnTypeInfo.of(getSourceCode(), arrowExpr, functionType.type(), functionType.genericTypeInfo()));
        functionalInterfaceProcessor.generateCall(code, classWriter, callExpr, functionType, callExpr.getArgs());
    }

    private Swc4jAstArrowExpr getArrowExpr(Swc4jAstCallExpr callExpr) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr callee = (ISwc4jAstExpr) CallExpressionProcessor.getCallee(callExpr);
        Swc4jAstArrowExpr arrowExpr = AstUtils.extractArrowExpr(callee);
        if (arrowExpr != null) {
            return arrowExpr;
        }
        Swc4jAstFnExpr fnExpr = AstUtils.extractFunctionExpr(callee);
        return compiler.getFunctionExpressionProcessor().toArrowExpr(fnExpr);
    }

    /**
     * Infer the type of the call.
     *
     * @param callExpr the call
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstCallExpr callExpr)
            throws Swc4jByteCodeCompilerException {
        return functionalInterfaceProcessor.getReturnElementType(
                compiler.getTypeResolver().inferElementType(getArrowExpr(callExpr)));
    }
}
