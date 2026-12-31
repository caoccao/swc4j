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

import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.Objects;

/**
 * The arithmetic of the binary operators and of the compound assignments, which are the same operations on the
 * same types.
 */
public final class ArithmeticUtils {
    private static final String BIG_INTEGER_OPERATION = "(Ljava/math/BigInteger;)Ljava/math/BigInteger;";
    private static final String NUMBER_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils";
    private static final String OBJECT_OPERATION = "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;";

    private ArithmeticUtils() {
    }

    private static void checkOperand(
            ByteCodeCompiler compiler,
            ISwc4jAst ast,
            Swc4jAstBinaryOp op,
            String type,
            String leftType,
            String rightType) throws Swc4jByteCodeCompilerException {
        if (type != null && !isErased(compiler, type) && !isBigInteger(type)
                && !TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(type))) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Operator " + op.getName() + " cannot be applied to "
                            + TypeConversionUtils.descriptorToTypeName(leftType) + " and "
                            + TypeConversionUtils.descriptorToTypeName(rightType));
        }
    }

    /**
     * Convert the value on the stack to an operand.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param fromType    the type of the value
     * @param toType      the type of the operand
     * @throws Swc4jByteCodeCompilerException if the value is not a number
     */
    public static void convertOperand(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String fromType,
            String toType) throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(toType)) {
            ValueConversionUtils.convert(compiler, code, classWriter, ast, fromType, toType);
            return;
        }
        if (ConstantJavaType.LJAVA_LANG_BOOLEAN.equals(fromType)) {
            TypeConversionUtils.unboxWrapperType(code, classWriter, fromType);
            fromType = ConstantJavaType.ABBR_INTEGER;
        } else if (ConstantJavaType.ABBR_BOOLEAN.equals(fromType)) {
            fromType = ConstantJavaType.ABBR_INTEGER;
        }
        if (ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(toType)
                && TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(fromType))) {
            ValueConversionUtils.convert(compiler, code, classWriter, ast, fromType, ConstantJavaType.ABBR_LONG);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.JAVA_MATH_BIGINTEGER, ConstantJavaMethod.METHOD_VALUE_OF,
                    ConstantJavaDescriptor.J__LJAVA_MATH_BIGINTEGER));
            return;
        }
        ValueConversionUtils.convert(compiler, code, classWriter, ast, fromType, toType);
    }

    /**
     * Convert the value on the stack to an operand of a bit operator. A number with a fraction is truncated modulo 2 to the
     * power of 32.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param fromType    the type of the value
     * @throws Swc4jByteCodeCompilerException if the value is not a number
     */
    public static void convertToInt32(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String fromType)
            throws Swc4jByteCodeCompilerException {
        if (isErased(compiler, fromType)) {
            // The value can have a fraction or be larger than an integer
            convertOperand(compiler, code, classWriter, ast, fromType, ConstantJavaType.LJAVA_LANG_OBJECT);
            code.invokestatic(
                    classWriter.getConstantPool().addMethodRef(NUMBER_API_UTILS, "toInt32", "(Ljava/lang/Object;)I"));
        } else if (isFloatingPoint(fromType)) {
            convertOperand(compiler, code, classWriter, ast, fromType, ConstantJavaType.ABBR_DOUBLE);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(NUMBER_API_UTILS, "toInt32", "(D)I"));
        } else {
            convertOperand(compiler, code, classWriter, ast, fromType, ConstantJavaType.ABBR_INTEGER);
        }
    }

    private static void generateBigIntegerOperation(CodeBuilder code, ClassWriter classWriter, Swc4jAstBinaryOp op) {
        if (op == Swc4jAstBinaryOp.Exp || isShift(op)) {
            // The number of bits of the result is checked at runtime
            code.invokestatic(classWriter.getConstantPool().addMethodRef(NUMBER_API_UTILS,
                    op == Swc4jAstBinaryOp.Exp ? "power" : op == Swc4jAstBinaryOp.LShift ? "shiftLeft" : "shiftRight",
                    "(Ljava/math/BigInteger;Ljava/lang/Object;)Ljava/math/BigInteger;"));
            return;
        }
        String methodName = switch (op) {
            case Add -> ConstantJavaMethod.METHOD_ADD;
            case Sub -> ConstantJavaMethod.METHOD_SUBTRACT;
            case Mul -> ConstantJavaMethod.METHOD_MULTIPLY;
            case Div -> ConstantJavaMethod.METHOD_DIVIDE;
            case Mod -> ConstantJavaMethod.METHOD_REMAINDER;
            case BitAnd -> ConstantJavaMethod.METHOD_AND;
            case BitOr -> ConstantJavaMethod.METHOD_OR;
            default -> ConstantJavaMethod.METHOD_XOR;
        };
        code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                ConstantJavaType.JAVA_MATH_BIGINTEGER, methodName, BIG_INTEGER_OPERATION));
    }

    /**
     * Generate an operation, whose left operand is on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param op          the operator
     * @param leftType    the type of the left operand on the stack
     * @param rightExpr   the right operand
     * @return the type of the result on the stack
     * @throws Swc4jByteCodeCompilerException if the operator does not apply to the types
     */
    public static String generateOperation(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            Swc4jAstBinaryOp op,
            String leftType,
            ISwc4jAstExpr rightExpr) throws Swc4jByteCodeCompilerException {
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(rightExpr);
        ISwc4jAstExpr leftExpr = ast instanceof Swc4jAstBinExpr binExpr ? binExpr.getLeft() : null;
        String resultType = getResultType(compiler, op,
                getBitOperandType(op, leftExpr, leftType, rightExpr, rightType),
                getBitOperandType(op, rightExpr, rightType, leftExpr, leftType));
        // The operands of bit operators are integers of 32 bits, whatever the result is
        boolean isNumberOfBits = isBitwise(op) && ConstantJavaType.ABBR_DOUBLE.equals(resultType);
        String leftOperandType = isNumberOfBits ? ConstantJavaType.ABBR_INTEGER : getOperandType(op, resultType);
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(resultType)) {
            StringApiUtils.convertToString(code, classWriter, leftType);
            StringApiUtils.convertToString(code, classWriter,
                    compiler.getExpressionProcessor().generateValue(code, classWriter, rightExpr, null));
            code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_CONCAT,
                    ConstantJavaDescriptor.LJAVA_LANG_STRING__LJAVA_LANG_STRING));
            return resultType;
        }
        checkOperand(compiler, ast, op, getValueType(compiler, leftType), leftType, rightType);
        checkOperand(compiler, ast, op, getValueType(compiler, rightType), leftType, rightType);
        if (isBigInteger(leftType) && isFloatingPoint(rightType)
                || isBigInteger(rightType) && isFloatingPoint(leftType)) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Operator " + op.getName() + " cannot be applied to a BigInt and a floating-point number, "
                            + "because the fraction would be lost. Convert one of them explicitly");
        }
        if (isNumberOfBits) {
            convertToInt32(compiler, code, classWriter, ast, leftType);
        } else {
            convertOperand(compiler, code, classWriter, ast, leftType, leftOperandType);
        }
        boolean isCount = isBigInteger(resultType) && (isShift(op) || op == Swc4jAstBinaryOp.Exp);
        String rightOperandType = ConstantJavaType.LJAVA_LANG_OBJECT.equals(resultType) || isCount
                ? ConstantJavaType.LJAVA_LANG_OBJECT : isShift(op) ? ConstantJavaType.ABBR_INTEGER : leftOperandType;
        String rightValueType = compiler.getExpressionProcessor().generateValue(code, classWriter, rightExpr, null);
        if (isBitwise(op) && ConstantJavaType.ABBR_INTEGER.equals(rightOperandType)) {
            convertToInt32(compiler, code, classWriter, rightExpr, rightValueType);
        } else {
            convertOperand(compiler, code, classWriter, rightExpr, rightValueType, rightOperandType);
        }
        if (isBigInteger(resultType)) {
            generateBigIntegerOperation(code, classWriter, op);
        } else if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(resultType)) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    NUMBER_API_UTILS, getObjectMethodName(op), OBJECT_OPERATION));
        } else {
            generatePrimitiveOperation(code, classWriter, op, leftOperandType);
            if (isNumberOfBits) {
                if (op == Swc4jAstBinaryOp.ZeroFillRShift) {
                    code.invokestatic(classWriter.getConstantPool().addMethodRef(
                            ConstantJavaType.JAVA_LANG_INTEGER, "toUnsignedLong", "(I)J"));
                    code.l2d();
                } else {
                    code.i2d();
                }
            }
        }
        return resultType;
    }

    private static void generatePrimitiveOperation(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstBinaryOp op, String type) {
        switch (type) {
            case ConstantJavaType.ABBR_LONG -> {
                switch (op) {
                    case Add -> code.ladd();
                    case Sub -> code.lsub();
                    case Mul -> code.lmul();
                    case Div -> code.ldiv();
                    case Mod -> code.lrem();
                    case BitAnd -> code.land();
                    case BitOr -> code.lor();
                    case BitXor -> code.lxor();
                    case LShift -> code.lshl();
                    case RShift -> code.lshr();
                    default -> code.lushr();
                }
            }
            case ConstantJavaType.ABBR_FLOAT -> {
                switch (op) {
                    case Add -> code.fadd();
                    case Sub -> code.fsub();
                    case Mul -> code.fmul();
                    case Div -> code.fdiv();
                    default -> code.frem();
                }
            }
            case ConstantJavaType.ABBR_DOUBLE -> {
                switch (op) {
                    case Add -> code.dadd();
                    case Sub -> code.dsub();
                    case Mul -> code.dmul();
                    case Div -> code.ddiv();
                    case Mod -> code.drem();
                    default -> code.invokestatic(classWriter.getConstantPool().addMethodRef(
                            ConstantJavaType.JAVA_LANG_MATH, ConstantJavaMethod.METHOD_POW,
                            ConstantJavaDescriptor.D_D__D));
                }
            }
            default -> {
                switch (op) {
                    case Add -> code.iadd();
                    case Sub -> code.isub();
                    case Mul -> code.imul();
                    case Div -> code.idiv();
                    case Mod -> code.irem();
                    case BitAnd -> code.iand();
                    case BitOr -> code.ior();
                    case BitXor -> code.ixor();
                    case LShift -> code.ishl();
                    case RShift -> code.ishr();
                    default -> code.iushr();
                }
            }
        }
    }

    /**
     * Get the type that an operand has for a bit operator. A literal such as {@code 0xffffffff} is a number for it, unless
     * the program calculates with a declared long.
     */
    private static String getBitOperandType(
            Swc4jAstBinaryOp op, ISwc4jAstExpr expr, String type, ISwc4jAstExpr otherExpr, String otherType) {
        return isBitwise(op) && isLongLiteral(expr, type) && (isLongLiteral(otherExpr, otherType) || otherType == null
                || !ConstantJavaType.ABBR_LONG.equals(TypeConversionUtils.getPrimitiveType(otherType)))
                ? ConstantJavaType.ABBR_DOUBLE : type;
    }

    private static String getObjectMethodName(Swc4jAstBinaryOp op) {
        return switch (op) {
            case Add -> "add";
            case Sub -> "subtract";
            case Mul -> "multiply";
            case Div -> "divide";
            case Mod -> "remainder";
            case Exp -> "power";
            case BitAnd -> "and";
            case BitOr -> "or";
            case BitXor -> "xor";
            case LShift -> "shiftLeft";
            case RShift -> "shiftRight";
            default -> "shiftRightUnsigned";
        };
    }

    private static String getOperandType(Swc4jAstBinaryOp op, String resultType) {
        return op == Swc4jAstBinaryOp.Exp && TypeConversionUtils.isPrimitiveType(resultType)
                ? ConstantJavaType.ABBR_DOUBLE : resultType;
    }

    /**
     * Get the type of the result of an operation.
     *
     * @param compiler  the compiler
     * @param op        the operator
     * @param leftType  the type of the left operand, or null for a null
     * @param rightType the type of the right operand, or null for a null
     * @return the descriptor, which is the one of Object if a type is known at runtime only
     */
    public static String getResultType(ByteCodeCompiler compiler, Swc4jAstBinaryOp op, String leftType, String rightType) {
        String leftValueType = getValueType(compiler, leftType);
        String rightValueType = getValueType(compiler, rightType);
        if (!Objects.equals(leftType, leftValueType) || !Objects.equals(rightType, rightValueType)) {
            return getResultType(compiler, op, leftValueType, rightValueType);
        }
        if (op == Swc4jAstBinaryOp.Add && (ConstantJavaType.LJAVA_LANG_STRING.equals(leftType)
                || ConstantJavaType.LJAVA_LANG_STRING.equals(rightType))) {
            return ConstantJavaType.LJAVA_LANG_STRING;
        }
        if (isShift(op)) {
            if (isBigInteger(leftType)) {
                return leftType;
            }
            if (isErased(compiler, leftType)) {
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            return ConstantJavaType.ABBR_LONG.equals(TypeConversionUtils.getPrimitiveType(leftType))
                    ? ConstantJavaType.ABBR_LONG : isFloatingPoint(leftType) || isFloatingPoint(rightType)
                    ? ConstantJavaType.ABBR_DOUBLE : ConstantJavaType.ABBR_INTEGER;
        }
        if (isErased(compiler, leftType) || isErased(compiler, rightType)) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        if (op == Swc4jAstBinaryOp.Exp) {
            return isBigInteger(leftType) ? leftType : ConstantJavaType.ABBR_DOUBLE;
        }
        if (isBigInteger(leftType) || isBigInteger(rightType)) {
            return ConstantJavaType.LJAVA_MATH_BIGINTEGER;
        }
        String type = TypeResolver.getWidenedType(leftType, rightType);
        // A calculation with a number has a number as its result
        return !isBitwise(op) || ConstantJavaType.ABBR_LONG.equals(type) ? type
                : isFloatingPoint(type) ? ConstantJavaType.ABBR_DOUBLE : ConstantJavaType.ABBR_INTEGER;
    }

    /**
     * Get the type of the result of an operation.
     *
     * @param compiler  the compiler
     * @param op        the operator
     * @param leftExpr  the left operand
     * @param rightExpr the right operand
     * @return the descriptor, which is the one of Object if a type is known at runtime only
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static String getResultType(
            ByteCodeCompiler compiler, Swc4jAstBinaryOp op, ISwc4jAstExpr leftExpr, ISwc4jAstExpr rightExpr)
            throws Swc4jByteCodeCompilerException {
        String leftType = compiler.getTypeResolver().inferTypeFromExpr(leftExpr);
        String rightType = compiler.getTypeResolver().inferTypeFromExpr(rightExpr);
        return getResultType(compiler, op, getBitOperandType(op, leftExpr, leftType, rightExpr, rightType),
                getBitOperandType(op, rightExpr, rightType, leftExpr, leftType));
    }

    /**
     * Get the type that an operand has in a calculation, which is the type of the value for a member of an enum.
     *
     * @param compiler the compiler
     * @param type     the type descriptor or null
     * @return the type descriptor or null
     */
    public static String getValueType(ByteCodeCompiler compiler, String type) {
        String enumValueType = type == null ? null : ValueConversionUtils.getEnumValueType(compiler, type);
        return enumValueType == null ? type : enumValueType;
    }

    private static boolean isBigInteger(String type) {
        return ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(type);
    }

    /**
     * Is an operator one of the bit operators, which calculate with integers.
     *
     * @param op the operator
     * @return true : yes, false : no
     */
    public static boolean isBitwise(Swc4jAstBinaryOp op) {
        return isShift(op) || op == Swc4jAstBinaryOp.BitAnd
                || op == Swc4jAstBinaryOp.BitOr || op == Swc4jAstBinaryOp.BitXor;
    }

    /**
     * Tell if a value of a type can be a number, but which one is known at runtime only.
     *
     * @param compiler the compiler
     * @param type     the type, or null for a null
     * @return true for Object, Number and the other super types of the wrapper types
     */
    public static boolean isErased(ByteCodeCompiler compiler, String type) {
        return type == null || TypeConversionUtils.isObjectDescriptor(type)
                && !ConstantJavaType.LJAVA_LANG_INTEGER.equals(type)
                && ClassHierarchyUtils.isAssignable(compiler, ConstantJavaType.LJAVA_LANG_INTEGER, type);
    }

    /**
     * Check if a type is a floating-point type.
     *
     * @param type the type descriptor or null
     * @return true for float, double and their wrapper types
     */
    public static boolean isFloatingPoint(String type) {
        String primitiveType = type == null ? null : TypeConversionUtils.getPrimitiveType(type);
        return ConstantJavaType.ABBR_FLOAT.equals(primitiveType) || ConstantJavaType.ABBR_DOUBLE.equals(primitiveType);
    }

    private static boolean isLongLiteral(ISwc4jAstExpr expr, String type) {
        return expr != null && ConstantJavaType.ABBR_LONG.equals(type)
                && ConstantUtils.getNumber(AstUtils.stripParentheses(expr)) != null;
    }

    private static boolean isShift(Swc4jAstBinaryOp op) {
        return op == Swc4jAstBinaryOp.LShift || op == Swc4jAstBinaryOp.RShift || op == Swc4jAstBinaryOp.ZeroFillRShift;
    }

    /**
     * Is nothing known about a value. An object type and a union have the descriptor of Object, too, but their members are
     * known.
     *
     * @param compiler the compiler
     * @param type     the type
     * @return true : yes, false : no
     */
    public static boolean isUnknown(ByteCodeCompiler compiler, GenericTypeInfo.ElementType type) {
        return isErased(compiler, type.type())
                && (type.genericTypeInfo() == null || type.isKind(GenericTypeInfo.Kind.NEVER));
    }
}
