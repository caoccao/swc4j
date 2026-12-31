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

import com.caoccao.swc4j.ast.clazz.Swc4jAstGetterProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstKeyValueProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstMethodProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstSetterProp;
import com.caoccao.swc4j.ast.expr.Swc4jAstCondExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstSpreadElement;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNull;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPropOrSpread;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.Collections;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.stream.Collectors;

/**
 * Decides which of the types that surround a literal it gets, because an object literal, an array literal or a function
 * adopts the type of its place.
 */
public final class LiteralTypeUtils {
    private LiteralTypeUtils() {
    }

    /**
     * Check that a constant is one of the values of a declared type, such as {@code "a" | "b"}.
     *
     * @param compiler   the compiler
     * @param expr       the expression
     * @param targetType the declared type
     * @throws Swc4jByteCodeCompilerException if the constant is another one
     */
    public static void checkConstant(ByteCodeCompiler compiler, ISwc4jAstExpr expr, GenericTypeInfo.ElementType targetType)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo typeInfo = targetType.genericTypeInfo();
        Set<?> literals = typeInfo == null || typeInfo.isConstant() ? null : typeInfo.getLiterals();
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (literals == null) {
            return;
        }
        Object constant = LiteralUtils.getConstant(compiler, innerExpr);
        if (constant != null && !isContained(compiler, literals, constant)) {
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), expr,
                    "The value " + AstUtils.getSourceText(compiler, innerExpr) + " is not one of the values "
                            + literals.stream().map(literal -> literal instanceof String text ? '"' + text + '"'
                            : literal instanceof GenericTypeInfo.EnumMember enumMember ? enumMember.name()
                            : literal instanceof BigDecimal number ? number.toPlainString() : String.valueOf(literal))
                            .sorted().collect(Collectors.joining(", ")) + " of the declared type");
        }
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
        if (AstUtils.stripParentheses(expr) instanceof Swc4jAstObjectLit) {
            GenericTypeInfo.ElementType ownType = compiler.getTypeResolver().inferElementType(expr);
            if (unionType.genericTypeInfo().getElementTypes().contains(ownType)) {
                // The union is the common type of several literals
                return ownType;
            }
        }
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
     * @param compiler the compiler
     * @param expr     the literal
     * @param type     the type of the literal without the assertion
     * @return the type, whose elements and members cannot change
     */
    public static GenericTypeInfo.ElementType getConstantType(
            ByteCodeCompiler compiler, ISwc4jAstExpr expr, GenericTypeInfo.ElementType type) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        Object constant = LiteralUtils.getConstant(innerExpr);
        if (constant != null) {
            return type.withTypeInfo(GenericTypeInfo.ofLiterals(Set.of(constant)));
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        if (innerExpr instanceof Swc4jAstArrayLit arrayLit) {
            List<GenericTypeInfo.ElementType> types = new ArrayList<>();
            for (Element element : getElements(compiler, arrayLit.getElems())) {
                if (element.isRepeated) {
                    return type.withTypeInfo((typeInfo == null ? GenericTypeInfo.ofArray(element.type) : typeInfo).asReadonly());
                }
                var item = element.expr == null ? element.type : getConstantType(compiler, element.expr,
                        compiler.getTypeResolver().inferElementType(element.expr));
                types.add(item.type() == null ? GenericTypeInfo.ElementType.OBJECT : item);
            }
            return type.withTypeInfo(GenericTypeInfo.ofTuple(types).withLength(types.size(), -1).asReadonly());
        }
        if (innerExpr instanceof Swc4jAstObjectLit objectLit && typeInfo != null && typeInfo.getMembers() != null) {
            Map<String, GenericTypeInfo.ElementType> members = new LinkedHashMap<>(typeInfo.getMembers());
            for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
                String name = AstUtils.extractMemberName(prop);
                // The number of an integer is not known to be a fraction, so its type stays unknown
                if (prop instanceof Swc4jAstKeyValueProp keyValueProp && members.containsKey(name)
                        && members.get(name).type() != null
                        && !ArithmeticUtils.isUnknown(compiler, members.get(name))) {
                    members.put(name, getConstantType(compiler, keyValueProp.getValue(), members.get(name)));
                }
            }
            return type.withTypeInfo(GenericTypeInfo.ofObject(members, () -> members).asReadonly());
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

    /**
     * Get the elements that an array literal has with the ones of its spread arrays.
     *
     * @param compiler the compiler
     * @param elems    the elements of the literal
     * @return the elements
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static List<Element> getElements(ByteCodeCompiler compiler, List<Optional<Swc4jAstExprOrSpread>> elems)
            throws Swc4jByteCodeCompilerException {
        List<Element> elements = new ArrayList<>();
        for (Optional<Swc4jAstExprOrSpread> elem : elems) {
            if (elem.isEmpty()) {
                elements.add(new Element(null, new GenericTypeInfo.ElementType(null, null), false));
                continue;
            }
            ISwc4jAstExpr expr = AstUtils.stripParentheses(elem.get().getExpr());
            if (elem.get().getSpread().isEmpty()) {
                elements.add(new Element(expr, null, false));
            } else if (expr instanceof Swc4jAstArrayLit spreadLit) {
                elements.addAll(getElements(compiler, spreadLit.getElems()));
            } else {
                GenericTypeInfo.ElementType type = compiler.getTypeResolver().inferElementType(expr);
                if (type.isKind(GenericTypeInfo.Kind.TUPLE) && type.genericTypeInfo().getRequiredParameterCount()
                        == type.genericTypeInfo().getElementTypes().size()
                        && type.genericTypeInfo().isPossibleLength(0, Integer.MAX_VALUE)) {
                    type.genericTypeInfo().getElementTypes().forEach(
                            elementType -> elements.add(new Element(null, elementType, false)));
                } else {
                    GenericTypeInfo.ElementType elementType = type.type() == null
                            ? null : IterationUtils.getSpreadType(compiler, type);
                    elements.add(new Element(null, elementType == null
                            ? GenericTypeInfo.ElementType.OBJECT : elementType, true));
                }
            }
        }
        return elements;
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
     * @param expr         the literal, or null if only its type is known
     * @param type         the type of the literal
     * @param declaredType the declared type
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static GenericTypeInfo.ElementType getSatisfiedType(
            ByteCodeCompiler compiler,
            ISwc4jAstExpr expr,
            GenericTypeInfo.ElementType type,
            GenericTypeInfo.ElementType declaredType) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr innerExpr = expr == null ? null : AstUtils.stripParentheses(expr);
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
            // The type of the union that the literal fits decides
            GenericTypeInfo.ElementType unionType = null;
            if (innerExpr != null) {
                unionType = findUnionType(compiler, innerExpr, declaredType);
            } else {
                for (GenericTypeInfo.ElementType otherType : declaredTypeInfo.getElementTypes()) {
                    unionType = unionType == null && isFittingType(compiler, type, otherType) ? otherType : unionType;
                }
            }
            return unionType == null ? type : getSatisfiedType(compiler, innerExpr, type, unionType);
        }
        if (innerExpr instanceof Swc4jAstObjectLit objectLit
                && compiler.getObjectLiteralProcessor().isInstanceType(declaredType.type())
                && (compiler.getMemberResolver().findProperty(TypeConversionUtils.descriptorToInternalName(declaredType.type()),
                JavaTypeInfo.INDEX_PROPERTY) != null
                || objectLit.getProps().stream().anyMatch(prop -> prop instanceof Swc4jAstMethodProp
                || prop instanceof Swc4jAstGetterProp || prop instanceof Swc4jAstSetterProp))) {
            // Only an instance of the interface can have methods and accessors
            return declaredType;
        }
        Map<String, GenericTypeInfo.ElementType> members = typeInfo == null ? null : typeInfo.getMembers();
        if (members != null) {
            Map<String, GenericTypeInfo.ElementType> satisfiedMembers = new LinkedHashMap<>();
            ObjectShape shape = innerExpr instanceof Swc4jAstObjectLit objectLit ? getShape(compiler, objectLit) : null;
            for (Map.Entry<String, GenericTypeInfo.ElementType> entry : members.entrySet()) {
                GenericTypeInfo.ElementType declaredMemberType =
                        declaredTypeInfo != null && declaredTypeInfo.isRecord() ? declaredTypeInfo.getElementType()
                                : compiler.getTypeResolver().getMemberType(declaredType, entry.getKey());
                Element element = shape == null ? null : shape.members.get(entry.getKey());
                satisfiedMembers.put(entry.getKey(), declaredMemberType == null ? entry.getValue()
                        : getSatisfiedType(compiler, element == null ? null : element.expr, entry.getValue(),
                        declaredMemberType));
            }
            return new GenericTypeInfo.ElementType(
                    type.type(), GenericTypeInfo.ofObject(satisfiedMembers, () -> satisfiedMembers));
        }
        if (isList && declaredTypeInfo != null && declaredTypeInfo.isArray()) {
            GenericTypeInfo.ElementType elementType = typeInfo == null ? null : typeInfo.getElementType();
            return new GenericTypeInfo.ElementType(type.type(), elementType == null || declaredTypeInfo.isTuple()
                    ? declaredTypeInfo : GenericTypeInfo.ofArray(
                    getSatisfiedType(compiler, null, elementType, declaredTypeInfo.getElementType())));
        }
        boolean isNumber = TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type.type()))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(declaredType.type()));
        return isNumber ? new GenericTypeInfo.ElementType(declaredType.getBoxedType(), null) : type;
    }

    /**
     * Get the members that an object literal has with the ones of its spread objects. A later member replaces an earlier
     * one.
     */
    private static ObjectShape getShape(ByteCodeCompiler compiler, Swc4jAstObjectLit objectLit)
            throws Swc4jByteCodeCompilerException {
        Map<String, Element> members = new LinkedHashMap<>();
        boolean hasUnknownMembers = false;
        for (ISwc4jAstPropOrSpread prop : objectLit.getProps()) {
            String name = AstUtils.extractMemberName(prop);
            if (name != null) {
                members.put(name, prop instanceof Swc4jAstKeyValueProp keyValueProp
                        ? new Element(keyValueProp.getValue(), null, false)
                        : prop instanceof Swc4jAstIdent ident ? new Element(ident, null, false)
                        : new Element(null, GenericTypeInfo.ElementType.OBJECT, false));
                continue;
            }
            if (!(prop instanceof Swc4jAstSpreadElement spreadElement)) {
                // The type of a member does not depend on a calculated key
                hasUnknownMembers = true;
                continue;
            }
            ISwc4jAstExpr expr = AstUtils.stripParentheses(spreadElement.getExpr());
            if (expr instanceof Swc4jAstObjectLit spreadLit) {
                ObjectShape shape = getShape(compiler, spreadLit);
                members.putAll(shape.members);
                hasUnknownMembers |= shape.hasUnknownMembers;
                continue;
            }
            GenericTypeInfo typeInfo = compiler.getTypeResolver().inferGenericTypeInfo(expr);
            if (typeInfo == null || typeInfo.getKind() != GenericTypeInfo.Kind.OBJECT) {
                // Any member can have another value now
                hasUnknownMembers = true;
                members.replaceAll((key, element) -> new Element(null, GenericTypeInfo.ElementType.OBJECT, false));
                continue;
            }
            typeInfo.getComparedMembers().forEach((key, memberType) -> {
                if (!typeInfo.getOptionalMembers().contains(key)) {
                    members.put(key, new Element(null, memberType, false));
                }
            });
        }
        return new ObjectShape(members, hasUnknownMembers);
    }

    private static boolean isContained(ByteCodeCompiler compiler, Set<?> literals, Object constant) {
        Object value = TypeGuardUtils.getValue(compiler, constant);
        return literals.stream().anyMatch(literal -> value.equals(TypeGuardUtils.getValue(compiler, literal)));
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
        if (innerExpr instanceof Swc4jAstCondExpr conditional) {
            return isFitting(compiler, conditional.getCons(), type) && isFitting(compiler, conditional.getAlt(), type);
        }
        if (innerExpr instanceof Swc4jAstNull || compiler.getTypeResolver().isUndefined(innerExpr)) {
            return !TypeConversionUtils.isPrimitiveType(type.type());
        }
        if (ArithmeticUtils.isUnknown(compiler, type)) {
            return true;
        }
        Set<?> literals = typeInfo == null ? null : typeInfo.getLiterals();
        Object constant = literals == null ? null : LiteralUtils.getConstant(compiler, innerExpr);
        if (constant != null) {
            return isContained(compiler, literals, constant);
        }
        if (type.isKind(GenericTypeInfo.Kind.UNION)) {
            for (GenericTypeInfo.ElementType unionType : typeInfo.getElementTypes()) {
                if (isFitting(compiler, innerExpr, unionType)) {
                    return true;
                }
            }
            return !LiteralUtils.isContextual(innerExpr)
                    && isFittingType(compiler, compiler.getTypeResolver().inferElementType(innerExpr), type);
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
        GenericTypeInfo.ElementType actualType = compiler.getTypeResolver().inferElementType(innerExpr);
        return actualType.type() == null || compiler.getMemberResolver().isConvertible(
                new Argument(innerExpr, actualType.type()), type.type()) && isFittingType(compiler, actualType, type);
    }

    private static boolean isFittingArray(
            ByteCodeCompiler compiler, Swc4jAstArrayLit arrayLit, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        if (!LiteralUtils.isConvertible(compiler, arrayLit, type.type())) {
            return false;
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        if (typeInfo == null || !typeInfo.isArray()) {
            return true;
        }
        List<Element> elements = getElements(compiler, arrayLit.getElems());
        int repeatedIndex = 0;
        while (repeatedIndex < elements.size() && !elements.get(repeatedIndex).isRepeated) {
            repeatedIndex++;
        }
        boolean isKnownLength = repeatedIndex == elements.size();
        int minCount = (int) elements.stream().filter(element -> !element.isRepeated).count();
        if (!typeInfo.isPossibleLength(minCount, isKnownLength ? minCount : Integer.MAX_VALUE)) {
            return false;
        }
        typeInfo = typeInfo.forLength(isKnownLength ? minCount : -1);
        for (int i = 0; i < elements.size(); i++) {
            GenericTypeInfo.ElementType elementType =
                    i < repeatedIndex ? typeInfo.getElementType(i) : typeInfo.getElementType();
            if (elementType != null && !isFittingElement(compiler, elements.get(i), elementType)) {
                return false;
            }
        }
        return true;
    }

    /**
     * Can an element or a member be a value of a type.
     */
    private static boolean isFittingElement(
            ByteCodeCompiler compiler, Element element, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        return element.expr != null
                ? isFitting(compiler, element.expr, type) : isFittingType(compiler, element.type, type);
    }

    /** Check required keys independently of the contextual conversions for the provided values. */
    public static String missingMember(ByteCodeCompiler compiler, Swc4jAstObjectLit literal, GenericTypeInfo info)
            throws Swc4jByteCodeCompilerException {
        var shape = getShape(compiler, literal);
        if (!shape.hasUnknownMembers) {
            for (var entry : info.getMembers().entrySet()) {
                String name = entry.getKey();
                if (!shape.members.containsKey(name) && !info.getOptionalMembers().contains(name)
                        && !inheritedText(name, entry.getValue())) {
                    return name;
                }
            }
        }
        return null;
    }

    /** Whether the inherited method on every object satisfies this signature. */
    public static boolean inheritedText(String name, GenericTypeInfo.ElementType type) {
        return "toString".equals(name) && type.isKind(GenericTypeInfo.Kind.FUNCTION)
                && type.genericTypeInfo().getParameterTypes().isEmpty()
                && ConstantJavaType.LJAVA_LANG_STRING.equals(type.genericTypeInfo().getReturnType().type());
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
        ObjectShape shape = getShape(compiler, objectLit);
        for (Map.Entry<String, Element> entry : shape.members.entrySet()) {
            GenericTypeInfo.ElementType memberType = members != null ? members.get(entry.getKey())
                    : typeInfo != null && typeInfo.isRecord() ? typeInfo.getElementType() : null;
            if (memberType != null && !isFittingElement(compiler, entry.getValue(), memberType)) {
                return false;
            }
        }
        if (members != null && !members.isEmpty() && !shape.hasUnknownMembers && !shape.members.isEmpty()
                && Collections.disjoint(shape.members.keySet(), members.keySet())) {
            return false;
        }
        return shape.hasUnknownMembers || members == null || members.keySet().stream().allMatch(name ->
                shape.members.containsKey(name) || typeInfo.getOptionalMembers().contains(name));
    }

    /**
     * Can a value of a type be used as a value of another type. Something that is not known fits.
     *
     * @param compiler   the compiler
     * @param type       the type of the value
     * @param targetType the other type
     * @return true : yes, false : no
     */
    public static boolean isFittingType(
            ByteCodeCompiler compiler, GenericTypeInfo.ElementType type, GenericTypeInfo.ElementType targetType) {
        return isFittingType(compiler, type, targetType, new HashSet<>());
    }

    /** A consumer can handle a subtype of its argument. Check both private storage and
     * public signatures, reversing the direction inside a callback parameter. */
    private static boolean onlyConsumes(ByteCodeCompiler compiler, String descriptor, int index) {
        var owner = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(descriptor));
        if (owner == null || index >= owner.getTypeParams().size()) {
            return false;
        }
        var variable = owner.getTypeParams().get(index);
        boolean consumed = false;
        for (var field : owner.getFields().values()) {
            if (!field.isStatic() && produces(field.genericTypeInfo(), variable, true)) {
                return false;
            }
        }
        for (var methods : owner.getMethods().values()) {
            for (var method : methods) {
                if (method.isStatic() || method.isDefaultOverload() || method.methodName().startsWith("<")) {
                    continue;
                }
                if (produces(method.signature().returnTypeInfo(), variable, true)) {
                    return false;
                }
                for (var parameter : method.signature().parameterTypeInfo()) {
                    if (produces(parameter, variable, false)) {
                        return false;
                    }
                    consumed |= produces(parameter, variable, true);
                }
            }
        }
        return consumed;
    }

    private static boolean produces(GenericTypeInfo info, Object variable, boolean output) {
        if (info == null) {
            return false;
        }
        if (info.getVariable() == null && info.getKind() == GenericTypeInfo.Kind.FUNCTION) {
            return produces(info.getReturnType().genericTypeInfo(), variable, output)
                    || info.getParameterTypes().stream().anyMatch(type -> produces(type.genericTypeInfo(), variable, !output));
        }
        return output && info.getVariables().contains(variable);
    }

    private static boolean isFittingType(
            ByteCodeCompiler compiler,
            GenericTypeInfo.ElementType type,
            GenericTypeInfo.ElementType targetType,
            Set<List<GenericTypeInfo.ElementType>> comparedTypes) {
        if (type.isKind(GenericTypeInfo.Kind.ARRAY) && targetType.isKind(GenericTypeInfo.Kind.TUPLE)
                && (targetType.genericTypeInfo().getRequiredParameterCount() > 0 || !targetType.genericTypeInfo().hasRest())) {
            return false;
        }
        if (type.genericTypeInfo() != null && targetType.genericTypeInfo() != null
                && type.genericTypeInfo().getLiterals() != null && targetType.genericTypeInfo().getLiterals() != null
                && !targetType.genericTypeInfo().getLiterals().containsAll(type.genericTypeInfo().getLiterals())) {
            return false;
        }
        if (type.isKind(GenericTypeInfo.Kind.TUPLE) && targetType.isKind(GenericTypeInfo.Kind.TUPLE)) {
            var source = type.genericTypeInfo();
            var target = targetType.genericTypeInfo();
            int min = source.getRequiredParameterCount();
            int max = source.hasRest() ? Integer.MAX_VALUE : source.getElementTypes().size();
            if (min >= 0 && (!target.isPossibleLength(min, min) || !target.isPossibleLength(max, max))) {
                return false;
            }
            if (!comparedTypes.add(List.of(type, targetType))) {
                return true;
            }
            int limit = Math.min(max, source.getElementTypes().size() + target.getElementTypes().size());
            for (int length = Math.max(0, min); length <= limit; length++) {
                var left = source.forLength(length);
                var right = target.forLength(length);
                for (int i = 0; i < length; i++) {
                    if (right.getElementType(i) != null && !isFittingType(compiler, left.getElementType(i),
                            right.getElementType(i), comparedTypes)) {
                        return false;
                    }
                }
            }
            return true;
        }
        if (GenericTypeInfo.repeatsObjects(type, targetType, comparedTypes)) {
            return true;
        }
        if (type.type() == null || type.equals(targetType) || !comparedTypes.add(List.of(type, targetType))) {
            return true;
        }
        boolean isNumber = ConstantJavaType.LJAVA_LANG_NUMBER.equals(type.type());
        if (!isNumber && ArithmeticUtils.isUnknown(compiler, type) || ArithmeticUtils.isUnknown(compiler, targetType)) {
            return true;
        }
        if (type.isKind(GenericTypeInfo.Kind.UNION)) {
            return type.genericTypeInfo().getElementTypes().stream()
                    .allMatch(unionType -> isFittingType(compiler, unionType, targetType, comparedTypes));
        }
        if (targetType.isKind(GenericTypeInfo.Kind.UNION)) {
            return targetType.genericTypeInfo().getElementTypes().stream()
                    .anyMatch(unionType -> isFittingType(compiler, type, unionType, new HashSet<>(comparedTypes)));
        }
        if (isNumber) {
            // The number of an object literal, whose Java type is not known
            return TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(targetType.type()));
        }
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        GenericTypeInfo targetTypeInfo = targetType.genericTypeInfo();
        Map<String, GenericTypeInfo.ElementType> members = typeInfo == null ? null : typeInfo.getComparedMembers();
        Map<String, GenericTypeInfo.ElementType> targetMembers =
                targetTypeInfo == null ? null : targetTypeInfo.getComparedMembers();
        if (type.isKind(GenericTypeInfo.Kind.FUNCTION) && targetType.isKind(GenericTypeInfo.Kind.FUNCTION)) {
            var parameters = typeInfo.getParameterTypes();
            var arguments = targetTypeInfo.getParameterTypes();
            for (int i = 0; i < Math.min(arguments.size(), parameters.size()); i++) {
                if (compiler.getInterfaceAdapterResolver().narrowsNumber(arguments.get(i), parameters.get(i))) {
                    return false;
                }
            }
            int required = typeInfo.getRequiredParameterCount();
            if (parameters.size() > arguments.size() && required >= 0 && required <= arguments.size()) {
                return ConstantJavaType.ABBR_VOID.equals(targetTypeInfo.getReturnType().type())
                        || isFittingType(compiler, typeInfo.getReturnType(), targetTypeInfo.getReturnType(), comparedTypes);
            }
        }
        if (targetMembers != null) {
            var available = members == null ? compiler.getTypeResolver().getMemberTypes(type, true) : members;
            if (members == null && (ConstantJavaType.LJAVA_LANG_STRING.equals(type.type())
                    || TypeConversionUtils.isArrayDescriptor(type.type())
                    || ClassHierarchyUtils.isAssignable(compiler, type.type(), ConstantJavaType.LJAVA_UTIL_LIST))) {
                available.put("length", new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_INTEGER, null));
            }
            if (members == null && ClassHierarchyUtils.isAssignable(compiler, type.type(), ConstantJavaType.LJAVA_LANG_THROWABLE)) {
                var text = new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null);
                available.put("name", text);
                available.put("message", text);
            }
            if (!available.isEmpty() && !targetMembers.isEmpty() && Collections.disjoint(available.keySet(), targetMembers.keySet())
                    && targetMembers.entrySet().stream().noneMatch(entry -> inheritedText(entry.getKey(), entry.getValue()))) {
                return false;
            }
            var optional = compiler.getTypeResolver().getOptionalMembers(type);
            return targetMembers.entrySet().stream().allMatch(entry -> {
                String name = entry.getKey();
                boolean required = !targetTypeInfo.getOptionalMembers().contains(name);
                if (!available.containsKey(name)) {
                    return !required || inheritedText(name, entry.getValue());
                }
                return (!required || !optional.contains(name)) && isFittingType(
                        compiler, available.get(name), entry.getValue(), new HashSet<>(comparedTypes));
            });
        }
        if (members != null && (ValueConversionUtils.getEnumValueType(compiler, targetType.type()) != null
                || ConstantJavaType.LJAVA_LANG_STRING.equals(targetType.type())
                || TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(targetType.type()))
                || targetTypeInfo != null && targetTypeInfo.isArray())) {
            return false;
        }
        if (targetType.isKind(GenericTypeInfo.Kind.CLASS) && TypeConversionUtils.isObjectDescriptor(type.type())) {
            List<GenericTypeInfo.ElementType> from;
            if (type.isKind(GenericTypeInfo.Kind.CLASS) && type.type().equals(targetType.type())) {
                from = typeInfo.getElementTypes();
            } else {
                String owner = TypeConversionUtils.descriptorToInternalName(targetType.type());
                var declared = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
                var arguments = compiler.getMemberResolver().getTypeArguments(type, owner);
                from = declared == null ? List.of() : declared.getTypeParams().stream()
                        .map(param -> arguments.getOrDefault(param, GenericTypeInfo.ElementType.OBJECT)).toList();
            }
            var to = targetTypeInfo.getElementTypes();
            for (int i = 0; i < Math.min(from.size(), to.size()); i++) {
                if (!isFittingType(compiler, from.get(i), to.get(i), new HashSet<>(comparedTypes))
                        && !(onlyConsumes(compiler, targetType.type(), i)
                        && isFittingType(compiler, to.get(i), from.get(i), new HashSet<>(comparedTypes)))) {
                    return false;
                }
            }
        }
        if (compiler.getObjectLiteralProcessor().isInstanceType(targetType.type())
                && !ClassHierarchyUtils.isAssignable(compiler, type.type(), targetType.type())
                && !compiler.getFunctionTypeResolver().isPureFunctionType(targetType.type())) {
            var available = compiler.getTypeResolver().getMemberTypes(type, true);
            var optional = compiler.getTypeResolver().getOptionalMembers(targetType);
            if (!available.isEmpty() || type.isKind(GenericTypeInfo.Kind.RECORD)) {
                for (var entry : compiler.getTypeResolver().getMemberTypes(targetType, true).entrySet()) {
                    var member = available.get(entry.getKey());
                    if (member == null ? !optional.contains(entry.getKey()) && !inheritedText(entry.getKey(), entry.getValue())
                            : !isFittingType(compiler, member, entry.getValue(), new HashSet<>(comparedTypes))) {
                        return false;
                    }
                }
            }
        }
        if (typeInfo != null && targetTypeInfo != null && typeInfo.isRecord() && targetTypeInfo.isRecord()
                && (!Objects.equals(typeInfo.getKeyType(), targetTypeInfo.getKeyType())
                && !(ConstantJavaType.LJAVA_LANG_STRING.equals(targetTypeInfo.getKeyType())
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(typeInfo.getKeyType())))
                || !isFittingType(compiler, typeInfo.getElementType(), targetTypeInfo.getElementType(), comparedTypes))) {
            return false;
        }
        if (typeInfo != null && targetTypeInfo != null && typeInfo.isArray() && targetTypeInfo.isArray()
                && typeInfo.getElementType() != null && targetTypeInfo.getElementType() != null) {
            return isFittingType(compiler, typeInfo.getElementType(), targetTypeInfo.getElementType(), comparedTypes);
        }
        if (targetType.isKind(GenericTypeInfo.Kind.RECORD) && ValueConversionUtils.isRecordSource(compiler, type.type())) {
            return type.isKind(GenericTypeInfo.Kind.INTERSECTION) && typeInfo.getElementTypes().stream()
                    .anyMatch(part -> part.isKind(GenericTypeInfo.Kind.RECORD)
                            && isFittingType(compiler, part, targetType, new HashSet<>(comparedTypes)))
                    || ConstantJavaType.LJAVA_LANG_STRING.equals(targetTypeInfo.getKeyType())
                    && ArithmeticUtils.isUnknown(compiler, targetTypeInfo.getElementType());
        }
        if (members != null && targetTypeInfo != null && targetTypeInfo.isRecord()) {
            return members.values().stream().allMatch(
                    memberType -> isFittingType(compiler, memberType, targetTypeInfo.getElementType(), comparedTypes));
        }
        if (compiler.getMemberResolver().isNumericWidening(type.type(), targetType.type())) {
            return true;
        }
        return compiler.getMemberResolver().isConvertible(type.type(), targetType.type())
                || compiler.getInterfaceAdapterResolver().isAdaptable(type.type(), targetType.type())
                || ValueConversionUtils.isArrayConversion(compiler, type.type(), targetType.type());
    }

    /**
     * The members of an object literal.
     *
     * @param members           the members by name
     * @param hasUnknownMembers true if the literal can have other members, too
     */
    private record ObjectShape(Map<String, Element> members, boolean hasUnknownMembers) {
    }

    /**
     * An element of an array literal or a member of an object literal.
     *
     * @param expr       the expression, or null if only the type is known
     * @param type       the type, or null if the expression is known
     * @param isRepeated true if it stands for any number of elements
     */
    public record Element(ISwc4jAstExpr expr, GenericTypeInfo.ElementType type, boolean isRepeated) {
    }
}
