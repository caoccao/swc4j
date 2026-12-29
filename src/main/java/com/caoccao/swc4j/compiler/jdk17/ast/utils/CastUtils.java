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

import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsType;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Generates explicit casts, {@code value as T} and {@code <T>value}.
 */
public final class CastUtils {
    private CastUtils() {
    }

    /**
     * Generate an expression and cast it. A cast can change the value of a number, e.g. {@code 300 as byte}, which
     * is an error without a cast.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param expr        the expression
     * @param tsType      the type
     * @throws Swc4jByteCodeCompilerException if the expression cannot be cast
     */
    public static void generateCast(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        String targetType = compiler.getTypeResolver().mapTsTypeToDescriptor(tsType);
        String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
        // A number is calculated without the target, so that a literal in it does not have to fit
        boolean isNumber = type != null
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(targetType));
        if (isNumber) {
            type = compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null);
            ValueConversionUtils.convert(compiler, code, classWriter, expr, type, targetType);
        } else {
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, targetType,
                    compiler.getTypeResolver().getGenericTypeInfo(tsType));
        }
    }
}
