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

import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnType;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConditionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ErrorApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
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

    /**
     * Get the operand of a comparison {@code typeof x === "undefined"}.
     *
     * @return the operand of typeof or null if the comparison is another one
     */
    private static ISwc4jAstExpr getUndefinedTest(ISwc4jAstExpr expr, ISwc4jAstExpr otherExpr) {
        return AstUtils.stripParentheses(expr) instanceof Swc4jAstUnaryExpr unaryExpr
                && unaryExpr.getOp() == Swc4jAstUnaryOp.TypeOf
                && ConstantJavaType.TYPEOF_UNDEFINED.equals(LiteralUtils.getConstant(otherExpr))
                ? unaryExpr.getArg() : null;
    }

    private static boolean isBigInteger(String type) {
        return ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(type);
    }

    private static boolean isBoolean(String type) {
        return ConstantJavaType.ABBR_BOOLEAN.equals(type) || ConstantJavaType.LJAVA_LANG_BOOLEAN.equals(type);
    }

    /**
     * Do the values of the operands decide which operation the operator is.
     */
    private static boolean isCalculation(Swc4jAstBinaryOp op) {
        return switch (op) {
            case In, InstanceOf -> false;
            default -> true;
        };
    }

    private static boolean isPlainText(String type) {
        return type == null || ConstantJavaType.LJAVA_LANG_STRING.equals(type);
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
        boolean isEntered = isCalculation(binExpr.getOp())
                && TypeGuardUtils.enterOperands(compiler, binExpr.getLeft(), binExpr.getRight());
        switch (binExpr.getOp()) {
            case EqEq, EqEqEq, NotEq, NotEqEq -> generateEquality(code, classWriter, binExpr);
            case Lt, LtEq, Gt, GtEq -> generateRelation(code, classWriter, binExpr);
            case LogicalAnd, LogicalOr -> generateLogical(code, classWriter, binExpr, returnTypeInfo);
            case NullishCoalescing -> generateNullishCoalescing(code, classWriter, binExpr, returnTypeInfo);
            case In -> generateIn(code, classWriter, binExpr);
            case InstanceOf -> generateInstanceOf(code, classWriter, binExpr);
            default -> generateArithmetic(code, classWriter, binExpr, returnTypeInfo);
        }
        if (isEntered) {
            TypeGuardUtils.exit(compiler);
        }
    }

    private void generateArithmetic(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBinExpr binExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String resultType =
                ArithmeticUtils.getResultType(compiler, binExpr.getOp(), binExpr.getLeft(), binExpr.getRight());
        // A value of an unknown type is a string if the surroundings want a string
        boolean isString = ConstantJavaType.LJAVA_LANG_STRING.equals(resultType)
                || ConstantJavaType.LJAVA_LANG_OBJECT.equals(resultType)
                && returnTypeInfo != null && returnTypeInfo.type() == ReturnType.STRING;
        if (binExpr.getOp() == Swc4jAstBinaryOp.Add && isString) {
            StringApiUtils.generateConcat(compiler, code, classWriter, binExpr.getLeft(), binExpr.getRight());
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
        ISwc4jAstExpr testedExpr = getUndefinedTest(binExpr.getLeft(), binExpr.getRight());
        testedExpr = testedExpr != null ? testedExpr : getUndefinedTest(binExpr.getRight(), binExpr.getLeft());
        if (testedExpr != null) {
            // The value of undefined is null
            if (ConstantJavaType.ABBR_VOID.equals(compiler.getTypeResolver().inferTypeFromExpr(testedExpr))) {
                compiler.getExpressionProcessor().generateDiscarded(code, classWriter, testedExpr);
                code.aconst_null();
            } else {
                generateObject(code, classWriter, testedExpr);
            }
            code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_OBJECTS, isEqual ? "isNull" : "nonNull",
                    "(Ljava/lang/Object;)Z"));
            return;
        }
        if (leftType != null && rightType != null
                && TypeConversionUtils.isPrimitiveType(leftType) && TypeConversionUtils.isPrimitiveType(rightType)) {
            generatePrimitiveComparison(code, classWriter, binExpr, TypeResolver.getWidenedType(leftType, rightType));
            return;
        }
        generateObject(code, classWriter, binExpr.getLeft());
        generateObject(code, classWriter, binExpr.getRight());
        if (isPlainText(leftType) && isPlainText(rightType)) {
            code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_OBJECTS, ConstantJavaMethod.METHOD_EQUALS,
                    "(Ljava/lang/Object;Ljava/lang/Object;)Z"));
        } else {
            // Numbers of different types can be equal, and a member of an enum is equal to its value
            boolean isStrict = binExpr.getOp() == Swc4jAstBinaryOp.EqEqEq || binExpr.getOp() == Swc4jAstBinaryOp.NotEqEq;
            code.invokestatic(cp.addMethodRef(NUMBER_API_UTILS, isStrict ? "isEqual" : "isLooselyEqual",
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
        if ((ISwc4jAst) binExpr.getLeft() instanceof Swc4jAstPrivateName privateName) {
            // Only the instances of the class that declares a private member have it
            String owner = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
            String name = MemberResolver.getPrivateName(privateName.getName());
            JavaTypeInfo typeInfo = owner == null
                    ? null : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
            if (typeInfo == null || typeInfo.getField(name) == null && typeInfo.getMethodOverloads(name).isEmpty()
                    && typeInfo.getProperty(name) == null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), binExpr,
                        "The class does not declare the private member " + name);
            }
            FieldInfo fieldInfo = typeInfo.getField(name);
            PropertyInfo propertyInfo = typeInfo.getProperty(name);
            MethodInfo methodInfo = propertyInfo == null ? null
                    : propertyInfo.getter() != null ? propertyInfo.getter() : propertyInfo.setter();
            boolean isStatic = fieldInfo != null ? fieldInfo.isStatic()
                    : methodInfo != null ? methodInfo.isStatic() : typeInfo.getMethodOverloads(name).get(0).isStatic();
            generateObject(code, classWriter, rightExpr);
            code.ldc(cp.addClass(owner));
            code.iconst(isStatic ? 1 : 0);
            code.invokestatic(cp.addMethodRef(
                    OBJECT_API_UTILS, "hasPrivateMember", "(Ljava/lang/Object;Ljava/lang/Class;Z)Z"));
            return;
        }
        if (TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(rightType))) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), rightExpr,
                    "The 'in' operator requires an object, but got: " + TypeConversionUtils.descriptorToTypeName(rightType));
        }
        generateObject(code, classWriter, binExpr.getLeft());
        generateObject(code, classWriter, rightExpr);
        code.invokestatic(cp.addMethodRef(
                OBJECT_API_UTILS, "hasMember", "(Ljava/lang/Object;Ljava/lang/Object;)Z"));
    }

    private void generateInstanceOf(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr)
            throws Swc4jByteCodeCompilerException {
        String qualifiedName = AstUtils.extractQualifiedName(binExpr.getRight());
        if (qualifiedName == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), binExpr.getRight(),
                    "Right operand of instanceof must be a type identifier, got: "
                            + AstUtils.getSourceText(compiler, binExpr.getRight()));
        }
        String internalName =
                compiler.getTypeResolver().resolveClass(binExpr.getRight(), qualifiedName).getInternalName();
        var cp = classWriter.getConstantPool();
        generateObject(code, classWriter, binExpr.getLeft());
        if (ErrorApiUtils.isJsError(internalName)) {
            // The exceptions of the JVM are errors, too
            code.ldc(cp.addClass(internalName));
            code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/ErrorApiUtils",
                    "isInstance", "(Ljava/lang/Object;Ljava/lang/Class;)Z"));
            return;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript() && !typeInfo.isInterface()) {
            code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "unwrap",
                    ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
        }
        code.instanceof_(cp.addClass(internalName));
    }

    private void generateLogical(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBinExpr binExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType type = inferElementType(binExpr);
        if (ConstantJavaType.ABBR_BOOLEAN.equals(type.type())
                || returnTypeInfo != null && returnTypeInfo.type() == ReturnType.BOOLEAN) {
            ConditionUtils.generateBoolean(code,
                    ConditionUtils.generateJump(compiler, code, classWriter, binExpr, false, false));
            return;
        }
        GenericTypeInfo.ElementType targetType = returnTypeInfo != null && returnTypeInfo.type() != ReturnType.VOID
                ? returnTypeInfo.toElementType() : type;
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
        convertOperand(code, classWriter, binExpr.getLeft(), leftType, targetType.type());
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, rightBranches);
        code.discardTo(code.getStackDepth() - 1);
        TypeGuardUtils.enter(
                compiler, binExpr.getLeft(), binExpr.getOp() == Swc4jAstBinaryOp.LogicalAnd, binExpr.getRight());
        try {
            generateOperand(code, classWriter, binExpr.getRight(), targetType);
        } finally {
            TypeGuardUtils.exit(compiler);
        }
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateNullishCoalescing(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstBinExpr binExpr, ReturnTypeInfo returnTypeInfo)
            throws Swc4jByteCodeCompilerException {
        // Both operands produce the type that the surroundings want, or their common type
        GenericTypeInfo.ElementType type = returnTypeInfo != null && returnTypeInfo.type() != ReturnType.VOID
                ? returnTypeInfo.toElementType() : inferElementType(binExpr);
        GenericTypeInfo.ElementType leftType = compiler.getTypeResolver().inferElementType(binExpr.getLeft());
        if (leftType.type() != null && TypeConversionUtils.isPrimitiveType(leftType.type())) {
            // A primitive is never null
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, binExpr.getLeft(), type.type(), type.genericTypeInfo());
            return;
        }
        GenericTypeInfo.ElementType referenceType = type.type() == null ? type
                : new GenericTypeInfo.ElementType(type.getBoxedType(), type.genericTypeInfo());
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, binExpr.getLeft(), referenceType.type(), referenceType.genericTypeInfo());
        code.dup();
        List<Integer> endBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.pop();
        compiler.getExpressionProcessor().generateOptionalValue(code, classWriter, binExpr.getRight(), referenceType);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateObject(CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        compiler.getExpressionProcessor().generateValue(code, classWriter, expr, ConstantJavaType.LJAVA_LANG_OBJECT);
    }

    private void generateOperand(
            CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr expr, GenericTypeInfo.ElementType targetType)
            throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(targetType.type())) {
            String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
            if (type != null && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))) {
                convertOperand(code, classWriter, expr,
                        compiler.getExpressionProcessor().generateValue(code, classWriter, expr, null), targetType.type());
                return;
            }
        }
        compiler.getExpressionProcessor().generateOptionalValue(code, classWriter, expr, targetType);
    }

    private void generatePrimitiveComparison(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstBinExpr binExpr,
            String type) throws Swc4jByteCodeCompilerException {
        for (ISwc4jAstExpr expr : List.of(binExpr.getLeft(), binExpr.getRight())) {
            String targetType = AstUtils.isStringLiteral(expr) ? ConstantJavaType.ABBR_CHARACTER : null;
            ArithmeticUtils.convertOperand(compiler, code, classWriter, expr,
                    compiler.getExpressionProcessor().generateValue(code, classWriter, expr, targetType), type);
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
        String leftOperandType = ArithmeticUtils.getValueType(
                compiler, compiler.getTypeResolver().inferTypeFromExpr(binExpr.getLeft()));
        String rightOperandType = ArithmeticUtils.getValueType(
                compiler, compiler.getTypeResolver().inferTypeFromExpr(binExpr.getRight()));
        String leftType = getRelationType(binExpr.getLeft(), leftOperandType, rightOperandType);
        String rightType = getRelationType(binExpr.getRight(), rightOperandType, leftOperandType);
        // Two strings are compared like in JavaScript, and an operand of an unknown type can be a string, too
        boolean isText = isPlainText(leftType) && (isPlainText(rightType) || ArithmeticUtils.isErased(compiler, rightType))
                || isPlainText(rightType) && ArithmeticUtils.isErased(compiler, leftType);
        if (!isText) {
            checkComparable(binExpr, leftType);
            checkComparable(binExpr, rightType);
        }
        boolean isMixed = isBigInteger(leftType) && ArithmeticUtils.isFloatingPoint(rightType)
                || isBigInteger(rightType) && ArithmeticUtils.isFloatingPoint(leftType);
        if (isText || isMixed || ArithmeticUtils.isErased(compiler, leftType)
                || ArithmeticUtils.isErased(compiler, rightType)) {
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
     * Get the type of an operand of a relation. A string with one character is a character next to another one.
     */
    private String getRelationType(ISwc4jAstExpr expr, String type, String otherType)
            throws Swc4jByteCodeCompilerException {
        return otherType != null && AstUtils.isStringLiteral(expr)
                && ConstantJavaType.ABBR_CHARACTER.equals(TypeConversionUtils.getPrimitiveType(otherType))
                && LiteralUtils.isConvertible(compiler, expr, ConstantJavaType.ABBR_CHARACTER)
                ? ConstantJavaType.ABBR_CHARACTER : type;
    }

    /**
     * Infer the type of a binary expression.
     *
     * @param binExpr the binary expression
     * @return the type, whose descriptor is null if it can only be null
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstBinExpr binExpr) throws Swc4jByteCodeCompilerException {
        boolean entered = TypeGuardUtils.enterOperands(compiler, binExpr.getLeft(), binExpr.getRight());
        try {
            return inferOperandType(binExpr);
        } finally {
            if (entered) {
                TypeGuardUtils.exit(compiler);
            }
        }
    }

    private GenericTypeInfo.ElementType inferOperandType(Swc4jAstBinExpr binExpr) throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        switch (binExpr.getOp()) {
            case EqEq, EqEqEq, NotEq, NotEqEq, Lt, LtEq, Gt, GtEq, InstanceOf, In -> {
                return new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_BOOLEAN, null);
            }
            case LogicalAnd, LogicalOr -> {
                GenericTypeInfo.ElementType type = typeResolver.inferCommonType(
                        new TypeResolver.Alternative(binExpr.getLeft(), null, false),
                        new TypeResolver.Alternative(binExpr.getRight(), binExpr.getLeft(),
                                binExpr.getOp() == Swc4jAstBinaryOp.LogicalAnd));
                return isBoolean(type.type())
                        ? new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_BOOLEAN, null) : type;
            }
            case NullishCoalescing -> {
                GenericTypeInfo.ElementType leftType = typeResolver.inferElementType(binExpr.getLeft());
                GenericTypeInfo.ElementType type = typeResolver.inferCommonType(
                        new TypeResolver.Alternative(binExpr.getLeft(), null, false),
                        new TypeResolver.Alternative(binExpr.getRight(), null, false));
                // A primitive is never null, so the right operand does not matter
                return leftType.type() != null && TypeConversionUtils.isPrimitiveType(leftType.type())
                        && !TypeConversionUtils.isPrimitiveType(String.valueOf(type.type())) ? leftType : type;
            }
            default -> {
                return new GenericTypeInfo.ElementType(ArithmeticUtils.getResultType(
                        compiler, binExpr.getOp(), binExpr.getLeft(), binExpr.getRight()), null);
            }
        }
    }
}
