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

import com.caoccao.swc4j.ast.clazz.Swc4jAstKeyValueProp;
import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstArrowExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstCondExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstFnExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSeqExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTpl;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsAsExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsConstAssertion;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsSatisfiesExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTsTypeAssertion;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBigInt;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBool;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNull;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.utils.JsNumberUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.math.BigInteger;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Decides which types a literal can get. The source code has no suffix such as {@code 1.5f}, so the type that is
 * expected decides.
 */
public final class LiteralUtils {
    /** A null switch label, distinct from an expression that could not be folded. */
    public static final Object NULL_CONSTANT = new Object();
    private LiteralUtils() {
    }

    /**
     * Get the value of a constant that a type can consist of.
     *
     * @param expr the expression
     * @return the string, the number as a BigDecimal, the boolean, or null if the expression is something else
     */
    public static Object getConstant(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstTpl template && template.getExprs().isEmpty()) {
            var text = template.getQuasis().get(0);
            return text.getCooked().orElse(text.getRaw());
        }
        if (innerExpr instanceof Swc4jAstStr str) {
            return str.getValue();
        }
        if (innerExpr instanceof Swc4jAstBool bool) {
            return bool.isValue();
        }
        BigDecimal number = ConstantUtils.getNumber(innerExpr);
        return number == null ? null : number.stripTrailingZeros();
    }

    /**
     * Get the value of an expression that always has the same one: a constant, or the name of a constant.
     *
     * @param compiler the compiler
     * @param expr     the expression
     * @return the string, the number as a BigDecimal, the boolean, the member of an enum, or null if the expression is
     * something else
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static Object getConstant(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        Object constant = getConstant(expr);
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (constant != null || !(innerExpr instanceof Swc4jAstIdent || innerExpr instanceof Swc4jAstMemberExpr)
                || compiler.getTypeResolver().isUndefined(innerExpr)) {
            return constant;
        }
        GenericTypeInfo typeInfo = compiler.getTypeResolver().inferGenericTypeInfo(innerExpr);
        Set<?> literals = typeInfo == null ? null : typeInfo.getLiterals();
        return literals != null && literals.size() == 1 && !typeInfo.isNullable() ? literals.iterator().next() : null;
    }

    /**
     * Resolve a value for a computed name without narrowing the declared type of the constant.
     *
     * @param compiler the compiler
     * @param expr the expression
     * @return the literal value or null if the expression is dynamic
     * @throws Swc4jByteCodeCompilerException if the expression is invalid
     */
    public static Object getConstantValue(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        return getConstantValue(compiler, expr, null);
    }

    /**
     * Resolve constant expressions in a switch label.
     *
     * @param compiler the compiler
     * @param expr the label
     * @return the constant or null if a value is only known at runtime
     * @throws Swc4jByteCodeCompilerException if the expression is invalid
     */
    public static Object getCaseConstant(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        return getConstantValue(compiler, expr, new IdentityHashMap<>());
    }

    private static Object getConstantValue(
            ByteCodeCompiler compiler, ISwc4jAstExpr expr, Map<ISwc4jAstExpr, Object> values)
            throws Swc4jByteCodeCompilerException {
        expr = AstUtils.stripParentheses(expr);
        // Keep the result of a shared initializer, including null while it is being evaluated.
        if (values != null && values.containsKey(expr)) {
            return values.get(expr);
        }
        if (values == null) {
            return compiler.getTypeResolver().resolveConstant(expr);
        }
        values.put(expr, null);
        Object value = evaluateConstant(compiler, expr, values);
        if (value instanceof BigDecimal number && (expr instanceof Swc4jAstIdent || expr instanceof Swc4jAstMemberExpr)) {
            value = convertNumber(number, primitiveType(compiler, expr), false);
        }
        values.put(expr, value);
        return value;
    }

    /**
     * Evaluate one constant after the caller has guarded against recursive initializers.
     *
     * @param compiler the compiler
     * @param expr the expression
     * @param values the values in this label, or null for a simple computed name
     * @return the literal value or null
     * @throws Swc4jByteCodeCompilerException if the expression is invalid
     */
    public static Object evaluateConstant(
            ByteCodeCompiler compiler, ISwc4jAstExpr expr, Map<ISwc4jAstExpr, Object> values)
            throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstTsConstAssertion assertion) {
            return getConstantValue(compiler, assertion.getExpr(), values);
        }
        boolean minus = expr instanceof Swc4jAstUnaryExpr unary && unary.getOp() == Swc4jAstUnaryOp.Minus;
        if ((minus ? AstUtils.stripParentheses(((Swc4jAstUnaryExpr) expr).getArg()) : expr)
                instanceof Swc4jAstBigInt literal) {
            var value = compiler.getBigIntLiteralProcessor().getSignedValue(literal);
            return minus ? value.negate() : value;
        }
        Object value = getConstant(compiler, expr);
        if (value != null) {
            return value;
        }
        if (values != null) {
            if (expr instanceof Swc4jAstNull || compiler.getTypeResolver().isUndefined(expr)) {
                return NULL_CONSTANT;
            }
            if (expr instanceof Swc4jAstTsAsExpr cast) {
                return castConstant(compiler, expr, cast.getExpr(), values);
            }
            if (expr instanceof Swc4jAstTsTypeAssertion cast) {
                return castConstant(compiler, expr, cast.getExpr(), values);
            }
            if (expr instanceof Swc4jAstTsSatisfiesExpr satisfies) {
                return getConstantValue(compiler, satisfies.getExpr(), values);
            }
            if (expr instanceof Swc4jAstBinExpr binary) {
                Object left = TypeGuardUtils.getValue(compiler, getConstantValue(compiler, binary.getLeft(), values));
                Object right = TypeGuardUtils.getValue(compiler, getConstantValue(compiler, binary.getRight(), values));
                return foldBinary(compiler, binary, left, right);
            }
            if (expr instanceof Swc4jAstUnaryExpr unary) {
                Object operand = TypeGuardUtils.getValue(compiler, getConstantValue(compiler, unary.getArg(), values));
                if (operand != null && unary.getOp() == Swc4jAstUnaryOp.Bang) {
                    return operand == NULL_CONSTANT || !TruthinessApiUtils.isTruthy(operand);
                }
                if (operand instanceof BigInteger integer) {
                    return switch (unary.getOp()) {
                        case Plus -> integer;
                        case Minus -> integer.negate();
                        case Tilde -> integer.not();
                        default -> null;
                    };
                }
                if (operand instanceof BigDecimal number) {
                    String type = primitiveType(compiler, unary);
                    return switch (unary.getOp()) {
                        case Plus -> number;
                        case Minus -> convertNumber(number.negate(), type, false);
                        case Tilde -> BigDecimal.valueOf(ConstantJavaType.ABBR_LONG.equals(type)
                                ? ~number.longValue() : ~NumberApiUtils.toInt32(number.doubleValue())).stripTrailingZeros();
                        default -> null;
                    };
                }
            }
            if (expr instanceof Swc4jAstTpl template) {
                StringBuilder text = new StringBuilder();
                for (int i = 0; i < template.getQuasis().size(); i++) {
                    var part = template.getQuasis().get(i);
                    text.append(part.getCooked().orElse(part.getRaw()));
                    if (i < template.getExprs().size()) {
                        var item = getConstantValue(compiler, template.getExprs().get(i), values);
                        if (item == null) {
                            return null;
                        }
                        text.append(constantText(compiler, template.getExprs().get(i), TypeGuardUtils.getValue(compiler, item)));
                    }
                }
                return text.toString();
            }
        }
        MemberResolver.ResolvedField field = null;
        // Look up a const object's selected property, then evaluate it in the same scope as
        // the object's initializer, even when the caller shadows names used by the property.
        ISwc4jAstExpr property = null;
        if (expr instanceof Swc4jAstMemberExpr member && ValueLocation.getClassReference(compiler, member.getObj()) == null) {
            property = getConstantProperty(compiler, member);
            if (property == null) {
                return null;
            }
            while (expr instanceof Swc4jAstMemberExpr part) {
                expr = part.getObj();
            }
        }
        if (expr instanceof Swc4jAstIdent ident) {
            var context = compiler.getMemory().getCompilationContext();
            if (context.getInferredType(ident.getSym(), null) != null) {
                var init = property == null ? context.getVariableDetails(ident.getSym()).constantExpr() : property;
                if (init == null) {
                    return null;
                }
                var table = context.getLocalVariableTable();
                var current = table.getScopes();
                var declaration = current.atDeclaration(ident.getSym());
                if (current == declaration) {
                    return getConstantValue(compiler, init, values);
                }
                table.setScopes(declaration);
                try {
                    return getConstantValue(compiler, init, values);
                } finally {
                    table.setScopes(current);
                }
            }
            field = compiler.getTypeResolver().findModuleVariable(ident.getSym());
        } else if (expr instanceof Swc4jAstMemberExpr member) {
            String name = compiler.getTypeResolver().extractMemberExprPropName(member);
            String owner = ValueLocation.getClassReference(compiler, member.getObj());
            if (name != null && owner != null) {
                field = compiler.getMemberResolver().findField(owner, name);
            }
        }
        if (field == null || !field.fieldInfo().isStatic() || !field.fieldInfo().isReadonly()) {
            return null;
        }
        if (field.fieldInfo().initializer().isPresent()) {
            // Static initializers see the declaring namespace and no locals of the caller.
            var memory = compiler.getMemory();
            String owner = field.owner();
            int separator = owner.lastIndexOf('/');
            memory.getScopedPackage().enterPackage(separator < 0 ? "" : owner.substring(0, separator).replace('/', '.'));
            memory.pushCompilationContext(true);
            try {
                return getConstantValue(compiler, property == null ? field.fieldInfo().initializer().get() : property, values);
            } finally {
                memory.popCompilationContext();
                memory.getScopedPackage().exitScope();
            }
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(field.owner().replace('/', '.'));
        if (clazz != null) {
            try {
                return ConstantValueReader.read(clazz.getField(field.fieldInfo().name()));
            } catch (NoSuchFieldException ignored) {
                // Only public fields of Java classes can supply constants.
            }
        }
        return null;
    }

    private static String primitiveType(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        return TypeConversionUtils.getPrimitiveType(compiler.getTypeResolver().inferTypeFromExpr(expr));
    }

    private static Object castConstant(ByteCodeCompiler compiler, ISwc4jAstExpr cast, ISwc4jAstExpr operand,
                                       Map<ISwc4jAstExpr, Object> values) throws Swc4jByteCodeCompilerException {
        Object value = getConstantValue(compiler, operand, values);
        return value instanceof BigDecimal number
                ? convertNumber(number, primitiveType(compiler, cast), ArithmeticUtils.isFloatingPoint(primitiveType(compiler, operand)))
                : value;
    }

    /** Apply the same narrowing, wrapping and rounding as the primitive JVM instructions. */
    private static BigDecimal convertNumber(BigDecimal number, String type, boolean fromFloatingPoint) {
        if (type == null) {
            return number;
        }
        if (ArithmeticUtils.isFloatingPoint(type)) {
            double value = ConstantJavaType.ABBR_FLOAT.equals(type) ? number.floatValue() : number.doubleValue();
            return Double.isFinite(value) ? BigDecimal.valueOf(value).stripTrailingZeros() : null;
        }
        int value = fromFloatingPoint ? (int) number.doubleValue() : number.intValue();
        return switch (type) {
            case ConstantJavaType.ABBR_BYTE -> BigDecimal.valueOf((byte) value);
            case ConstantJavaType.ABBR_SHORT -> BigDecimal.valueOf((short) value);
            case ConstantJavaType.ABBR_CHARACTER -> BigDecimal.valueOf((char) value);
            case ConstantJavaType.ABBR_INTEGER -> BigDecimal.valueOf(value);
            case ConstantJavaType.ABBR_LONG -> BigDecimal.valueOf(fromFloatingPoint ? (long) number.doubleValue() : number.longValue());
            default -> number;
        };
    }

    private static String constantText(ByteCodeCompiler compiler, ISwc4jAstExpr expr, Object value)
            throws Swc4jByteCodeCompilerException {
        if (value instanceof BigDecimal number) {
            String type = primitiveType(compiler, expr);
            if (ConstantJavaType.ABBR_LONG.equals(type)) {
                return Long.toString(number.longValue());
            }
            return ConstantJavaType.ABBR_FLOAT.equals(type)
                    ? JsNumberUtils.toString(number.floatValue()) : JsNumberUtils.toString(number.doubleValue());
        }
        return value == NULL_CONSTANT ? "null" : value.toString();
    }

    private static Object foldBinary(ByteCodeCompiler compiler, Swc4jAstBinExpr binary, Object left, Object right)
            throws Swc4jByteCodeCompilerException {
        if (left == null || right == null) {
            return null;
        }
        if (binary.getOp() == Swc4jAstBinaryOp.Add && (left instanceof String || right instanceof String)) {
            return constantText(compiler, binary.getLeft(), left) + constantText(compiler, binary.getRight(), right);
        }
        if (left instanceof BigInteger || right instanceof BigInteger) {
            if (left instanceof BigDecimal number && !ArithmeticUtils.isFloatingPoint(primitiveType(compiler, binary.getLeft()))) {
                left = number.toBigInteger();
            }
            if (right instanceof BigDecimal number && !ArithmeticUtils.isFloatingPoint(primitiveType(compiler, binary.getRight()))) {
                right = number.toBigInteger();
            }
            if (!(left instanceof BigInteger a && right instanceof BigInteger b)) {
                return null;
            }
            return switch (binary.getOp()) {
                case Add -> a.add(b);
                case Sub -> a.subtract(b);
                case Mul -> a.multiply(b);
                case BitAnd -> a.and(b);
                case BitOr -> a.or(b);
                case BitXor -> a.xor(b);
                case LShift -> NumberApiUtils.shiftLeft(a, b);
                case RShift -> NumberApiUtils.shiftRight(a, b);
                default -> null;
            };
        }
        if (!(left instanceof BigDecimal a && right instanceof BigDecimal b)) {
            return null;
        }
        String type = primitiveType(compiler, binary);
        if (ArithmeticUtils.isFloatingPoint(type)) {
            boolean single = ConstantJavaType.ABBR_FLOAT.equals(type);
            double x = single ? a.floatValue() : a.doubleValue();
            double y = single ? b.floatValue() : b.doubleValue();
            int bits = NumberApiUtils.toInt32(x);
            int distance = NumberApiUtils.toInt32(y);
            double result = switch (binary.getOp()) {
                case Add -> x + y;
                case Sub -> x - y;
                case Mul -> x * y;
                case BitAnd -> bits & distance;
                case BitOr -> bits | distance;
                case BitXor -> bits ^ distance;
                case LShift -> bits << distance;
                case RShift -> bits >> distance;
                case ZeroFillRShift -> Integer.toUnsignedLong(bits >>> distance);
                default -> Double.NaN;
            };
            if (single) {
                result = (float) result;
            }
            return Double.isFinite(result) ? BigDecimal.valueOf(result).stripTrailingZeros() : null;
        }
        boolean wide = ConstantJavaType.ABBR_LONG.equals(type);
        Long result = switch (binary.getOp()) {
            case Add -> a.longValue() + b.longValue();
            case Sub -> a.longValue() - b.longValue();
            case Mul -> a.longValue() * b.longValue();
            case BitAnd -> a.longValue() & b.longValue();
            case BitOr -> a.longValue() | b.longValue();
            case BitXor -> a.longValue() ^ b.longValue();
            case LShift -> wide ? a.longValue() << b.intValue() : a.intValue() << b.intValue();
            case RShift -> wide ? a.longValue() >> b.intValue() : a.intValue() >> b.intValue();
            case ZeroFillRShift -> wide ? a.longValue() >>> b.intValue() : a.intValue() >>> b.intValue();
            default -> null;
        };
        return result == null ? null : BigDecimal.valueOf(wide ? result : result.intValue()).stripTrailingZeros();
    }

    /** Follow nested properties only when the root of the literal is asserted as const. */
    private static ISwc4jAstExpr getConstantProperty(ByteCodeCompiler compiler, Swc4jAstMemberExpr member)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr initializer;
        if (member.getObj() instanceof Swc4jAstMemberExpr parent) {
            initializer = getConstantProperty(compiler, parent);
        } else if (member.getObj() instanceof Swc4jAstIdent ident) {
            var context = compiler.getMemory().getCompilationContext();
            if (context.getInferredType(ident.getSym(), null) != null) {
                initializer = context.getVariableDetails(ident.getSym()).constantExpr();
            } else {
                var source = compiler.getTypeResolver().findModuleVariable(ident.getSym());
                initializer = source != null && source.fieldInfo().isReadonly()
                        ? source.fieldInfo().initializer().orElse(null) : null;
            }
            if (!(initializer instanceof Swc4jAstTsConstAssertion assertion)) {
                return null;
            }
            initializer = assertion.getExpr();
        } else {
            return null;
        }
        String name = compiler.getTypeResolver().extractMemberExprPropName(member);
        if (name != null && initializer instanceof Swc4jAstObjectLit object) {
            for (int i = object.getProps().size() - 1; i >= 0; i--) {
                if (!(object.getProps().get(i) instanceof Swc4jAstKeyValueProp pair)) {
                    return null;
                }
                if (name.equals(AstUtils.extractPropertyName(pair.getKey()))) {
                    return pair.getValue();
                }
            }
        }
        return null;
    }

    /**
     * Is an expression a literal or a function that adopts the type that its surroundings want.
     *
     * @param expr the expression
     * @return true : yes, false : no
     */
    public static boolean isContextual(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        return innerExpr instanceof Swc4jAstArrayLit || innerExpr instanceof Swc4jAstObjectLit
                || innerExpr instanceof Swc4jAstArrowExpr || innerExpr instanceof Swc4jAstFnExpr;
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
        boolean isInteger = innerExpr instanceof Swc4jAstUnaryExpr unaryExpr && unaryExpr.getOp() == Swc4jAstUnaryOp.Tilde
                || innerExpr instanceof Swc4jAstBinExpr bitExpr && ArithmeticUtils.isBitwise(bitExpr.getOp())
                && bitExpr.getOp() != Swc4jAstBinaryOp.ZeroFillRShift;
        if (isInteger && ConstantJavaType.ABBR_DOUBLE.equals(compiler.getTypeResolver().inferTypeFromExpr(innerExpr))) {
            // The result of a bit operator is a number that always fits
            return ConstantJavaType.ABBR_INTEGER.equals(primitiveType) || ConstantJavaType.ABBR_LONG.equals(primitiveType);
        }
        if (innerExpr instanceof Swc4jAstNumber || innerExpr instanceof Swc4jAstUnaryExpr) {
            BigDecimal value = ConstantUtils.getNumber(innerExpr);
            return value != null && TypeConversionUtils.isNumericPrimitive(primitiveType)
                    && isInRange(value, primitiveType);
        }
        if (innerExpr instanceof Swc4jAstStr str) {
            return ConstantJavaType.ABBR_CHARACTER.equals(primitiveType) && str.getValue().length() == 1;
        }
        if (innerExpr instanceof Swc4jAstObjectLit objectLit) {
            return ClassHierarchyUtils.isAssignable(compiler, ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP, type)
                    || compiler.getObjectLiteralProcessor().isInstance(
                    objectLit, new GenericTypeInfo.ElementType(type, null));
        }
        if (innerExpr instanceof Swc4jAstArrowExpr || innerExpr instanceof Swc4jAstFnExpr) {
            var registry = compiler.getMemory().getScopedFunctionalInterfaceRegistry();
            List<String> paramTypes = registry.getParamTypes(type);
            return paramTypes != null && (compiler.getFunctionTypeResolver().getParameterCount(innerExpr) <= paramTypes.size()
                    || registry.getSamMethodInfo(TypeConversionUtils.descriptorToInternalName(type)).isVarArgs());
        }
        if (innerExpr instanceof Swc4jAstCondExpr condExpr) {
            return isFitting(compiler, condExpr.getCons(), type) && isFitting(compiler, condExpr.getAlt(), type);
        }
        if (innerExpr instanceof Swc4jAstBinExpr binExpr) {
            return switch (binExpr.getOp()) {
                case LogicalAnd, LogicalOr, NullishCoalescing -> !TypeConversionUtils.isPrimitiveType(type)
                        && isFitting(compiler, binExpr.getLeft(), type) && isFitting(compiler, binExpr.getRight(), type);
                default -> false;
            };
        }
        if (innerExpr instanceof Swc4jAstSeqExpr seqExpr && !seqExpr.getExprs().isEmpty()) {
            return isConvertible(compiler, seqExpr.getExprs().get(seqExpr.getExprs().size() - 1), type);
        }
        if (!(innerExpr instanceof Swc4jAstArrayLit arrayLit)) {
            return false;
        }
        if (!TypeConversionUtils.isArrayDescriptor(type)) {
            return ClassHierarchyUtils.isAssignable(compiler, ConstantJavaType.LJAVA_UTIL_ARRAYLIST, type);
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
     * Is an expression an array literal or an object literal without elements, which fits every element type.
     *
     * @param expr the expression
     * @return true : yes, false : no
     */
    public static boolean isEmptyLiteral(ISwc4jAstExpr expr) {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        return innerExpr instanceof Swc4jAstArrayLit arrayLit && arrayLit.getElems().isEmpty()
                || innerExpr instanceof Swc4jAstObjectLit objectLit && objectLit.getProps().isEmpty();
    }

    private static boolean isFitting(ByteCodeCompiler compiler, ISwc4jAstExpr expr, String type)
            throws Swc4jByteCodeCompilerException {
        if (isConvertible(compiler, expr, type)) {
            return true;
        }
        String actualType = compiler.getTypeResolver().inferTypeFromExpr(expr);
        return actualType == null || CodeBuilder.TYPE_NULL.equals(actualType) ? !TypeConversionUtils.isPrimitiveType(type)
                : compiler.getMemberResolver().isConvertible(actualType, type);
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
