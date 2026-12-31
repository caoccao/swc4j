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

import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.jdk17.FunctionTypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Processes identifier expressions (variable references).
 */
public final class IdentifierProcessor extends BaseAstProcessor<Swc4jAstIdent> {
    /**
     * Constructs a new IdentifierProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public IdentifierProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstIdent ident,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String name = ident.getSym();
        ValueLocation location = ValueLocation.of(compiler, ident);
        if (location != null) {
            location.generateValue(code, classWriter);
            return;
        }
        FunctionTypeResolver.FunctionReference reference = compiler.getFunctionTypeResolver().findReference(ident);
        if (reference != null) {
            compiler.getFunctionTypeResolver().generateReference(code, classWriter, reference,
                    returnTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(returnTypeInfo));
        } else if (compiler.getTypeResolver().isUndefined(ident)) {
            code.aconst_null();
        } else if (ident.isNaN() || ident.isInfinity()) {
            code.ldc2_w(classWriter.getConstantPool().addDouble(
                    ident.isNaN() ? Double.NaN : Double.POSITIVE_INFINITY));
        } else {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ident, "Unresolved identifier: " + name);
        }
    }
}
