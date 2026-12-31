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


package com.caoccao.swc4j.compiler.jdk17.ast.expr.lit;

import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * The type String literal processor.
 */
public final class StringLiteralProcessor extends BaseAstProcessor<Swc4jAstStr> {
    /**
     * Instantiates a new String literal processor.
     *
     * @param compiler the compiler
     */
    public StringLiteralProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstStr str,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String value = str.getValue();
        String targetType = returnTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        if (!ConstantJavaType.ABBR_CHARACTER.equals(TypeConversionUtils.getPrimitiveType(targetType))) {
            code.ldc(classWriter.getConstantPool().addString(value));
            return;
        }
        if (value.length() != 1) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), str,
                    "A char needs a string with exactly one UTF-16 unit, but this one has " + value.length());
        }
        CodeGeneratorUtils.loadInt(code, classWriter, value.charAt(0));
        TypeConversionUtils.boxPrimitiveType(code, classWriter, ConstantJavaType.ABBR_CHARACTER, targetType);
    }
}
