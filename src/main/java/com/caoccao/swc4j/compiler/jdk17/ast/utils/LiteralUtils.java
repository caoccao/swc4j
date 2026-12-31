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
import com.caoccao.swc4j.ast.expr.Swc4jAstTsConstAssertion;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBigInt;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBool;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Set;

/**
 * Decides which types a literal can get. The source code has no suffix such as {@code 1.5f}, so the type that is
 * expected decides.
 */
public final class LiteralUtils {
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
     * Resolve a value for a case label or a computed name without narrowing the declared type of the constant.
     *
     * @param compiler the compiler
     * @param expr the expression
     * @return the literal value or null if the expression is dynamic
     * @throws Swc4jByteCodeCompilerException if the expression is invalid
     */
    public static Object getConstantValue(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        return getConstantValue(compiler, expr, Collections.newSetFromMap(new IdentityHashMap<>()));
    }

    private static Object getConstantValue(ByteCodeCompiler compiler, ISwc4jAstExpr expr, Set<ISwc4jAst> visited)
            throws Swc4jByteCodeCompilerException {
        expr = AstUtils.stripParentheses(expr);
        if (!visited.add(expr)) {
            return null;
        }
        if (expr instanceof Swc4jAstTsConstAssertion assertion) {
            return getConstantValue(compiler, assertion.getExpr(), visited);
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
        MemberResolver.ResolvedField field = null;
        if (expr instanceof Swc4jAstIdent ident) {
            var context = compiler.getMemory().getCompilationContext();
            if (context.getInferredType(ident.getSym(), null) != null) {
                var init = context.getVariableDetails(ident.getSym()).constantExpr();
                return init == null ? null : getConstantValue(compiler, init, visited);
            }
            field = compiler.getTypeResolver().findModuleVariable(ident.getSym());
        } else if (expr instanceof Swc4jAstMemberExpr member) {
            String name = compiler.getTypeResolver().extractMemberExprPropName(member);
            String owner = ValueLocation.getClassReference(compiler, member.getObj());
            if (name != null && owner != null) {
                field = compiler.getMemberResolver().findField(owner, name);
            } else if (name != null && member.getObj() instanceof Swc4jAstIdent ident) {
                var context = compiler.getMemory().getCompilationContext();
                ISwc4jAstExpr initializer;
                if (context.getInferredType(ident.getSym(), null) != null) {
                    initializer = context.getVariableDetails(ident.getSym()).constantExpr();
                } else {
                    var source = compiler.getTypeResolver().findModuleVariable(ident.getSym());
                    initializer = source != null && source.fieldInfo().isReadonly()
                            ? source.fieldInfo().initializer().orElse(null) : null;
                }
                if (initializer instanceof Swc4jAstTsConstAssertion assertion
                        && assertion.getExpr() instanceof Swc4jAstObjectLit object) {
                    for (int i = object.getProps().size() - 1; i >= 0; i--) {
                        if (!(object.getProps().get(i) instanceof Swc4jAstKeyValueProp pair)) {
                            return null;
                        }
                        if (name.equals(AstUtils.extractPropertyName(pair.getKey()))) {
                            return getConstantValue(compiler, pair.getValue(), visited);
                        }
                    }
                }
            }
        }
        if (field == null || !field.fieldInfo().isStatic() || !field.fieldInfo().isReadonly()) {
            return null;
        }
        if (field.fieldInfo().initializer().isPresent()) {
            return getConstantValue(compiler, field.fieldInfo().initializer().get(), visited);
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
            List<String> paramTypes =
                    compiler.getMemory().getScopedFunctionalInterfaceRegistry().getParamTypes(type);
            return paramTypes != null
                    && compiler.getFunctionTypeResolver().getParameterCount(innerExpr) <= paramTypes.size();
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
