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
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNull;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPropOrSpread;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

/**
 * Decides which of the types that surround a literal it gets, because an object literal, an array literal or a function
 * adopts the type of its place.
 */
public final class LiteralTypeUtils {
    private LiteralTypeUtils() {
    }

    /**
     * Find the type of a union that a literal gets. The type with the least members that the literal does not mention wins.
     *
     * @param compiler  the compiler
     * @param expr      the literal
     * @param unionType the union
     * @return the type or null if no type fits
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static GenericTypeInfo.ElementType findUnionType(
            ByteCodeCompiler compiler, ISwc4jAstExpr expr, GenericTypeInfo.ElementType unionType)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType bestType = null;
        int bestCount = Integer.MAX_VALUE;
        for (GenericTypeInfo.ElementType type : unionType.genericTypeInfo().getElementTypes()) {
            if (!ArithmeticUtils.isUnknown(compiler, type) && isFitting(compiler, expr, type)) {
                int count = getDifferenceCount(compiler, expr, type);
                if (count < bestCount) {
                    bestCount = count;
                    bestType = type;
                }
            }
        }
        return bestType;
    }

    /**
     * Get the type of {@code literal as const}, which is the value of the literal. The elements of an array and the
     * members of an object have their values as types, too.
     *
     * @param expr the literal
     * @param type the type of the literal without the assertion
     * @return the type
     */
    public static GenericTypeInfo.ElementType getConstantType(ISwc4jAstExpr expr, GenericTypeInfo.ElementType type) {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        Object constant = LiteralUtils.getConstant(innerExpr);
        if (constant != null) {
            return type.withTypeInfo(GenericTypeInfo.ofLiterals(Set.of(constant)));
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        if (innerExpr instanceof Swc4jAstArrayLit arrayLit && typeInfo != null && typeInfo.isArray()) {
            Set<Object> values = new HashSet<>();
            for (Optional<Swc4jAstExprOrSpread> elem : arrayLit.getElems()) {
                Object value = elem.isEmpty() || elem.get().getSpread().isPresent()
                        ? null : LiteralUtils.getConstant(elem.get().getExpr());
                if (value == null) {
                    return type;
                }
                values.add(value);
            }
            return values.isEmpty() ? type : type.withTypeInfo(GenericTypeInfo.ofArray(
                    typeInfo.getElementType().withTypeInfo(GenericTypeInfo.ofLiterals(values))));
        }
        if (innerExpr instanceof Swc4jAstObjectLit objectLit && typeInfo != null && typeInfo.getMembers() != null) {
            Map<String, GenericTypeInfo.ElementType> members = new LinkedHashMap<>(typeInfo.getMembers());
            for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
                String name = AstUtils.extractMemberName(prop);
                // The number of an integer is not known to be a fraction, so its type stays unknown
                if (prop instanceof Swc4jAstKeyValueProp keyValueProp && members.containsKey(name)
                        && members.get(name).type() != null
                        && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(members.get(name).type())) {
                    members.put(name, getConstantType(keyValueProp.getValue(), members.get(name)));
                }
            }
            return type.withTypeInfo(GenericTypeInfo.ofObject(members, () -> members));
        }
        return type;
    }

    /**
     * Get the number of members that only the literal or only the type has.
     */
    private static int getDifferenceCount(
            ByteCodeCompiler compiler, ISwc4jAstExpr expr, GenericTypeInfo.ElementType type) {
        if (!(AstUtils.stripParentheses(expr) instanceof Swc4jAstObjectLit objectLit)) {
            return 0;
        }
        Set<String> names = getNames(objectLit);
        Map<String, GenericTypeInfo.ElementType> members =
                type.genericTypeInfo() == null ? null : type.genericTypeInfo().getMembers();
        if (members == null) {
            // An interface has all members of the literal, and a record can have any members
            return compiler.getObjectLiteralProcessor().isInstanceType(type.type()) ? 0 : names.size();
        }
        Set<String> differentNames = new HashSet<>(names);
        differentNames.removeAll(members.keySet());
        members.keySet().stream().filter(name -> !names.contains(name)).forEach(differentNames::add);
        return differentNames.size();
    }

    private static Set<String> getNames(Swc4jAstObjectLit objectLit) {
        Set<String> names = new HashSet<>();
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            String name = AstUtils.extractMemberName(prop);
            if (name != null) {
                names.add(name);
            }
        }
        return names;
    }

    /**
     * Get the type of a literal in {@code literal satisfies T}. It keeps its own type, and the declared type decides about
     * everything that the literal does not say, such as the type of its integers.
     *
     * @param compiler     the compiler
     * @param type         the type of the literal
     * @param declaredType the declared type
     * @return the type
     */
    public static GenericTypeInfo.ElementType getSatisfiedType(
            ByteCodeCompiler compiler, GenericTypeInfo.ElementType type, GenericTypeInfo.ElementType declaredType) {
        if (type.type() == null || ArithmeticUtils.isUnknown(compiler, type)
                || compiler.getFunctionTypeResolver().isFunctionType(type.type())) {
            return new GenericTypeInfo.ElementType(declaredType.getBoxedType(), declaredType.genericTypeInfo());
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        GenericTypeInfo declaredTypeInfo = declaredType.genericTypeInfo();
        if (ArithmeticUtils.isUnknown(compiler, declaredType)) {
            return type;
        }
        boolean isList = ClassHierarchyUtils.isAssignable(compiler, type.type(), ConstantJavaType.LJAVA_UTIL_LIST);
        if (declaredType.isKind(GenericTypeInfo.Kind.UNION)) {
            // The type of the union that has the same form decides
            return declaredTypeInfo.getElementTypes().stream().filter(unionType -> isList
                            ? unionType.genericTypeInfo() != null && unionType.genericTypeInfo().isArray()
                            : typeInfo != null && typeInfo.getMembers() != null && unionType.genericTypeInfo() != null
                            && (unionType.genericTypeInfo().getMembers() != null || unionType.genericTypeInfo().isRecord()))
                    .findFirst().map(unionType -> getSatisfiedType(compiler, type, unionType)).orElse(type);
        }
        Map<String, GenericTypeInfo.ElementType> members = typeInfo == null ? null : typeInfo.getMembers();
        if (members != null) {
            Map<String, GenericTypeInfo.ElementType> satisfiedMembers = new LinkedHashMap<>();
            members.forEach((name, memberType) -> {
                GenericTypeInfo.ElementType declaredMemberType =
                        declaredTypeInfo != null && declaredTypeInfo.isRecord() ? declaredTypeInfo.getElementType()
                                : compiler.getTypeResolver().getMemberType(declaredType, name);
                satisfiedMembers.put(name, declaredMemberType == null
                        ? memberType : getSatisfiedType(compiler, memberType, declaredMemberType));
            });
            return new GenericTypeInfo.ElementType(
                    type.type(), GenericTypeInfo.ofObject(satisfiedMembers, () -> satisfiedMembers));
        }
        if (isList && declaredTypeInfo != null && declaredTypeInfo.isArray()) {
            GenericTypeInfo.ElementType elementType = typeInfo == null ? null : typeInfo.getElementType();
            return new GenericTypeInfo.ElementType(type.type(), elementType == null || declaredTypeInfo.isTuple()
                    ? declaredTypeInfo : GenericTypeInfo.ofArray(
                    getSatisfiedType(compiler, elementType, declaredTypeInfo.getElementType())));
        }
        boolean isNumber = TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type.type()))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(declaredType.type()));
        return isNumber ? new GenericTypeInfo.ElementType(declaredType.getBoxedType(), null) : type;
    }

    /**
     * Can an expression be a value of a type. An object literal needs all members that are not optional.
     *
     * @param compiler the compiler
     * @param expr     the expression
     * @param type     the type
     * @return true : yes, false : no
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static boolean isFitting(ByteCodeCompiler compiler, ISwc4jAstExpr expr, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        if (innerExpr instanceof Swc4jAstNull || compiler.getTypeResolver().isUndefined(innerExpr)) {
            return !TypeConversionUtils.isPrimitiveType(type.type());
        }
        if (ArithmeticUtils.isUnknown(compiler, type)) {
            return true;
        }
        Set<?> literals = typeInfo == null ? null : typeInfo.getLiterals();
        Object constant = literals == null ? null : LiteralUtils.getConstant(compiler, innerExpr);
        if (constant != null) {
            return literals.contains(constant);
        }
        if (type.isKind(GenericTypeInfo.Kind.UNION)) {
            for (GenericTypeInfo.ElementType unionType : typeInfo.getElementTypes()) {
                if (isFitting(compiler, innerExpr, unionType)) {
                    return true;
                }
            }
            return false;
        }
        if (innerExpr instanceof Swc4jAstObjectLit objectLit) {
            return isFittingObject(compiler, objectLit, type);
        }
        if (innerExpr instanceof Swc4jAstArrayLit arrayLit) {
            return isFittingArray(compiler, arrayLit, type);
        }
        if (LiteralUtils.isConvertible(compiler, innerExpr, type.type())) {
            return true;
        }
        if (LiteralUtils.isContextual(innerExpr)) {
            return false;
        }
        String actualType = compiler.getTypeResolver().inferTypeFromExpr(innerExpr);
        return actualType == null || compiler.getMemberResolver().isConvertible(
                new Argument(innerExpr, actualType), type.type());
    }

    private static boolean isFittingArray(
            ByteCodeCompiler compiler, Swc4jAstArrayLit arrayLit, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        if (!LiteralUtils.isConvertible(compiler, arrayLit, type.type())) {
            return false;
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        for (int i = 0; i < arrayLit.getElems().size(); i++) {
            Swc4jAstExprOrSpread elem = arrayLit.getElems().get(i).orElse(null);
            GenericTypeInfo.ElementType elementType =
                    typeInfo == null || !typeInfo.isArray() ? null : typeInfo.getElementType(i);
            if (elem != null && elem.getSpread().isEmpty() && elementType != null
                    && !isFitting(compiler, elem.getExpr(), elementType)) {
                return false;
            }
        }
        return true;
    }

    private static boolean isFittingObject(
            ByteCodeCompiler compiler, Swc4jAstObjectLit objectLit, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        if (compiler.getObjectLiteralProcessor().isInstanceType(type.type())) {
            return compiler.getObjectLiteralProcessor().isInstance(objectLit, type);
        }
        if (!LiteralUtils.isConvertible(compiler, objectLit, type.type())) {
            return false;
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        Map<String, GenericTypeInfo.ElementType> members = typeInfo == null ? null : typeInfo.getMembers();
        boolean hasUnknownMembers = false;
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            String name = AstUtils.extractMemberName(prop);
            ISwc4jAstExpr valueExpr = prop instanceof Swc4jAstKeyValueProp keyValueProp ? keyValueProp.getValue()
                    : prop instanceof Swc4jAstIdent ident ? ident : null;
            GenericTypeInfo.ElementType memberType = members != null ? members.get(name)
                    : typeInfo != null && typeInfo.isRecord() ? typeInfo.getElementType() : null;
            hasUnknownMembers |= name == null;
            if (valueExpr != null && memberType != null && !isFitting(compiler, valueExpr, memberType)) {
                return false;
            }
        }
        Set<String> names = getNames(objectLit);
        return hasUnknownMembers || members == null || members.keySet().stream().allMatch(name ->
                names.contains(name) || typeInfo.getOptionalMembers().contains(name));
    }
}
