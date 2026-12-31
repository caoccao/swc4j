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

import com.caoccao.swc4j.ast.enums.Swc4jAstUpdateOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstUpdateExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * The type Update expression processor.
 */
public final class UpdateExpressionProcessor extends BaseAstProcessor<Swc4jAstUpdateExpr> {
    /**
     * Constructs a new UpdateExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public UpdateExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstUpdateExpr updateExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generate(code, classWriter, updateExpr, returnTypeInfo, true);
    }

    /**
     * Generate an increment or a decrement.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param updateExpr     the update expression
     * @param returnTypeInfo the type that the value needs to have, or null
     * @param hasValue       true if the old or the new value stays on the stack
     * @throws Swc4jByteCodeCompilerException if the operand cannot be updated
     */
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstUpdateExpr updateExpr,
            ReturnTypeInfo returnTypeInfo,
            boolean hasValue) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr arg = AstUtils.stripParentheses(updateExpr.getArg());
        ValueLocation location = ValueLocation.ofTarget(compiler, arg);
        if (location == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), updateExpr, arg instanceof Swc4jAstIdent ident
                    ? "Undefined variable: " + ident.getSym()
                    : "Cannot resolve the operand of the update expression: "
                    + AstUtils.getSourceText(compiler, arg));
        }
        location.checkAssignable();
        location.checkUpdate();
        String type = location.getType();
        boolean isErased = ArithmeticUtils.isErased(compiler, type);
        String primitiveType = TypeConversionUtils.getPrimitiveType(type);
        boolean isEnum = ConstantJavaType.ABBR_INTEGER.equals(ValueConversionUtils.getEnumValueType(compiler, type));
        if (isEnum) {
            // The variable is a number from now on, unless it was declared with the enum
            compiler.getMemory().getInferredTypes().widenEnum(
                    location.getInferredDeclaration(), ConstantJavaType.ABBR_INTEGER);
        }
        if (!isEnum && !isErased && !ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(type)
                && !TypeConversionUtils.isNumericPrimitive(primitiveType)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), updateExpr,
                    "Cannot apply " + updateExpr.getOp().getName() + " operator to type: "
                            + TypeConversionUtils.descriptorToTypeName(type));
        }
        int delta = updateExpr.getOp() == Swc4jAstUpdateOp.PlusPlus ? 1 : -1;
        boolean isPrefix = updateExpr.isPrefix();
        if (arg instanceof Swc4jAstIdent ident && ConstantJavaType.ABBR_INTEGER.equals(type)) {
            LocalVariable localVariable = compiler.getMemory().getCompilationContext()
                    .getLocalVariableTable().getVariable(ident.getSym());
            if (localVariable != null && !localVariable.needsHolder()) {
                generateIntVariable(code, localVariable.index(), delta, isPrefix, hasValue);
                return;
            }
        }
        location.generateReceiver(code, classWriter);
        location.generateKey(code, classWriter);
        location.generateDuplicatePrefix(code);
        location.generateLoad(code, classWriter);
        if (hasValue && !isPrefix) {
            location.generateDuplicate(code, type);
        }
        if (isEnum) {
            String valueType = ConstantJavaType.ABBR_INTEGER;
            ValueConversionUtils.convert(compiler, code, classWriter, updateExpr, type, valueType);
            generateIncrement(code, classWriter, valueType, valueType, delta);
            ValueConversionUtils.convert(compiler, code, classWriter, updateExpr, valueType, type);
        } else if (isErased) {
            code.iconst(delta);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils", "increment",
                    "(Ljava/lang/Object;I)Ljava/lang/Object;"));
            if (!ConstantJavaType.LJAVA_LANG_OBJECT.equals(type)) {
                code.checkcast(classWriter.getConstantPool().addClass(TypeConversionUtils.descriptorToInternalName(type)));
            }
        } else {
            generateIncrement(code, classWriter, type, primitiveType, delta);
        }
        if (hasValue && isPrefix) {
            location.generateDuplicate(code, type);
        }
        location.generateStore(code, classWriter);
    }

    private void generateIncrement(
            CodeBuilder code, ClassWriter classWriter, String type, String primitiveType, int delta) {
        var cp = classWriter.getConstantPool();
        if (ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(type)) {
            code.getstatic(cp.addFieldRef(ConstantJavaType.JAVA_MATH_BIGINTEGER, "ONE", type));
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_MATH_BIGINTEGER,
                    delta > 0 ? ConstantJavaMethod.METHOD_ADD : ConstantJavaMethod.METHOD_SUBTRACT,
                    "(Ljava/math/BigInteger;)Ljava/math/BigInteger;"));
            return;
        }
        TypeConversionUtils.unboxWrapperType(code, classWriter, type);
        switch (primitiveType) {
            case ConstantJavaType.ABBR_LONG -> {
                code.lconst(1);
                if (delta > 0) {
                    code.ladd();
                } else {
                    code.lsub();
                }
            }
            case ConstantJavaType.ABBR_FLOAT -> {
                code.fconst(1);
                if (delta > 0) {
                    code.fadd();
                } else {
                    code.fsub();
                }
            }
            case ConstantJavaType.ABBR_DOUBLE -> {
                code.dconst(1);
                if (delta > 0) {
                    code.dadd();
                } else {
                    code.dsub();
                }
            }
            default -> {
                code.iconst(1);
                if (delta > 0) {
                    code.iadd();
                } else {
                    code.isub();
                }
                // The value wraps at the width of its type
                TypeConversionUtils.convertPrimitiveType(code, ConstantJavaType.ABBR_INTEGER, primitiveType);
            }
        }
        TypeConversionUtils.boxPrimitiveType(code, classWriter, primitiveType, type);
    }

    private void generateIntVariable(CodeBuilder code, int slot, int delta, boolean isPrefix, boolean hasValue) {
        if (hasValue && !isPrefix) {
            code.iload(slot);
        }
        code.iinc(slot, delta);
        if (hasValue && isPrefix) {
            code.iload(slot);
        }
    }

    /**
     * Infer the type of an update, which is the one of its operand.
     *
     * @param updateExpr the update expression
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public String inferType(Swc4jAstUpdateExpr updateExpr) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.ofTarget(compiler, updateExpr.getArg());
        return location == null ? ConstantJavaType.LJAVA_LANG_OBJECT : location.getType();
    }
}
