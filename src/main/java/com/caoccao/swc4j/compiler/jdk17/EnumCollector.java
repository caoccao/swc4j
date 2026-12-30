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


package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstTsEnumMemberId;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsEnumDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsEnumMember;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConstantUtils;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.JsNumberUtils;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

/**
 * Collects the enums of the program with the values of their members, which are constant expressions.
 */
public final class EnumCollector {
    private final ByteCodeCompiler compiler;

    /**
     * Constructs an EnumCollector with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public EnumCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private static void addMethod(
            JavaTypeInfo typeInfo, String name, String paramDescriptor, String returnDescriptor, boolean isStatic) {
        typeInfo.addMethod(name, new MethodInfo(
                name, "(" + paramDescriptor + ")" + returnDescriptor, returnDescriptor, isStatic, false));
    }

    /**
     * Convert a number to a 32-bit integer as the bitwise operators of JavaScript do.
     */
    private static int toInt32(double value) {
        return Double.isNaN(value) || Double.isInfinite(value) ? 0 : new BigDecimal(value).toBigInteger().intValue();
    }

    /**
     * Converts a TypeScript enum member name to the Java enum constant naming convention.
     * <p>
     * TypeScript {@code Up, Down} becomes Java {@code UP, DOWN}.
     *
     * @param tsName the TypeScript member name
     * @return the Java constant name
     */
    public static String toJavaConstantName(String tsName) {
        return JvmNameUtils.encode(tsName.toUpperCase(Locale.ROOT));
    }

    /**
     * Get the text of a constant in a concatenation.
     */
    private static String toText(Object value) {
        return value instanceof Double number
                ? JsNumberUtils.toString(number) : value.toString();
    }

    /**
     * Collect an enum with its members and its methods.
     *
     * @param declaration the declaration
     * @param enumDecl    the enum declaration
     * @throws Swc4jByteCodeCompilerException if a member is not valid
     */
    public void collect(DeclarationCollector.Declaration declaration, Swc4jAstTsEnumDecl enumDecl)
            throws Swc4jByteCodeCompilerException {
        String enumName = enumDecl.getId().getSym();
        String qualifiedName = declaration.getQualifiedName(enumName);
        if (enumDecl.getMembers().isEmpty()) {
            throw getException(enumDecl, "Empty enums are not supported");
        }
        Map<String, Object> enumValues = getEnumValues(enumDecl);
        JavaTypeInfo enumTypeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().registerEnum(qualifiedName, enumValues);
        // An enum member is a static field with the type of the enum
        String enumDescriptor = "L" + qualifiedName.replace('.', '/') + ";";
        Map<String, String> javaConstantNames = new LinkedHashMap<>();
        for (String memberName : enumValues.keySet()) {
            String javaConstantName = toJavaConstantName(memberName);
            String conflictingName = javaConstantNames.put(javaConstantName, memberName);
            if (conflictingName != null) {
                throw getException(enumDecl, "Enum members '" + conflictingName + "' and '" + memberName
                        + "' of enum " + enumName + " both map to the Java constant " + javaConstantName);
            }
            enumTypeInfo.addField(memberName, new FieldInfo(javaConstantName, enumDescriptor, true, Optional.empty(),
                    MemberAccess.PUBLIC, false, GenericTypeInfo.ofConstants(Set.of(
                    new GenericTypeInfo.EnumMember(enumDescriptor, memberName))), null, null));
        }
        enumTypeInfo.setExported(declaration.isExported());
        enumTypeInfo.addParentTypeInfo(new JavaTypeInfo("Enum", "java.lang", ConstantJavaType.JAVA_LANG_ENUM));
        // These methods are generated for each enum
        String valueDescriptor = enumValues.values().iterator().next() instanceof String
                ? ConstantJavaType.LJAVA_LANG_STRING : ConstantJavaType.ABBR_INTEGER;
        addMethod(enumTypeInfo, "fromValue", valueDescriptor, enumDescriptor, true);
        addMethod(enumTypeInfo, ConstantJavaMethod.METHOD_GET_VALUE, "", valueDescriptor, false);
        addMethod(enumTypeInfo, ConstantJavaMethod.METHOD_VALUE_OF, ConstantJavaType.LJAVA_LANG_STRING, enumDescriptor, true);
        addMethod(enumTypeInfo, ConstantJavaMethod.METHOD_VALUES, "", ConstantJavaType.ARRAY_PREFIX + enumDescriptor, true);
    }

    /**
     * Evaluate the constant expression of a member with the rules of JavaScript.
     *
     * @return a Double or a String
     */
    private Object evaluate(ISwc4jAstExpr expr, String enumName, Map<String, Object> members)
            throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return evaluate(parenExpr.getExpr(), enumName, members);
        } else if (expr instanceof Swc4jAstStr str) {
            return str.getValue();
        } else if (expr instanceof Swc4jAstTpl tpl && tpl.getExprs().isEmpty() && tpl.getQuasis().size() == 1) {
            return tpl.getQuasis().get(0).getCooked().orElse("");
        } else if (expr instanceof Swc4jAstNumber number) {
            BigDecimal value = ConstantUtils.getNumber(number);
            return value == null ? number.getValue() : value.doubleValue();
        } else if (expr instanceof Swc4jAstUnaryExpr unaryExpr) {
            return evaluateUnaryExpression(unaryExpr, enumName, members);
        } else if (expr instanceof Swc4jAstBinExpr binExpr) {
            return evaluateBinaryExpression(binExpr, enumName, members);
        }
        String memberName = null;
        if (expr instanceof Swc4jAstIdent ident) {
            memberName = ident.getSym();
        } else if (expr instanceof Swc4jAstMemberExpr memberExpr && memberExpr.getObj() instanceof Swc4jAstIdent ident
                && ident.getSym().equals(enumName)) {
            memberName = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        }
        if (memberName == null) {
            throw getException(expr, "Unsupported expression in enum initializer: "
                    + AstUtils.getSourceText(compiler, expr) + ". Only constant expressions (literals, arithmetic, "
                    + "bitwise, and references to previous members) are supported.");
        }
        Object value = members.get(memberName);
        if (value == null) {
            throw getException(expr, "Cannot reference enum member '" + memberName + "' before it is defined. "
                    + "Enum members can only reference previously defined members.");
        }
        return value instanceof Integer number ? (Object) number.doubleValue() : value;
    }

    private Object evaluateBinaryExpression(Swc4jAstBinExpr binExpr, String enumName, Map<String, Object> members)
            throws Swc4jByteCodeCompilerException {
        Swc4jAstBinaryOp op = binExpr.getOp();
        Object leftValue = evaluate(binExpr.getLeft(), enumName, members);
        Object rightValue = evaluate(binExpr.getRight(), enumName, members);
        if (op == Swc4jAstBinaryOp.Add && (leftValue instanceof String || rightValue instanceof String)) {
            return toText(leftValue) + toText(rightValue);
        }
        double left = getNumber(binExpr.getLeft(), leftValue);
        double right = getNumber(binExpr.getRight(), rightValue);
        if ((op == Swc4jAstBinaryOp.Div || op == Swc4jAstBinaryOp.Mod) && right == 0) {
            throw getException(binExpr, "Division by zero in enum initializer");
        }
        return switch (op) {
            case Add -> left + right;
            case Sub -> left - right;
            case Mul -> left * right;
            case Div -> left / right;
            case Mod -> left % right;
            case Exp -> Math.pow(left, right);
            case BitAnd -> (double) (toInt32(left) & toInt32(right));
            case BitOr -> (double) (toInt32(left) | toInt32(right));
            case BitXor -> (double) (toInt32(left) ^ toInt32(right));
            case LShift -> (double) (toInt32(left) << toInt32(right));
            case RShift -> (double) (toInt32(left) >> toInt32(right));
            // The result is unsigned
            case ZeroFillRShift -> (double) (Integer.toUnsignedLong(toInt32(left)) >>> (toInt32(right) & 31));
            default -> throw getException(binExpr,
                    "Unsupported binary operator '" + op.getName() + "' in enum initializer. "
                            + "Only arithmetic (+, -, *, /, %, **) and bitwise (&, |, ^, <<, >>, >>>) operators "
                            + "are supported.");
        };
    }

    private Object evaluateUnaryExpression(Swc4jAstUnaryExpr unaryExpr, String enumName, Map<String, Object> members)
            throws Swc4jByteCodeCompilerException {
        double value = getNumber(unaryExpr.getArg(), evaluate(unaryExpr.getArg(), enumName, members));
        return switch (unaryExpr.getOp()) {
            case Minus -> -value;
            case Plus -> value;
            case Tilde -> (double) ~toInt32(value);
            default -> throw getException(unaryExpr, "Unsupported unary operator '" + unaryExpr.getOp().getName()
                    + "' in enum initializer. Only -, +, and ~ are supported.");
        };
    }

    /**
     * Get the values of the members.
     *
     * @return the values by member name, which are all Integers or all Strings
     */
    private Map<String, Object> getEnumValues(Swc4jAstTsEnumDecl enumDecl) throws Swc4jByteCodeCompilerException {
        Map<String, Object> enumValues = new LinkedHashMap<>();
        Object previousValue = null;
        for (Swc4jAstTsEnumMember member : enumDecl.getMembers()) {
            ISwc4jAstTsEnumMemberId memberId = member.getId();
            String memberName = memberId instanceof Swc4jAstIdent ident ? ident.getSym()
                    : memberId instanceof Swc4jAstStr str ? str.getValue() : memberId.toString();
            Object value;
            if (member.getInit().isPresent()) {
                value = evaluate(member.getInit().get(), enumDecl.getId().getSym(), enumValues);
            } else if (previousValue instanceof String) {
                throw getException(member, "String enum members must have explicit values");
            } else {
                value = previousValue == null ? 0.0 : ((Integer) previousValue).doubleValue() + 1;
            }
            if (value instanceof Double number) {
                // An int is the only number that the generated class can store. -0 is 0.
                if (number != number.intValue()) {
                    throw getException(member, "The value " + toText(number) + " of the enum member " + memberName
                            + " is not an int. Enum values must be integers or strings.");
                }
                value = number.intValue();
            }
            if (previousValue != null && previousValue.getClass() != value.getClass()) {
                throw getException(member,
                        "Heterogeneous enums (mixed numeric and string values) are not supported");
            }
            if (enumValues.putIfAbsent(memberName, value) != null) {
                throw getException(member, "Duplicate enum member " + memberName);
            }
            previousValue = value;
        }
        return enumValues;
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private double getNumber(ISwc4jAstExpr expr, Object value) throws Swc4jByteCodeCompilerException {
        if (value instanceof Double number) {
            return number;
        }
        throw getException(expr, "A number is required in this enum initializer: "
                + AstUtils.getSourceText(compiler, expr));
    }
}
