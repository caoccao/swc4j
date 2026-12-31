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
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Generates explicit casts, {@code value as T} and {@code <T>value}.
 */
public final class CastUtils {
    private CastUtils() {
    }

    /**
     * Generate an expression with a type assertion.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param expr        the expression
     * @param tsType      the asserted type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateCast(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr expr,
            ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType target = compiler.getTypeResolver().toValueType(tsType);
        String targetType = target.type();
        if (LiteralUtils.isContextual(expr)) {
            compiler.getObjectLiteralProcessor().addAssertedLiteral(expr);
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, expr, targetType, target.genericTypeInfo());
            return;
        }
        String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
        boolean isNumber = type != null
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(targetType));
        if (target.isKind(GenericTypeInfo.Kind.INTERSECTION)) {
            String actual = compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null);
            ValueConversionUtils.convert(compiler, code, classWriter, expr, actual, targetType);
        } else if (isNumber) {
            // The explicit cast can lose a part of the number, which no other conversion of a literal does
            type = compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null);
            ValueConversionUtils.convert(compiler, code, classWriter, expr, type, targetType);
        } else if (ConstantJavaType.LJAVA_LANG_STRING.equals(type)
                && type.equals(ValueConversionUtils.getEnumValueType(compiler, targetType))) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, type);
            ValueConversionUtils.generateEnumConversion(code, classWriter, targetType);
        } else if (type != null && isUncheckedCast(compiler, type, targetType)) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null);
            // A subclass can implement the interface
            ValueConversionUtils.generateCast(compiler, code, classWriter, expr, type, targetType);
        } else {
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, expr, targetType, target.genericTypeInfo());
        }
    }

    private static boolean isUncheckedCast(ByteCodeCompiler compiler, String type, String targetType)
            throws Swc4jByteCodeCompilerException {
        if (!TypeConversionUtils.isObjectDescriptor(type) || !TypeConversionUtils.isObjectDescriptor(targetType)
                || ClassHierarchyUtils.isAssignable(compiler, type, targetType)) {
            return false;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(TypeConversionUtils.descriptorToInternalName(type));
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() && !typeInfo.isEnum()
                && ClassHierarchyUtils.isInterface(compiler, TypeConversionUtils.descriptorToInternalName(targetType))
                && !compiler.getFunctionTypeResolver().isAdaptable(type, targetType)
                && (!compiler.getInterfaceAdapterResolver().isAdaptable(type, targetType)
                || compiler.getInterfaceAdapterResolver().findMissingMember(type, targetType) != null);
    }
}
