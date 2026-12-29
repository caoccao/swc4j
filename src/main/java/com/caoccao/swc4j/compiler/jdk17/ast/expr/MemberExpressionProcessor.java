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

import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.FunctionTypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * The type Member expression processor.
 */
public final class MemberExpressionProcessor extends BaseAstProcessor<Swc4jAstMemberExpr> {
    /**
     * Constructs a new MemberExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public MemberExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstMemberExpr memberExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.of(compiler, memberExpr);
        if (location != null) {
            location.generateValue(code, classWriter);
            return;
        }
        FunctionTypeResolver.FunctionReference reference =
                compiler.getFunctionTypeResolver().findReference(memberExpr);
        if (reference == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), memberExpr,
                    "Cannot resolve the member expression: " + AstUtils.getSourceText(compiler, memberExpr));
        }
        compiler.getFunctionTypeResolver().generateReference(code, classWriter, reference,
                returnTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(returnTypeInfo));
    }
}
