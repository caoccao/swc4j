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

import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Processor for binary expressions in bytecode compilation.
 */
public final class BinaryExpressionProcessor extends BaseAstProcessor<Swc4jAstBinExpr> {
    private static final String NUMBER_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils";
    private static final String OBJECT_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils";

    /**
     * Constructs a new BinaryExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public BinaryExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static boolean isBigInteger(String type) {
        return ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(type);
    }

    private static boolean isBoolean(String type) {
        return ConstantJavaType.ABBR_BOOLEAN.equals(type) || ConstantJavaType.LJAVA_LANG_BOOLEAN.equals(type);
    }

    private void checkComparable(Swc4jAstBinExpr binExpr, String type) throws Swc4jByteCodeCompilerException {
        if (!isBigInteger(type) && !ArithmeticUtils.isErased(compiler, type)
                && !TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))) {
            boolean isLess = binExpr.getOp() == Swc4jAstBinaryOp.Lt || binExpr.getOp() == Swc4jAstBinaryOp.LtEq;
            throw new Swc4jByteCodeCompilerException(getSourceCode(), binExpr,
                    (isLess ? "Less" : "Greater") + " than comparison not supported for non-primitive types. "
                            + "Use comparable types or implement Comparable interface.");
        }
    }

    /**
     * Convert the operand that a logical operator keeps.
     */
    private void convertOperand(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr, String type, String targetType)
            throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(targetType)
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))) {
            // An assignment converts a number to a string in the same way
            StringApiUtils.convertToString(code, classWriter, type);
        } else {
            ValueConversionUtils.convert(compiler, code, classWriter, expr, type, targetType);
        }
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBinExpr binExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        switch (binExpr.getOp()) {
            case EqEq, EqEqEq, NotEq, NotEqEq -> generateEquality(code, classWriter, binExpr);
            case Lt, LtEq, Gt, GtEq -> generateRelation(code, classWriter, binExpr);
            case LogicalAnd, LogicalOr -> generateLogical(code, classWriter, binExpr, returnTypeInfo);
            case NullishCoalescing -> generateNullishCoalescing(code, classWriter, binExpr);
            case In -> generateIn(code, classWriter, binExpr);
            case InstanceOf -> generateInstanceOf(code, classWriter, binExpr);
            default -> generateArithmetic(code, classWriter, binExpr, returnTypeInfo);
        }
    }

    private void generateArithmetic(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBinExpr binExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String leftType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getLeft());
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getRight());
        String resultType = ArithmeticUtils.getResultType(compiler, binExpr.getOp(), leftType, rightType);
        // A value of an unknown type is a string if the surroundings want a string
        boolean isString = ConstantJavaType.LJAVA_LANG_STRING.equals(resultType)
                || ConstantJavaType.LJAVA_LANG_OBJECT.equals(resultType)
                && returnTypeInfo != null && returnTypeInfo.type() == ReturnType.STRING;
        if (binExpr.getOp() == Swc4jAstBinaryOp.Add && isString) {
            StringApiUtils.generateConcat(
                    getSourceCode(), compiler, code, classWriter, binExpr.getLeft(), binExpr.getRight(),
                    leftType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : leftType,
                    rightType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : rightType);
            return;
        }
        String actualLeftType = compiler.getExpressionProcessor().generateValue(code, classWriter, binExpr.getLeft(), null);
        ArithmeticUtils.generateOperation(
                compiler, code, classWriter, binExpr, binExpr.getOp(), actualLeftType, binExpr.getRight());
    }

    /**
     * Generate a logical operator whose result is not used, as in {@code condition && action()}.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param binExpr     the operator
     * @throws Swc4jByteCodeCompilerException if an operand cannot be generated
     */
    public void generateDiscarded(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        List<Integer> endBranches;
        if (binExpr.getOp() == Swc4jAstBinaryOp.NullishCoalescing) {
            String leftType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getLeft());
            if (leftType != null && TypeConversionUtils.isPrimitiveType(leftType)) {
                compiler.getExpressionProcessor().generateDiscarded(code, classWriter, binExpr.getLeft());
                return;
            }
            generateObject(code, classWriter, binExpr.getLeft());
            endBranches = List.of(code.getCurrentOffset());
            code.ifnonnull(0);
        } else {
            endBranches = ConditionUtils.generateJump(compiler, code, classWriter, binExpr.getLeft(),
                    binExpr.getOp() == Swc4jAstBinaryOp.LogicalOr, false);
        }
        compiler.getExpressionProcessor().generateDiscarded(code, classWriter, binExpr.getRight());
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateEquality(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String leftType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getLeft());
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getRight());
        boolean isEqual = binExpr.getOp() == Swc4jAstBinaryOp.EqEq || binExpr.getOp() == Swc4jAstBinaryOp.EqEqEq;
        if (leftType != null && rightType != null
                && TypeConversionUtils.isPrimitiveType(leftType) && TypeConversionUtils.isPrimitiveType(rightType)) {
            generatePrimitiveComparison(code, classWriter, binExpr, TypeResolver.getWidenedType(leftType, rightType));
            return;
        }
        generateObject(code, classWriter, binExpr.getLeft());
        generateObject(code, classWriter, binExpr.getRight());
        if (isNumeric(leftType) || isNumeric(rightType)) {
            // Numbers of different types can be equal
            code.invokestatic(cp.addMethodRef(NUMBER_API_UTILS, "isEqual", "(Ljava/lang/Object;Ljava/lang/Object;)Z"));
        } else {
            code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_OBJECTS, ConstantJavaMethod.METHOD_EQUALS,
                    "(Ljava/lang/Object;Ljava/lang/Object;)Z"));
        }
        if (!isEqual) {
            code.iconst(1);
            code.ixor();
        }
    }

    private void generateIn(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        ISwc4jAstExpr rightExpr = binExpr.getRight();
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(rightExpr);
        if (rightType == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), rightExpr,
                    "Cannot determine type of 'in' right operand. Please add explicit type annotation.");
        }
        String containerType;
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(rightType)) {
            containerType = rightType;
        } else if (ClassHierarchyUtils.isAssignable(compiler, rightType, ConstantJavaType.LJAVA_UTIL_LIST)) {
            containerType = ConstantJavaType.LJAVA_UTIL_LIST;
        } else if (ClassHierarchyUtils.isAssignable(compiler, rightType, ConstantJavaType.LJAVA_UTIL_MAP)) {
            containerType = ConstantJavaType.LJAVA_UTIL_MAP;
        } else {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), rightExpr,
                    "The 'in' operator requires List, Map, or String type, but got: " + rightType);
        }
        generateObject(code, classWriter, binExpr.getLeft());
        compiler.getExpressionProcessor().generateValue(code, classWriter, rightExpr, containerType);
        code.invokestatic(cp.addMethodRef(
                OBJECT_API_UTILS, "hasMember", "(Ljava/lang/Object;" + containerType + ")Z"));
    }

    private void generateInstanceOf(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        String qualifiedName = AstUtils.extractQualifiedName(binExpr.getRight());
        if (qualifiedName == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), binExpr.getRight(),
                    "Right operand of instanceof must be a type identifier, got: "
                            + binExpr.getRight().getClass().getSimpleName());
        }
        String internalName =
                compiler.getTypeResolver().resolveClass(binExpr.getRight(), qualifiedName).getInternalName();
        generateObject(code, classWriter, binExpr.getLeft());
        code.instanceof_(classWriter.getConstantPool().addClass(internalName));
    }

    private void generateLogical(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBinExpr binExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String type = inferType(binExpr);
        if (ConstantJavaType.ABBR_BOOLEAN.equals(type)
                || returnTypeInfo != null && returnTypeInfo.type() == ReturnType.BOOLEAN) {
            ConditionUtils.generateBoolean(code,
                    ConditionUtils.generateJump(compiler, code, classWriter, binExpr, false, false));
            return;
        }
        String targetType = returnTypeInfo != null && returnTypeInfo.type() != ReturnType.VOID
                ? TypeConversionUtils.getReturnDescriptor(returnTypeInfo) : type;
        // The left operand decides with its own type. A conversion can turn a true value into zero.
        String leftType = compiler.getExpressionProcessor().generateValue(code, classWriter, binExpr.getLeft(), null);
        if (CodeGeneratorUtils.getSlotSize(leftType) == 2) {
            code.dup2();
        } else {
            code.dup();
        }
        ConditionUtils.convertToCondition(compiler, code, classWriter, binExpr.getLeft(), leftType);
        List<Integer> rightBranches = List.of(code.getCurrentOffset());
        if (binExpr.getOp() == Swc4jAstBinaryOp.LogicalAnd) {
            code.ifne(0);
        } else {
            code.ifeq(0);
        }
        convertOperand(code, classWriter, binExpr.getLeft(), leftType, targetType);
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, rightBranches);
        code.discardTo(code.getStackDepth() - 1);
        generateOperand(code, classWriter, binExpr.getRight(), targetType);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateNullishCoalescing(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        String type = inferType(binExpr);
        String leftType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getLeft());
        if (leftType != null && TypeConversionUtils.isPrimitiveType(leftType)) {
            // A primitive is never null
            compiler.getExpressionProcessor().generateValue(code, classWriter, binExpr.getLeft(), type);
            return;
        }
        String referenceType = type == null ? null : TypeConversionUtils.getWrapperType(type);
        compiler.getExpressionProcessor().generateValue(code, classWriter, binExpr.getLeft(), referenceType);
        code.dup();
        List<Integer> endBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.pop();
        if (referenceType == null) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, binExpr.getRight(), null);
        } else {
            compiler.getExpressionProcessor().generateOptionalValue(
                    code, classWriter, binExpr.getRight(), referenceType);
        }
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateObject(CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        compiler.getExpressionProcessor().generateValue(code, classWriter, expr, ConstantJavaType.LJAVA_LANG_OBJECT);
    }

    /**
     * Generate the operand that is only evaluated in some cases. It can be a call without a result.
     */
    private void generateOperand(CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr, String targetType)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(targetType) && type != null
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))) {
            convertOperand(code, classWriter, expr,
                    compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null), targetType);
        } else {
            compiler.getExpressionProcessor().generateOptionalValue(code, classWriter, expr, targetType);
        }
    }

    private void generatePrimitiveComparison(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBinExpr binExpr,
            String type) throws Swc4jByteCodeCompilerException {
        for (ISwc4jAstExpr expr : List.of(binExpr.getLeft(), binExpr.getRight())) {
            ArithmeticUtils.convertOperand(compiler, code, classWriter, expr,
                    compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null), type);
        }
        Swc4jAstBinaryOp op = binExpr.getOp();
        // A comparison with NaN is false, so NaN is greater for "less than" and less for "greater than"
        boolean isLess = op == Swc4jAstBinaryOp.Lt || op == Swc4jAstBinaryOp.LtEq;
        switch (type) {
            case ConstantJavaType.ABBR_LONG -> code.lcmp();
            case ConstantJavaType.ABBR_FLOAT -> {
                if (isLess) {
                    code.fcmpg();
                } else {
                    code.fcmpl();
                }
            }
            case ConstantJavaType.ABBR_DOUBLE -> {
                if (isLess) {
                    code.dcmpg();
                } else {
                    code.dcmpl();
                }
            }
            default -> {
                List<Integer> branches = List.of(code.getCurrentOffset());
                ConditionUtils.generateIntBranch(code, op, false);
                ConditionUtils.generateBoolean(code, branches);
                return;
            }
        }
        generateZeroComparison(code, op);
    }

    private void generateRelation(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String leftType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getLeft());
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(binExpr.getRight());
        checkComparable(binExpr, leftType);
        checkComparable(binExpr, rightType);
        boolean isMixed = isBigInteger(leftType) && ArithmeticUtils.isFloatingPoint(rightType)
                || isBigInteger(rightType) && ArithmeticUtils.isFloatingPoint(leftType);
        if (isMixed || ArithmeticUtils.isErased(compiler, leftType) || ArithmeticUtils.isErased(compiler, rightType)) {
            generateObject(code, classWriter, binExpr.getLeft());
            generateObject(code, classWriter, binExpr.getRight());
            code.invokestatic(cp.addMethodRef(NUMBER_API_UTILS, "compare", "(Ljava/lang/Object;Ljava/lang/Object;)D"));
            code.dconst(0);
            if (binExpr.getOp() == Swc4jAstBinaryOp.Lt || binExpr.getOp() == Swc4jAstBinaryOp.LtEq) {
                code.dcmpg();
            } else {
                code.dcmpl();
            }
            generateZeroComparison(code, binExpr.getOp());
        } else if (isBigInteger(leftType) || isBigInteger(rightType)) {
            for (ISwc4jAstExpr expr : List.of(binExpr.getLeft(), binExpr.getRight())) {
                ArithmeticUtils.convertOperand(compiler, code, classWriter, expr,
                        compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null),
                        ConstantJavaType.LJAVA_MATH_BIGINTEGER);
            }
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_MATH_BIGINTEGER,
                    ConstantJavaMethod.METHOD_COMPARE_TO, "(Ljava/math/BigInteger;)I"));
            generateZeroComparison(code, binExpr.getOp());
        } else {
            generatePrimitiveComparison(code, classWriter, binExpr, TypeResolver.getWidenedType(leftType, rightType));
        }
    }

    private void generateZeroComparison(CodeBuilder code, Swc4jAstBinaryOp op) {
        List<Integer> branches = List.of(code.getCurrentOffset());
        switch (op) {
            case EqEq, EqEqEq -> code.ifne(0);
            case NotEq, NotEqEq -> code.ifeq(0);
            case Lt -> code.ifge(0);
            case LtEq -> code.ifgt(0);
            case Gt -> code.ifle(0);
            default -> code.iflt(0);
        }
        ConditionUtils.generateBoolean(code, branches);
    }

    /**
     * Infer the type of a binary expression.
     *
     * @param binExpr the binary expression
     * @return the descriptor, or null for a null
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public String inferType(Swc4jAstBinExpr binExpr) throws Swc4jByteCodeCompilerException {
        switch (binExpr.getOp()) {
            case EqEq, EqEqEq, NotEq, NotEqEq, Lt, LtEq, Gt, GtEq, InstanceOf, In -> {
                return ConstantJavaType.ABBR_BOOLEAN;
            }
            default -> {
            }
        }
        TypeResolver typeResolver = compiler.getTypeResolver();
        String leftType = typeResolver.inferTypeFromExpr(binExpr.getLeft());
        String rightType = typeResolver.inferTypeFromExpr(binExpr.getRight());
        switch (binExpr.getOp()) {
            case LogicalAnd, LogicalOr -> {
                return isBoolean(leftType) && isBoolean(rightType)
                        ? ConstantJavaType.ABBR_BOOLEAN : typeResolver.getCommonType(leftType, rightType);
            }
            case NullishCoalescing -> {
                return leftType != null && TypeConversionUtils.isPrimitiveType(leftType)
                        && (rightType == null || !TypeConversionUtils.isPrimitiveType(rightType))
                        ? leftType : typeResolver.getCommonType(leftType, rightType);
            }
            default -> {
                return ArithmeticUtils.getResultType(compiler, binExpr.getOp(), leftType, rightType);
            }
        }
    }

    private boolean isNumeric(String type) {
        return type != null && (ArithmeticUtils.isErased(compiler, type) || isBigInteger(type)
                || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type)));
    }
}
