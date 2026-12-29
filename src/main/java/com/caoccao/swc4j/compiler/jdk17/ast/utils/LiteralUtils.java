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

import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;

/**
 * Decides which types a literal can get. The source code has no suffix such as {@code 1.5f}, so the type that is
 * expected decides.
 */
public final class LiteralUtils {
    private LiteralUtils() {
    }

    /**
     * Check if a literal can be an argument for a parameter of another type.
     *
     * @param compiler the compiler
     * @param expr     the expression or null
     * @param type     the type descriptor of the parameter
     * @return true if the expression is a literal that the type can represent
     * @throws Swc4jByteCodeCompilerException if the type of an element cannot be resolved
     */
    public static boolean isConvertible(ByteCodeCompiler compiler, ISwc4jAstExpr expr, String type)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = expr == null ? null : AstUtils.stripParentheses(expr);
        String primitiveType = TypeConversionUtils.getPrimitiveType(type);
        if (innerExpr instanceof Swc4jAstNumber || innerExpr instanceof Swc4jAstUnaryExpr) {
            BigDecimal value = ConstantUtils.getNumber(innerExpr);
            return value != null && TypeConversionUtils.isNumericPrimitive(primitiveType)
                    && isInRange(value, primitiveType);
        }
        if (innerExpr instanceof Swc4jAstStr str) {
            return ConstantJavaType.ABBR_CHARACTER.equals(primitiveType) && str.getValue().length() == 1;
        }
        if (innerExpr instanceof Swc4jAstObjectLit objectLit) {
            return compiler.getObjectLiteralProcessor().isInstance(objectLit, type);
        }
        if (!(innerExpr instanceof Swc4jAstArrayLit arrayLit) || !TypeConversionUtils.isArrayDescriptor(type)) {
            return false;
        }
        String elementType = TypeConversionUtils.getArrayElementType(type);
        for (var elem : arrayLit.getElems()) {
            if (elem.isEmpty() ? TypeConversionUtils.isPrimitiveType(elementType) : elem.get().getSpread().isPresent()) {
                return false;
            }
            if (elem.isPresent() && !isConvertible(compiler, elem.get().getExpr(), elementType)) {
                String actualType = compiler.getTypeResolver().inferTypeFromExpr(elem.get().getExpr());
                boolean isConvertible = actualType == null || CodeBuilder.TYPE_NULL.equals(actualType)
                        ? !TypeConversionUtils.isPrimitiveType(elementType)
                        : compiler.getMemberResolver().isConvertible(actualType, elementType);
                if (!isConvertible) {
                    return false;
                }
            }
        }
        return true;
    }

    /**
     * Check if a numeric type can hold a number of the source code.
     *
     * @param value the number, or null if it is infinite
     * @param type  the type descriptor of a numeric primitive type
     * @return true if an integral type contains the number, or if a floating-point type has a finite value for it
     */
    public static boolean isInRange(BigDecimal value, String type) {
        if (value == null) {
            return ConstantJavaType.ABBR_FLOAT.equals(type) || ConstantJavaType.ABBR_DOUBLE.equals(type);
        }
        long min;
        long max;
        switch (type) {
            case ConstantJavaType.ABBR_FLOAT -> {
                return !Float.isInfinite(value.floatValue());
            }
            case ConstantJavaType.ABBR_DOUBLE -> {
                return true;
            }
            case ConstantJavaType.ABBR_BYTE -> {
                min = Byte.MIN_VALUE;
                max = Byte.MAX_VALUE;
            }
            case ConstantJavaType.ABBR_CHARACTER -> {
                min = Character.MIN_VALUE;
                max = Character.MAX_VALUE;
            }
            case ConstantJavaType.ABBR_SHORT -> {
                min = Short.MIN_VALUE;
                max = Short.MAX_VALUE;
            }
            case ConstantJavaType.ABBR_LONG -> {
                min = Long.MIN_VALUE;
                max = Long.MAX_VALUE;
            }
            default -> {
                min = Integer.MIN_VALUE;
                max = Integer.MAX_VALUE;
            }
        }
        Long integer = ConstantUtils.toLong(value);
        return integer != null && integer >= min && integer <= max;
    }
}
