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

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.expr.Swc4jAstClassExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassExprUtils;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Generates bytecode for class expressions.
 */
public final class ClassExpressionProcessor extends BaseAstProcessor<Swc4jAstClassExpr> {

    /**
     * Constructs a new ClassExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public ClassExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstClassExpr classExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = ClassExprUtils.ensureClassGenerated(compiler, classExpr);
        if (!typeInfo.getCapturedVariables().isEmpty()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), classExpr,
                    "A class expression that uses the variable " + typeInfo.getCapturedVariables().get(0).name()
                            + " around it can only be instantiated directly: new (class { ... })()");
        }
        code.ldc(classWriter.getConstantPool().addClass(typeInfo.getInternalName()));
    }
}
