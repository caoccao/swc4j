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

import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Generates bytecode for super() constructor calls.
 * Uses invokespecial to call the parent class constructor.
 */
public final class CallExpressionForSuperConstructorProcessor extends BaseAstProcessor<Swc4jAstCallExpr> {
    /**
     * Constructs a new CallExpressionForSuperConstructorProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public CallExpressionForSuperConstructorProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstCallExpr callExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        if (currentClass == null || !currentClass.equals(classWriter.getClassName())) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), callExpr, "super() call outside of class context");
        }
        String owner = ClassHierarchyUtils.getSuperClass(compiler, currentClass);
        List<String> argTypes = CallUtils.inferArgumentTypes(compiler, callExpr.getArgs(), "super constructor calls");
        MemberResolver.ResolvedMethod constructor =
                CallUtils.findConstructor(compiler, callExpr, owner, callExpr.getArgs(), argTypes);
        code.aload(0);
        CallUtils.generateCall(compiler, code, classWriter, callExpr.getArgs(), argTypes, constructor);
    }
}
