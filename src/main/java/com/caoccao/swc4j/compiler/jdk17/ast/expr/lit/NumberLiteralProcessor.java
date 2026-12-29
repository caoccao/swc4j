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

import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConstantUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;

/**
 * The type Number literal processor.
 */
public final class NumberLiteralProcessor extends BaseAstProcessor<Swc4jAstNumber> {
    /**
     * Constructs a new NumberLiteralProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public NumberLiteralProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstNumber number,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generateNumber(code, classWriter, number, false, returnTypeInfo);
    }

    /**
     * Generate a numeric literal with its sign. The wanted type decides how the value is represented, so that a
     * double or a long gets the exact value.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param number         the literal
     * @param isNegative     true if there is a minus before the literal
     * @param returnTypeInfo the type that the value needs to have, or null
     */
    public void generateNumber(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstNumber number,
            boolean isNegative,
            ReturnTypeInfo returnTypeInfo) {
        var cp = classWriter.getConstantPool();
        String type = inferType(number, isNegative);
        String targetType = returnTypeInfo == null
                ? type : TypeConversionUtils.getPrimitiveType(TypeConversionUtils.getReturnDescriptor(returnTypeInfo));
        boolean isIntegral = !ConstantJavaType.ABBR_DOUBLE.equals(type);
        if (ConstantJavaType.ABBR_FLOAT.equals(targetType) || ConstantJavaType.ABBR_DOUBLE.equals(targetType)
                || ConstantJavaType.ABBR_LONG.equals(targetType) && isIntegral) {
            type = targetType;
        }
        double value = isNegative ? -number.getValue() : number.getValue();
        switch (type) {
            case ConstantJavaType.ABBR_INTEGER -> CodeGeneratorUtils.loadInt(code, classWriter, (int) value);
            case ConstantJavaType.ABBR_LONG -> {
                BigDecimal exactValue = ConstantUtils.getNumber(number);
                Long exactLong = exactValue == null
                        ? null : ConstantUtils.toLong(isNegative ? exactValue.negate() : exactValue);
                long longValue = exactLong == null ? (long) value : exactLong;
                if (longValue == 0L || longValue == 1L) {
                    code.lconst(longValue);
                } else {
                    code.ldc2_w(cp.addLong(longValue));
                }
            }
            case ConstantJavaType.ABBR_FLOAT -> {
                float floatValue = (float) value;
                // Negative zero has no instruction
                if (Float.compare(floatValue, 0F) == 0 || floatValue == 1F || floatValue == 2F) {
                    code.fconst(floatValue);
                } else {
                    code.ldc(cp.addFloat(floatValue));
                }
            }
            default -> {
                if (Double.compare(value, 0D) == 0 || value == 1D) {
                    code.dconst(value);
                } else {
                    code.ldc2_w(cp.addDouble(value));
                }
            }
        }
    }

    /**
     * Infer the type of a numeric literal with its sign. An integral number is an int if it fits, otherwise a long.
     *
     * @param number     the literal
     * @param isNegative true if there is a minus before the literal
     * @return the descriptor of int, long or double
     */
    public String inferType(Swc4jAstNumber number, boolean isNegative) {
        double value = isNegative ? -number.getValue() : number.getValue();
        if (value != Math.floor(value) || Math.abs(value) > 0x1p63 || Double.isNaN(value)) {
            return ConstantJavaType.ABBR_DOUBLE;
        }
        return value >= Integer.MIN_VALUE && value <= Integer.MAX_VALUE
                ? ConstantJavaType.ABBR_INTEGER : ConstantJavaType.ABBR_LONG;
    }
}
