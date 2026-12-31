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

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.enums.Swc4jAstTsKeywordTypeKind;
import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstTsTypeOperatorOp;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.expr.lit.*;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.pat.Swc4jAstArrayPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstObjectPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.ast.ts.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ConstantUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ErrorApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.HeritageUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ThisUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.TypeGuardUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.ScopedJavaTypeRegistry;
import com.caoccao.swc4j.compiler.memory.ScopedTypeAliasRegistry;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/**
 * The type Type resolver.
 */
public final class TypeResolver {
    /**
     * The type of a variable whose type depends on a function whose return type is being inferred.
     */
    public static final String TYPE_PENDING = "?";
    private final ByteCodeCompiler compiler;
    /**
     * The aliases that are resolved at the moment, which find aliases that refer to themselves.
     */
    private final Set<ScopedTypeAliasRegistry.TypeAlias> resolvingTypeAliases =
            Collections.newSetFromMap(new IdentityHashMap<>());
    private final Set<Swc4jAstTsTypeParam> resolvingBounds = Collections.newSetFromMap(new IdentityHashMap<>());
    private final Set<ISwc4jAstExpr> resolvingConstants = Collections.newSetFromMap(new IdentityHashMap<>());
    private final Set<Swc4jAstTsTypeParam> resolvingDefaults = Collections.newSetFromMap(new IdentityHashMap<>());
    private final Set<Swc4jAstTsIndexedAccessType> resolvingIndexes = Collections.newSetFromMap(new IdentityHashMap<>());
    private final Set<ISwc4jAstTsType> resolvingErasure = Collections.newSetFromMap(new IdentityHashMap<>());
    private boolean hasPendingTypes;
    private boolean hasRecursiveTypeAlias;
    private int typeInfoDepth;

    /**
     * Instantiates a new Type resolver.
     *
     * @param compiler the compiler
     */
    public TypeResolver(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private static String getPrimitiveDescriptor(String typeName) {
        return switch (typeName) {
            case ConstantJavaType.TYPEOF_BOOLEAN -> ConstantJavaType.ABBR_BOOLEAN;
            case ConstantJavaType.PRIMITIVE_BYTE -> ConstantJavaType.ABBR_BYTE;
            case ConstantJavaType.PRIMITIVE_CHAR -> ConstantJavaType.ABBR_CHARACTER;
            case ConstantJavaType.PRIMITIVE_DOUBLE -> ConstantJavaType.ABBR_DOUBLE;
            case ConstantJavaType.PRIMITIVE_FLOAT -> ConstantJavaType.ABBR_FLOAT;
            case ConstantJavaType.PRIMITIVE_INT -> ConstantJavaType.ABBR_INTEGER;
            case ConstantJavaType.PRIMITIVE_LONG -> ConstantJavaType.ABBR_LONG;
            case ConstantJavaType.PRIMITIVE_SHORT -> ConstantJavaType.ABBR_SHORT;
            case ConstantJavaType.PRIMITIVE_VOID -> ConstantJavaType.ABBR_VOID;
            default -> null;
        };
    }

    private static String getPrimitiveType(String type) {
        return switch (type) {
            case ConstantJavaType.LJAVA_LANG_BOOLEAN -> ConstantJavaType.ABBR_BOOLEAN;
            case ConstantJavaType.LJAVA_LANG_BYTE -> ConstantJavaType.ABBR_BYTE;
            case ConstantJavaType.LJAVA_LANG_SHORT -> ConstantJavaType.ABBR_SHORT;
            case ConstantJavaType.LJAVA_LANG_INTEGER -> ConstantJavaType.ABBR_INTEGER;
            case ConstantJavaType.LJAVA_LANG_LONG -> ConstantJavaType.ABBR_LONG;
            case ConstantJavaType.LJAVA_LANG_FLOAT -> ConstantJavaType.ABBR_FLOAT;
            case ConstantJavaType.LJAVA_LANG_DOUBLE -> ConstantJavaType.ABBR_DOUBLE;
            case ConstantJavaType.LJAVA_LANG_CHARACTER -> ConstantJavaType.ABBR_CHARACTER;
            default -> type;
        };
    }

    /**
     * Gets widened type.
     *
     * @param leftType  the left type
     * @param rightType the right type
     * @return the widened type
     */
    public static String getWidenedType(String leftType, String rightType) {
        // Get primitive types (unwrap if needed)
        String left = getPrimitiveType(leftType);
        String right = getPrimitiveType(rightType);

        // byte, short, char promote to int for operations
        if (ConstantJavaType.ABBR_BYTE.equals(left) || ConstantJavaType.ABBR_SHORT.equals(left) || ConstantJavaType.ABBR_CHARACTER.equals(left)) {
            left = ConstantJavaType.ABBR_INTEGER;
        }
        if (ConstantJavaType.ABBR_BYTE.equals(right) || ConstantJavaType.ABBR_SHORT.equals(right) || ConstantJavaType.ABBR_CHARACTER.equals(right)) {
            right = ConstantJavaType.ABBR_INTEGER;
        }

        // Type widening rules: double > float > long > int
        if (ConstantJavaType.ABBR_DOUBLE.equals(left) || ConstantJavaType.ABBR_DOUBLE.equals(right)) {
            return ConstantJavaType.ABBR_DOUBLE;
        }
        if (ConstantJavaType.ABBR_FLOAT.equals(left) || ConstantJavaType.ABBR_FLOAT.equals(right)) {
            return ConstantJavaType.ABBR_FLOAT;
        }
        if (ConstantJavaType.ABBR_LONG.equals(left) || ConstantJavaType.ABBR_LONG.equals(right)) {
            return ConstantJavaType.ABBR_LONG;
        }
        return ConstantJavaType.ABBR_INTEGER;
    }

    /**
     * Get the wrapper type for a primitive type.
     *
     * @param primitiveType primitive type descriptor (e.g., "I", "D")
     * @return wrapper type descriptor (e.g., "Ljava/lang/Integer;", "Ljava/lang/Double;")
     */
    private static String getWrapperType(String primitiveType) {
        return switch (primitiveType) {
            case ConstantJavaType.ABBR_BOOLEAN -> ConstantJavaType.LJAVA_LANG_BOOLEAN;
            case ConstantJavaType.ABBR_BYTE -> ConstantJavaType.LJAVA_LANG_BYTE;
            case ConstantJavaType.ABBR_CHARACTER -> ConstantJavaType.LJAVA_LANG_CHARACTER;
            case ConstantJavaType.ABBR_SHORT -> ConstantJavaType.LJAVA_LANG_SHORT;
            case ConstantJavaType.ABBR_INTEGER -> ConstantJavaType.LJAVA_LANG_INTEGER;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaType.LJAVA_LANG_LONG;
            case ConstantJavaType.ABBR_FLOAT -> ConstantJavaType.LJAVA_LANG_FLOAT;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaType.LJAVA_LANG_DOUBLE;
            default -> null;
        };
    }

    /**
     * Check if a value of fromType can be assigned to a variable of toType.
     * <p>
     * Handles:
     * - Exact type matches
     * - Primitive-to-wrapper boxing (int → Integer, double → Double, etc.)
     * - Wrapper-to-primitive unboxing (Integer → int, Double → double, etc.)
     * - Widening primitive conversions (int → long, int → double, float → double, etc.)
     * - Object hierarchy (String → Object, Integer → Number → Object)
     * - Narrowing conversions are REJECTED (long → int, double → int)
     *
     * @param fromType JVM type descriptor of source value (e.g., "I", "Ljava/lang/String;")
     * @param toType   JVM type descriptor of target type (e.g., "Ljava/lang/Integer;", "Ljava/lang/Object;")
     * @return true if fromType is assignable to toType
     */
    public static boolean isAssignable(String fromType, String toType) {
        if (fromType == null || toType == null) {
            return false;
        }

        // Exact match
        if (fromType.equals(toType)) {
            return true;
        }

        // Handle primitive to wrapper boxing
        if (TypeConversionUtils.isPrimitiveType(fromType) && !TypeConversionUtils.isPrimitiveType(toType)) {
            String wrapperType = getWrapperType(fromType);
            if (wrapperType.equals(toType)) {
                return true; // Direct boxing: int → Integer
            }
            // After boxing, check object hierarchy (e.g., int → Integer → Number)
            return isObjectAssignable(wrapperType, toType);
        }

        // Handle wrapper to primitive unboxing
        if (!TypeConversionUtils.isPrimitiveType(fromType) && TypeConversionUtils.isPrimitiveType(toType)) {
            String primitiveType = getPrimitiveType(fromType);
            // getPrimitiveType returns the primitive type for wrappers, or the type unchanged for non-wrappers
            // Check if it's actually a primitive after conversion
            if (TypeConversionUtils.isPrimitiveType(primitiveType)) {
                if (primitiveType.equals(toType)) {
                    return true; // Direct unboxing: Integer → int
                }
                // Wrapper to different primitive requires unboxing + widening
                return isPrimitiveWidening(primitiveType, toType);
            }
            // fromType is not a wrapper type, so cannot unbox to primitive
            return false;
        }

        // Handle widening primitive conversions
        if (TypeConversionUtils.isPrimitiveType(fromType) && TypeConversionUtils.isPrimitiveType(toType)) {
            return isPrimitiveWidening(fromType, toType);
        }

        // Handle object hierarchy (both are reference types)
        if (!TypeConversionUtils.isPrimitiveType(fromType) && !TypeConversionUtils.isPrimitiveType(toType)) {
            return isObjectAssignable(fromType, toType);
        }

        return false;
    }

    private static boolean isCallable(Swc4jAstTsTypeLit typeLit) {
        return typeLit.getMembers().size() == 1 && typeLit.getMembers().get(0) instanceof Swc4jAstTsCallSignatureDecl;
    }

    private static boolean isCharacter(String type) {
        return ConstantJavaType.ABBR_CHARACTER.equals(TypeConversionUtils.getPrimitiveType(type));
    }

    private static boolean isIndexed(Swc4jAstTsTypeLit typeLit) {
        return typeLit.getMembers().size() == 1
                && typeLit.getMembers().get(0) instanceof Swc4jAstTsIndexSignature indexSignature
                && indexSignature.getParams().size() == 1;
    }

    private static boolean isNullType(ISwc4jAstTsType tsType) {
        return tsType instanceof Swc4jAstTsParenthesizedType parenthesizedType
                ? isNullType(parenthesizedType.getTypeAnn())
                : tsType instanceof Swc4jAstTsKeywordType keywordType && switch (keywordType.getKind()) {
            case TsNeverKeyword, TsNullKeyword, TsUndefinedKeyword, TsVoidKeyword -> true;
            default -> false;
        };
    }

    private static boolean isNullable(ISwc4jAstTsType tsType) {
        return tsType instanceof Swc4jAstTsParenthesizedType parenthesizedType
                ? isNullable(parenthesizedType.getTypeAnn())
                : tsType instanceof Swc4jAstTsUnionType unionType
                ? unionType.getTypes().stream().anyMatch(TypeResolver::isNullable)
                : tsType instanceof Swc4jAstTsKeywordType keywordType && switch (keywordType.getKind()) {
            case TsAnyKeyword, TsNullKeyword, TsUnknownKeyword -> true;
            default -> false;
        };
    }

    /**
     * Check if an object type can be assigned to another object type.
     * <p>
     * Handles:
     * - Object hierarchy (String → Object, Integer → Number → Object)
     * - Wrapper class hierarchy (Integer/Long/Short/Byte → Number → Object)
     * - Any object → Object
     *
     * @param fromType object type descriptor (e.g., "Ljava/lang/String;")
     * @param toType   object type descriptor (e.g., "Ljava/lang/Object;")
     * @return true if fromType is assignable to toType
     */
    private static boolean isObjectAssignable(String fromType, String toType) {
        // Exact match
        if (fromType.equals(toType)) {
            return true;
        }

        // Everything is assignable to Object
        if (toType.equals(ConstantJavaType.LJAVA_LANG_OBJECT)) {
            return true;
        }

        // Number wrapper hierarchy: Integer/Long/Short/Byte/Float/Double → Number
        if (toType.equals(ConstantJavaType.LJAVA_LANG_NUMBER)) {
            return fromType.equals(ConstantJavaType.LJAVA_LANG_INTEGER) ||
                    fromType.equals(ConstantJavaType.LJAVA_LANG_LONG) ||
                    fromType.equals(ConstantJavaType.LJAVA_LANG_SHORT) ||
                    fromType.equals(ConstantJavaType.LJAVA_LANG_BYTE) ||
                    fromType.equals(ConstantJavaType.LJAVA_LANG_FLOAT) ||
                    fromType.equals(ConstantJavaType.LJAVA_LANG_DOUBLE);
        }

        // List interface hierarchy: ArrayList/LinkedList → List
        if (toType.equals(ConstantJavaType.LJAVA_UTIL_LIST)) {
            return fromType.equals(ConstantJavaType.LJAVA_UTIL_ARRAYLIST) ||
                    fromType.equals(ConstantJavaType.LJAVA_UTIL_LINKEDLIST);
        }

        // Map interface hierarchy: LinkedHashMap/HashMap → Map
        if (toType.equals(ConstantJavaType.LJAVA_UTIL_MAP)) {
            return fromType.equals(ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP) ||
                    fromType.equals(ConstantJavaType.LJAVA_UTIL_HASHMAP);
        }

        // For other object types, we'd need full class hierarchy information
        // For now, we only support the common cases above
        return false;
    }

    /**
     * Check if a primitive type can be widened to another primitive type.
     * <p>
     * Widening conversions allowed:
     * - byte → short, int, long, float, double
     * - short → int, long, float, double
     * - char → int, long, float, double
     * - int → long, float, double
     * - long → float, double
     * - float → double
     * <p>
     * Narrowing conversions are NOT allowed (e.g., long → int, double → float)
     *
     * @param fromPrimitive primitive type descriptor (e.g., "I", "D")
     * @param toPrimitive   primitive type descriptor (e.g., "J", "D")
     * @return true if widening conversion is allowed
     */
    private static boolean isPrimitiveWidening(String fromPrimitive, String toPrimitive) {
        // Same primitive type
        if (fromPrimitive.equals(toPrimitive)) {
            return true;
        }

        // Widening conversions matrix
        return switch (fromPrimitive) {
            case ConstantJavaType.ABBR_BYTE -> // byte
                    toPrimitive.equals(ConstantJavaType.ABBR_SHORT) || toPrimitive.equals(ConstantJavaType.ABBR_INTEGER) || toPrimitive.equals(ConstantJavaType.ABBR_LONG) ||
                            toPrimitive.equals(ConstantJavaType.ABBR_FLOAT) || toPrimitive.equals(ConstantJavaType.ABBR_DOUBLE);
            case ConstantJavaType.ABBR_SHORT -> // short
                    toPrimitive.equals(ConstantJavaType.ABBR_INTEGER) || toPrimitive.equals(ConstantJavaType.ABBR_LONG) ||
                            toPrimitive.equals(ConstantJavaType.ABBR_FLOAT) || toPrimitive.equals(ConstantJavaType.ABBR_DOUBLE);
            case ConstantJavaType.ABBR_CHARACTER -> // char
                    toPrimitive.equals(ConstantJavaType.ABBR_INTEGER) || toPrimitive.equals(ConstantJavaType.ABBR_LONG) ||
                            toPrimitive.equals(ConstantJavaType.ABBR_FLOAT) || toPrimitive.equals(ConstantJavaType.ABBR_DOUBLE);
            case ConstantJavaType.ABBR_INTEGER -> // int
                    toPrimitive.equals(ConstantJavaType.ABBR_LONG) || toPrimitive.equals(ConstantJavaType.ABBR_FLOAT) || toPrimitive.equals(ConstantJavaType.ABBR_DOUBLE);
            case ConstantJavaType.ABBR_LONG -> // long
                    toPrimitive.equals(ConstantJavaType.ABBR_FLOAT) || toPrimitive.equals(ConstantJavaType.ABBR_DOUBLE);
            case ConstantJavaType.ABBR_FLOAT -> // float
                    toPrimitive.equals(ConstantJavaType.ABBR_DOUBLE);
            default -> false;
        };
    }

    @SuppressWarnings("unchecked")
    private static <E extends Throwable> RuntimeException throwUnchecked(Throwable throwable) throws E {
        throw (E) throwable;
    }

    /**
     * Find the variables whose types decide the type of a value, and remember that a variable gets the value.
     *
     * @param expr        the value
     * @param declaration the declaration of the variable that gets the value
     * @param type        the current type of this variable
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public void addInferredSources(ISwc4jAstExpr expr, ISwc4jAst declaration, String type)
            throws Swc4jByteCodeCompilerException {
        if (!TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))) {
            return;
        }
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            addInferredSources(parenExpr.getExpr(), declaration, type);
        } else if (expr instanceof Swc4jAstCondExpr condExpr) {
            addInferredSources(condExpr.getCons(), declaration, type);
            addInferredSources(condExpr.getAlt(), declaration, type);
        } else if (expr instanceof Swc4jAstUnaryExpr unaryExpr && unaryExpr.getOp() == Swc4jAstUnaryOp.Minus) {
            addInferredSources(unaryExpr.getArg(), declaration, type);
        } else if (expr instanceof Swc4jAstBinExpr binExpr && (binExpr.getOp() == Swc4jAstBinaryOp.Add
                || binExpr.getOp() == Swc4jAstBinaryOp.Sub || binExpr.getOp() == Swc4jAstBinaryOp.Mul)) {
            addInferredSources(binExpr.getLeft(), declaration, type);
            addInferredSources(binExpr.getRight(), declaration, type);
        } else if (expr instanceof Swc4jAstIdent || expr instanceof Swc4jAstMemberExpr) {
            ValueLocation location = ValueLocation.of(compiler, expr);
            ISwc4jAst source = location == null ? null : location.getInferredDeclaration();
            if (source != null) {
                compiler.getMemory().getInferredTypes().addTarget(source, declaration, type);
            }
        }
    }

    /**
     * Add the function types of instance methods for indexed access.
     */
    private void addMethodTypes(JavaTypeInfo typeInfo, Map<String, GenericTypeInfo.ElementType> types) {
        Set<MethodInfo> accessors = new HashSet<>();
        typeInfo.getProperties().values().forEach(propertyInfo ->
                Collections.addAll(accessors, propertyInfo.getter(), propertyInfo.setter()));
        typeInfo.getMethods().forEach((name, methodInfos) -> {
            List<MethodInfo> declaredMethodInfos = methodInfos.stream()
                    .filter(methodInfo -> !methodInfo.isStatic() && !methodInfo.isDefaultOverload()
                            && methodInfo.access() == MemberAccess.PUBLIC && !name.startsWith("<")
                            && !accessors.contains(methodInfo)).toList();
            if (declaredMethodInfos.size() == 1) {
                try {
                    MethodInfo method = declaredMethodInfos.get(0);
                    var function = compiler.getFunctionTypeResolver().getFunctionType(method);
                    int required = methodInfos.stream().filter(other -> method.descriptor().equals(other.signature().fullDescriptor()))
                            .mapToInt(other -> ScoreUtils.parseParameterDescriptors(other.descriptor()).size())
                            .min().orElse(function.genericTypeInfo().getParameterTypes().size());
                    types.putIfAbsent(name, function.withTypeInfo(function.genericTypeInfo().withRequiredParameterCount(required)));
                } catch (Swc4jByteCodeCompilerException e) {
                    throw TypeResolver.<RuntimeException>throwUnchecked(e);
                }
            }
        });
    }

    /**
     * Get the type of the result of a function from its annotation or from its return statements.
     *
     * @param function     the function or null if there is no annotation
     * @param functionBody the body or null
     * @return the return type info
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public ReturnTypeInfo analyzeReturnType(
            Swc4jAstFunction function,
            Swc4jAstFunctionBody functionBody) throws Swc4jByteCodeCompilerException {
        // Check for explicit return type annotation first
        if (function != null) {
            var returnTypeOpt = function.getReturnType();
            if (returnTypeOpt.isPresent()) {
                return analyzeReturnTypeFromAnnotation(returnTypeOpt.get());
            }
        }

        // Fall back to type inference from body
        GenericTypeInfo.ElementType returnType = functionBody == null ? null : inferReturnType(functionBody);
        return returnType == null ? new ReturnTypeInfo(ReturnType.VOID, 0, null, null) : createReturnTypeInfo(returnType);
    }

    /**
     * Get the return type info of an annotation.
     *
     * @param typeAnn the annotation
     * @return the return type info
     * @throws Swc4jByteCodeCompilerException if the type cannot be resolved
     */
    public ReturnTypeInfo analyzeReturnTypeFromAnnotation(Swc4jAstTsTypeAnn typeAnn)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstTsType tsType = typeAnn.getTypeAnn();
        return ReturnTypeInfo.of(getSourceCode(), tsType, mapTsTypeToDescriptor(tsType), getGenericTypeInfo(tsType));
    }

    private String checkValueType(ISwc4jAst ast, String descriptor) throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.ABBR_VOID.equals(descriptor)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast,
                    "void is only allowed as the type of a result");
        }
        return descriptor;
    }

    /**
     * Create the return type info of a type.
     *
     * @param elementType the type
     * @return the return type info
     */
    public ReturnTypeInfo createReturnTypeInfo(GenericTypeInfo.ElementType elementType) {
        ReturnTypeInfo returnTypeInfo = createReturnTypeInfoFromDescriptor(elementType.type());
        return elementType.genericTypeInfo() == null ? returnTypeInfo : new ReturnTypeInfo(
                returnTypeInfo.type(), returnTypeInfo.maxStack(), returnTypeInfo.descriptor(),
                elementType.genericTypeInfo());
    }

    /**
     * Creates a ReturnTypeInfo from a JVM type descriptor.
     *
     * @param descriptor the JVM type descriptor (e.g., "I", "Ljava/lang/String;")
     * @return ReturnTypeInfo based on the descriptor
     */
    public ReturnTypeInfo createReturnTypeInfoFromDescriptor(String descriptor) {
        if (descriptor == null) {
            return new ReturnTypeInfo(ReturnType.OBJECT, 0, ConstantJavaType.LJAVA_LANG_OBJECT, null);
        }
        return switch (descriptor) {
            case ConstantJavaType.ABBR_VOID -> new ReturnTypeInfo(ReturnType.VOID, 0, null, null);
            case ConstantJavaType.ABBR_BOOLEAN -> new ReturnTypeInfo(ReturnType.BOOLEAN, 0, null, null);
            case ConstantJavaType.ABBR_BYTE -> new ReturnTypeInfo(ReturnType.BYTE, 0, null, null);
            case ConstantJavaType.ABBR_CHARACTER -> new ReturnTypeInfo(ReturnType.CHAR, 0, null, null);
            case ConstantJavaType.ABBR_SHORT -> new ReturnTypeInfo(ReturnType.SHORT, 0, null, null);
            case ConstantJavaType.ABBR_INTEGER -> new ReturnTypeInfo(ReturnType.INT, 0, null, null);
            case ConstantJavaType.ABBR_LONG -> new ReturnTypeInfo(ReturnType.LONG, 0, null, null);
            case ConstantJavaType.ABBR_FLOAT -> new ReturnTypeInfo(ReturnType.FLOAT, 0, null, null);
            case ConstantJavaType.ABBR_DOUBLE -> new ReturnTypeInfo(ReturnType.DOUBLE, 0, null, null);
            case ConstantJavaType.LJAVA_LANG_STRING -> new ReturnTypeInfo(ReturnType.STRING, 0, descriptor, null);
            default -> new ReturnTypeInfo(ReturnType.OBJECT, 0, descriptor, null);
        };
    }

    /**
     * Get the type of a variable from its annotation or from its initializer.
     *
     * @param bindingIdent the variable
     * @param init         the initializer
     * @param isConst      true if the variable is a constant
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType extractElementType(
            Swc4jAstBindingIdent bindingIdent,
            Optional<ISwc4jAstExpr> init,
            boolean isConst) throws Swc4jByteCodeCompilerException {
        return bindingIdent.getTypeAnn().isPresent() ? toValueType(bindingIdent.getTypeAnn().get().getTypeAnn())
                : inferDeclaredType(bindingIdent, init, isConst);
    }

    /**
     * Get the declared content of a collection.
     *
     * @param typeAnn the type annotation
     * @return the type info, or null if there is no annotation or if it is no collection
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public GenericTypeInfo extractGenericTypeInfo(Optional<Swc4jAstTsTypeAnn> typeAnn)
            throws Swc4jByteCodeCompilerException {
        return typeAnn.isEmpty() ? null : getGenericTypeInfo(typeAnn.get().getTypeAnn());
    }

    /**
     * Get the name of the member in a member expression.
     *
     * @param memberExpr the member expression
     * @return the name, or null if the program calculates it
     */
    public String extractMemberExprPropName(Swc4jAstMemberExpr memberExpr) {
        if (memberExpr.getProp() instanceof Swc4jAstIdentName identName) {
            return identName.getSym();
        }
        if (memberExpr.getProp() instanceof Swc4jAstPrivateName privateName) {
            return privateName.getName();
        }
        return memberExpr.getProp() instanceof Swc4jAstComputedPropName computedPropName
                ? AstUtils.extractPropertyName(computedPropName) : null;
    }

    /**
     * Get the type of a parameter from its annotation.
     *
     * @param pat the parameter
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType extractParameterElementType(ISwc4jAstPat pat)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType cached = compiler.getMemory().getDefaultTypes().get(pat);
        if (cached != null) {
            return cached;
        }
        if (pat instanceof Swc4jAstAssignPat assignPat && getTypeAnn(assignPat.getLeft()).isEmpty()) {
            GenericTypeInfo.ElementType type = inferDeclaredType(pat, Optional.of(assignPat.getRight()), false);
            compiler.getMemory().getDefaultTypes().put(pat, type);
            return type;
        }
        GenericTypeInfo.ElementType type = new GenericTypeInfo.ElementType(
                extractParameterType(pat), pat instanceof Swc4jAstAssignPat assignPat
                ? extractGenericTypeInfo(getTypeAnn(assignPat.getLeft())) : extractGenericTypeInfo(getTypeAnn(pat)));
        return isOptional(pat) ? toOptionalType(type) : type;
    }

    /**
     * Extracts the parameter name from a pattern.
     *
     * @param pat the pattern
     * @return the parameter name, or null if not found
     */
    public String extractParameterName(ISwc4jAstPat pat) {
        if (pat instanceof Swc4jAstRestPat restPat) {
            ISwc4jAstPat arg = restPat.getArg();
            if (arg instanceof Swc4jAstBindingIdent bindingIdent) {
                return bindingIdent.getId().getSym();
            }
        } else if (pat instanceof Swc4jAstBindingIdent bindingIdent) {
            return bindingIdent.getId().getSym();
        } else if (pat instanceof Swc4jAstAssignPat assignPat) {
            // Default parameter - extract name from left side
            return extractParameterName(assignPat.getLeft());
        }
        return null;
    }

    /**
     * Extracts the parameter type descriptor from a pattern. An optional parameter of a primitive type has the
     * wrapper type, because null stands for a missing argument.
     *
     * @param pat the parameter pattern
     * @return the parameter type descriptor
     * @throws Swc4jByteCodeCompilerException if type extraction fails
     */
    public String extractParameterType(ISwc4jAstPat pat) throws Swc4jByteCodeCompilerException {
        var cached = compiler.getMemory().getDefaultTypes().get(pat);
        if (cached != null) {
            return cached.type();
        }
        if (pat instanceof Swc4jAstAssignPat assignPat) {
            return getTypeAnn(assignPat.getLeft()).isEmpty() ? extractParameterElementType(pat).type()
                    : extractParameterType(assignPat.getLeft());
        }
        Optional<Swc4jAstTsTypeAnn> typeAnn = getTypeAnn(pat);
        boolean isRest = pat instanceof Swc4jAstRestPat;
        if (typeAnn.isEmpty()) {
            return isRest ? ConstantJavaType.ARRAY_LJAVA_LANG_OBJECT : ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        ISwc4jAstTsType tsType = typeAnn.get().getTypeAnn();
        String type = toValueType(tsType).type();
        if (isRest && !TypeConversionUtils.isArrayDescriptor(type)) {
            GenericTypeInfo genericTypeInfo = getGenericTypeInfo(tsType);
            if (genericTypeInfo == null || !genericTypeInfo.isArray() || genericTypeInfo.getElementType() == null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), pat, "A rest parameter needs an array type");
            }
            return ConstantJavaType.ARRAY_PREFIX + genericTypeInfo.getElementType().type();
        }
        return isOptional(pat) ? TypeConversionUtils.getWrapperType(type) : type;
    }

    /**
     * Find the member of an enum that a type names, which is a type with only this value.
     */
    private GenericTypeInfo.EnumMember findEnumMember(String typeName) throws Swc4jByteCodeCompilerException {
        int lastDot = typeName.lastIndexOf('.');
        JavaTypeInfo typeInfo = lastDot < 0 ? null : resolveClass(typeName.substring(0, lastDot));
        String memberName = typeName.substring(lastDot + 1);
        return typeInfo != null && typeInfo.isEnum() && typeInfo.getEnumValues().containsKey(memberName)
                ? new GenericTypeInfo.EnumMember("L" + typeInfo.getInternalName() + ";", memberName) : null;
    }

    /**
     * Find a variable that is declared outside of functions and classes.
     *
     * @param name the name
     * @return the field that contains the value, or null if there is no such variable
     * @throws Swc4jByteCodeCompilerException if the type of the variable is not known yet
     */
    public MemberResolver.ResolvedField findModuleVariable(String name) throws Swc4jByteCodeCompilerException {
        var memory = compiler.getMemory();
        String packageName = memory.getScopedPackage().getCurrentPackage();
        while (true) {
            String className = memory.getScopedStandaloneFunctionRegistry().getDummyClassName(packageName);
            if (className != null) {
                String internalName = packageName.isEmpty()
                        ? className : packageName.replace('.', '/') + "/" + className;
                FieldInfo fieldInfo = memory.getScopedJavaTypeRegistry().resolveByInternalName(internalName).getField(name);
                if (fieldInfo != null) {
                    if (fieldInfo.descriptor() == null) {
                        throw new PendingTypeException("the variable " + name);
                    }
                    return new MemberResolver.ResolvedField(internalName, fieldInfo);
                }
            }
            if (packageName.isEmpty()) {
                return null;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
    }

    /**
     * Find a declared alias from the innermost namespace outwards. A class with the same name hides an alias of an
     * outer namespace.
     */
    private ScopedTypeAliasRegistry.TypeAlias findTypeAlias(String typeName) {
        var memory = compiler.getMemory();
        String packageName = memory.getScopedPackage().getCurrentPackage();
        while (typeName != null) {
            String qualifiedName = packageName.isEmpty() ? typeName : packageName + "." + typeName;
            ScopedTypeAliasRegistry.TypeAlias typeAlias = getVisibleTypeAlias(qualifiedName);
            if (typeAlias != null || packageName.isEmpty()
                    || memory.getScopedJavaTypeRegistry().getVisibleType(qualifiedName) != null) {
                return typeAlias;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
        return null;
    }

    /**
     * Find the type that a name stands for at the current position.
     *
     * @param typeName the simple or qualified name
     * @param typeArgs the type arguments or null
     * @return the type descriptor or null if there is no such type
     */
    private String findTypeDescriptor(String typeName, Swc4jAstTsTypeParamInstantiation typeArgs)
            throws Swc4jByteCodeCompilerException {
        var memory = compiler.getMemory();
        ScopedJavaTypeRegistry registry = memory.getScopedJavaTypeRegistry();
        JavaTypeInfo typeInfo = registry.getLocalType(typeName);
        if (typeInfo != null) {
            return "L" + typeInfo.getInternalName() + ";";
        }
        // The innermost namespace that has the name wins
        String packageName = memory.getScopedPackage().getCurrentPackage();
        while (true) {
            String qualifiedName = packageName.isEmpty() ? typeName : packageName + "." + typeName;
            typeInfo = registry.getVisibleType(qualifiedName);
            if (typeInfo != null) {
                return "L" + typeInfo.getInternalName() + ";";
            }
            ScopedTypeAliasRegistry.TypeAlias typeAlias = getVisibleTypeAlias(qualifiedName);
            if (typeAlias != null) {
                return resolveTypeAlias(typeAlias, typeArgs).type();
            }
            if (packageName.isEmpty()) {
                break;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
        String javaTypeName = memory.getScopedTypeAliasRegistry().getGlobalAliases().get(typeName);
        if (javaTypeName != null || getPrimitiveDescriptor(typeName) != null) {
            return mapJavaTypeNameToDescriptor(javaTypeName == null ? typeName : javaTypeName);
        }
        Class<?> clazz = memory.getClassResolver().resolveNestedOrNull(typeName);
        String packagePrefix = compiler.getOptions().packagePrefix();
        if (clazz == null && packagePrefix != null && !packagePrefix.isEmpty()) {
            clazz = memory.getClassResolver().resolveNestedOrNull(packagePrefix + "." + typeName);
        }
        int firstDot = typeName.indexOf('.');
        if (clazz == null && firstDot > 0) {
            // The name of a nested class can start with an imported class
            typeInfo = registry.getVisibleType(typeName.substring(0, firstDot));
            if (typeInfo != null && typeInfo.isImported()) {
                clazz = memory.getClassResolver().resolveNestedOrNull(
                        typeInfo.getInternalName().replace('/', '.') + typeName.substring(firstDot));
            }
        }
        return clazz == null ? null : clazz.descriptorString();
    }

    /**
     * Get the type that can hold the values of two types.
     *
     * @param type1 the type descriptor or null for the null literal
     * @param type2 the type descriptor or null for the null literal
     * @return the type descriptor or null if both are null
     */
    public String getCommonType(String type1, String type2) {
        if (type1 == null || type2 == null) {
            String type = type1 == null ? type2 : type1;
            return type == null ? null : TypeConversionUtils.getWrapperType(type);
        }
        if (type1.equals(type2)) {
            return type1;
        }
        if (ConstantJavaType.ABBR_VOID.equals(type1) || ConstantJavaType.ABBR_VOID.equals(type2)) {
            // A missing value is null
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        if (TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type1))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type2))) {
            boolean isPrimitive = TypeConversionUtils.isPrimitiveType(type1) && TypeConversionUtils.isPrimitiveType(type2);
            String primitiveType = TypeConversionUtils.getPrimitiveType(type1);
            // Two forms of the same type do not have to become an int
            String type = primitiveType.equals(TypeConversionUtils.getPrimitiveType(type2))
                    ? primitiveType : getWidenedType(type1, type2);
            return isPrimitive ? type : TypeConversionUtils.getWrapperType(type);
        }
        String wrapperType1 = TypeConversionUtils.getWrapperType(type1);
        String wrapperType2 = TypeConversionUtils.getWrapperType(type2);
        if (wrapperType1.equals(wrapperType2)) {
            return wrapperType1;
        }
        if (ClassHierarchyUtils.isAssignable(compiler, wrapperType1, wrapperType2)) {
            return wrapperType2;
        }
        if (ClassHierarchyUtils.isAssignable(compiler, wrapperType2, wrapperType1)) {
            return wrapperType1;
        }
        if (!TypeConversionUtils.isObjectDescriptor(wrapperType1) || !TypeConversionUtils.isObjectDescriptor(wrapperType2)) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        return "L" + ClassHierarchyUtils.getCommonSuperClass(compiler,
                TypeConversionUtils.descriptorToInternalName(wrapperType1),
                TypeConversionUtils.descriptorToInternalName(wrapperType2)) + ";";
    }

    /**
     * Get the type that can hold the values of two types.
     *
     * @param type1 the type or null if there is none
     * @param type2 the type or null if there is none
     * @return the type or null if there is none
     */
    public GenericTypeInfo.ElementType getCommonType(
            GenericTypeInfo.ElementType type1, GenericTypeInfo.ElementType type2) {
        // An expression that does not end normally has no value
        if (type1 == null || type1.isKind(GenericTypeInfo.Kind.NEVER)) {
            return type2;
        }
        if (type2 == null || type2.isKind(GenericTypeInfo.Kind.NEVER) || type1.equals(type2)) {
            return type1;
        }
        if (type1.equals(GenericTypeInfo.ElementType.NULL_RESULT)) {
            return toOptionalType(type2);
        }
        if (type2.equals(GenericTypeInfo.ElementType.NULL_RESULT)) {
            return toOptionalType(type1);
        }
        if (type1.isKind(GenericTypeInfo.Kind.FUNCTION) && type2.isKind(GenericTypeInfo.Kind.FUNCTION)) {
            GenericTypeInfo first = type1.genericTypeInfo();
            GenericTypeInfo second = type2.genericTypeInfo();
            if (first.getParameterTypes().size() < second.getParameterTypes().size()) {
                return getCommonType(type2, type1);
            }
            if (first.getParameterTypes().subList(0, second.getParameterTypes().size()).equals(second.getParameterTypes())) {
                GenericTypeInfo.ElementType result = getCommonType(first.getReturnType(), second.getReturnType());
                try {
                    int required = Math.max(first.getRequiredParameterCount(), second.getRequiredParameterCount());
                    var sam = compiler.getMemory().getScopedFunctionalInterfaceRegistry().getSamMethodInfo(
                            TypeConversionUtils.descriptorToInternalName(type1.type()));
                    List<String> slots = new ArrayList<>();
                    for (int i = 0; i < first.getParameterTypes().size(); i++) {
                        var parameter = first.getParameterTypes().get(i);
                        slots.add(required >= 0 && i >= required ? parameter.getBoxedType() : parameter.type());
                    }
                    String descriptor = compiler.getFunctionTypeResolver().getInterfaceDescriptor(
                            slots, result.type(), sam != null && sam.isVarArgs(), required);
                    return new GenericTypeInfo.ElementType(descriptor,
                            GenericTypeInfo.ofFunction(first.getParameterTypes(), result).withRequiredParameterCount(required));
                } catch (Swc4jByteCodeCompilerException e) {
                    throw TypeResolver.<RuntimeException>throwUnchecked(e);
                }
            }
        }
        String type = getCommonType(type1.type(), type2.type());
        if ((type1.isKind(GenericTypeInfo.Kind.UNION) || type2.isKind(GenericTypeInfo.Kind.UNION)
                || isObjectShape(type1) && isObjectShape(type2))
                && ConstantJavaType.LJAVA_LANG_OBJECT.equals(type) && type1.type() != null && type2.type() != null
                && !ArithmeticUtils.isUnknown(compiler, type1) && !ArithmeticUtils.isUnknown(compiler, type2)) {
            return getUnionType(type1, type2);
        }
        GenericTypeInfo typeInfo1 = type1.genericTypeInfo();
        GenericTypeInfo typeInfo2 = type2.genericTypeInfo();
        if (type1.type() == null || type2.type() == null) {
            return new GenericTypeInfo.ElementType(type, type1.type() == null ? typeInfo2 : typeInfo1);
        }
        if (typeInfo1 == null || typeInfo2 == null || ConstantJavaType.LJAVA_LANG_OBJECT.equals(type)
                && !(type1.type().equals(type) && type2.type().equals(type))) {
            return new GenericTypeInfo.ElementType(type, null);
        }
        GenericTypeInfo typeInfo = null;
        if (typeInfo1.equals(typeInfo2)) {
            typeInfo = typeInfo1;
        } else if (typeInfo1.getLiterals() != null && typeInfo2.getLiterals() != null) {
            Set<Object> values = new HashSet<>(typeInfo1.getLiterals());
            values.addAll(typeInfo2.getLiterals());
            typeInfo = typeInfo1.isConstant() || typeInfo2.isConstant()
                    ? GenericTypeInfo.ofConstants(values) : GenericTypeInfo.ofLiterals(values);
        } else if (typeInfo1.getMembers() != null && typeInfo2.getMembers() != null) {
            typeInfo = GenericTypeInfo.ofUnion(List.of(typeInfo1, typeInfo2), () -> List.of(type1, type2));
        } else if (typeInfo1.isArray() && typeInfo2.isArray()
                || typeInfo1.isRecord() && typeInfo2.isRecord()
                && typeInfo1.getKeyType().equals(typeInfo2.getKeyType())) {
            GenericTypeInfo.ElementType elementType1 = typeInfo1.getElementType();
            GenericTypeInfo.ElementType elementType2 = typeInfo2.getElementType();
            if (elementType1 != null && elementType2 != null) {
                GenericTypeInfo.ElementType elementType = getCommonType(elementType1, elementType2);
                typeInfo = typeInfo1.isRecord() ? GenericTypeInfo.ofRecord(typeInfo1.getKeyType(), elementType)
                        : GenericTypeInfo.ofArray(elementType);
            }
        }
        return new GenericTypeInfo.ElementType(type, typeInfo);
    }

    private String getCommonUnionType(String type1, String type2) {
        String type = getCommonType(type1, type2);
        // The members of these classes have no meaning in TypeScript
        return ConstantJavaType.LJAVA_LANG_NUMBER.equals(type) || "Ljava/lang/Enum;".equals(type)
                ? ConstantJavaType.LJAVA_LANG_OBJECT : type;
    }

    /**
     * Get the part of a type annotation that its descriptor cannot express.
     *
     * @param tsType the type
     * @return the information or null if there is none
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo getGenericTypeInfo(ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        typeInfoDepth++;
        try {
            return mapGenericTypeInfo(tsType);
        } finally {
            typeInfoDepth--;
        }
    }

    /**
     * Get the type of the members with some names. It is known later if one of the types is a type parameter.
     *
     * @param objectType the type of the object
     * @param indexType  the type of the names
     * @return the type, which is Object if it is not known
     */
    public GenericTypeInfo.ElementType getIndexedType(
            GenericTypeInfo.ElementType objectType, GenericTypeInfo.ElementType indexType) {
        boolean isVariable = Stream.of(objectType, indexType).anyMatch(
                type -> type.genericTypeInfo() != null && type.genericTypeInfo().getVariable() != null);
        if (isVariable) {
            return GenericTypeInfo.ElementType.OBJECT.withTypeInfo(
                    GenericTypeInfo.ofIndexedAccess(objectType, indexType, this::getIndexedType));
        }
        objectType = toVisibleType(objectType);
        Set<?> names = indexType.genericTypeInfo() == null ? null : indexType.genericTypeInfo().getLiterals();
        GenericTypeInfo.ElementType elementType = null;
        for (Object name : names == null ? Set.of() : names) {
            String key = name instanceof BigDecimal number ? number.stripTrailingZeros().toPlainString() : String.valueOf(name);
            GenericTypeInfo.ElementType memberType = objectType.isKind(GenericTypeInfo.Kind.TUPLE) && key.matches("0|[1-9][0-9]{0,8}")
                    ? objectType.genericTypeInfo().getElementType(Integer.parseInt(key)) : getMemberType(objectType, key);
            if (memberType == null) {
                return GenericTypeInfo.ElementType.OBJECT;
            }
            elementType = getCommonType(elementType, memberType);
        }
        return elementType == null ? GenericTypeInfo.ElementType.OBJECT : elementType;
    }

    /**
     * Get the types of an intersection that the value really has. In {@code string & { __brand: "id" }}, the object
     * type is only a mark for the type checker, because a string has no additional members.
     */
    private List<ISwc4jAstTsType> getIntersectionTypes(Swc4jAstTsIntersectionType intersectionType)
            throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstTsType> objectTypes = new ArrayList<>();
        List<ISwc4jAstTsType> otherTypes = new ArrayList<>();
        boolean isBranded = false;
        for (ISwc4jAstTsType tsType : intersectionType.getTypes()) {
            GenericTypeInfo.ElementType elementType = toElementType(tsType);
            boolean isObject = elementType.isKind(GenericTypeInfo.Kind.OBJECT);
            (isObject ? objectTypes : otherTypes).add(tsType);
            isBranded |= !isObject && (!TypeConversionUtils.isObjectDescriptor(elementType.type())
                    || TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(elementType.type()))
                    || ConstantJavaType.LJAVA_LANG_STRING.equals(elementType.type())
                    || ClassHierarchyUtils.isAssignable(compiler, elementType.type(), ConstantJavaType.LJAVA_UTIL_LIST));
        }
        // All values except for null and undefined belong to the type {}
        boolean isNonNullable = !otherTypes.isEmpty() && objectTypes.stream().allMatch(tsType ->
                tsType instanceof Swc4jAstTsTypeLit typeLit && typeLit.getMembers().isEmpty());
        // A record supplies fallback keys. Resolve named members and the primary JVM descriptor first.
        List<ISwc4jAstTsType> result = new ArrayList<>();
        List<ISwc4jAstTsType> records = new ArrayList<>();
        for (var part : isBranded || isNonNullable ? otherTypes : intersectionType.getTypes()) {
            (toElementType(part).isKind(GenericTypeInfo.Kind.RECORD) ? records : result).add(part);
        }
        result.addAll(records);
        return result;
    }

    /**
     * Get the type of a property of a type.
     *
     * @param elementType the type
     * @param name        the name of the property
     * @return the type or null if it is not known
     */
    public GenericTypeInfo.ElementType getMemberType(GenericTypeInfo.ElementType elementType, String name) {
        return getPropertyTypes(elementType, PropertyKind.DECLARED).get(name);
    }

    /**
     * Get the names of the members that an object of a type does not have to have.
     *
     * @param elementType the type
     * @return the names
     */
    public Set<String> getOptionalMembers(GenericTypeInfo.ElementType elementType) {
        if (elementType.genericTypeInfo() != null && elementType.genericTypeInfo().getMembers() != null) {
            return elementType.genericTypeInfo().getOptionalMembers();
        }
        Set<String> names = new HashSet<>();
        JavaTypeInfo typeInfo = !TypeConversionUtils.isObjectDescriptor(elementType.type()) ? null
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(elementType.type()));
        if (typeInfo != null) {
            typeInfo.getParentTypeInfos().forEach(parentTypeInfo -> names.addAll(getOptionalMembers(
                    new GenericTypeInfo.ElementType("L" + parentTypeInfo.getInternalName() + ";", null))));
            typeInfo.getProperties().forEach((name, propertyInfo) -> {
                if (typeInfo.isOptionalMethod(propertyInfo.getter())) {
                    names.add(name);
                } else {
                    names.remove(name);
                }
            });
            typeInfo.getMethods().forEach((name, methodInfos) -> {
                if (methodInfos.stream().filter(method -> !method.isDefaultOverload()).allMatch(typeInfo::isOptionalMethod)) {
                    names.add(name);
                } else {
                    names.remove(name);
                }
            });
        }
        return names;
    }

    private Set<String> getOptionalMembers(Swc4jAstTsTypeLit typeLit) throws Swc4jByteCodeCompilerException {
        Set<String> names = new HashSet<>();
        for (ISwc4jAstTsTypeElement element : typeLit.getMembers()) {
            ISwc4jAstExpr key = element instanceof Swc4jAstTsPropertySignature property && property.isOptional()
                    ? property.getKey() : element instanceof Swc4jAstTsMethodSignature method && method.isOptional()
                    ? method.getKey() : null;
            if (key != null) {
                names.add(AstUtils.extractSignatureName(compiler, key));
            }
        }
        return names;
    }

    /**
     * Resolve public members, including inherited type arguments, for an indexed access or an object copy.
     *
     * @param elementType the receiver
     * @param indexed     true for indexed access, false for enumerable properties only
     * @return the member types
     */
    public Map<String, GenericTypeInfo.ElementType> getMemberTypes(
            GenericTypeInfo.ElementType elementType, boolean indexed) {
        return getPropertyTypes(elementType, indexed ? PropertyKind.INDEXED : PropertyKind.ENUMERABLE);
    }

    private Map<String, GenericTypeInfo.ElementType> getPropertyTypes(
            GenericTypeInfo.ElementType elementType, PropertyKind kind) {
        if (elementType.isKind(GenericTypeInfo.Kind.INTERSECTION)) {
            Map<String, GenericTypeInfo.ElementType> members = new LinkedHashMap<>();
            for (var part : elementType.genericTypeInfo().getElementTypes()) {
                members.putAll(getPropertyTypes(part, kind));
            }
            return members;
        }
        if (elementType.genericTypeInfo() != null && elementType.genericTypeInfo().getMembers() != null) {
            return elementType.genericTypeInfo().getMembers();
        }
        Map<String, GenericTypeInfo.ElementType> types = new LinkedHashMap<>();
        JavaTypeInfo typeInfo = !TypeConversionUtils.isObjectDescriptor(elementType.type()) ? null
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(elementType.type()));
        if (typeInfo != null) {
            Map<Object, GenericTypeInfo.ElementType> typeArguments =
                    compiler.getMemberResolver().getTypeArguments(elementType, typeInfo.getInternalName());
            typeInfo.getParentTypeInfos().stream()
                    .filter(parentTypeInfo -> typeInfo.isInterface() || !parentTypeInfo.isInterface()
                            || typeInfo.isAbstract())
                    .forEach(parentTypeInfo -> types.putAll(getPropertyTypes(new GenericTypeInfo.ElementType(
                            "L" + parentTypeInfo.getInternalName() + ";", GenericTypeInfo.ofClass(
                            typeInfo.getParentTypeArguments(parentTypeInfo.getInternalName()))), kind)));
            if (kind == PropertyKind.INDEXED && (typeInfo.hasPendingDeclarations()
                    || !typeInfo.getPendingMethods().isEmpty()
                    || typeInfo.getFields().values().stream().anyMatch(field -> field.descriptor() == null))) {
                // Inference from a partially collected shape is provisional, including generic defaults.
                setPendingType();
            }
            typeInfo.getFields().forEach((name, fieldInfo) -> {
                if (!fieldInfo.isStatic() && fieldInfo.access() == MemberAccess.PUBLIC && fieldInfo.descriptor() != null) {
                    types.put(name, new GenericTypeInfo.ElementType(
                            fieldInfo.descriptor(), fieldInfo.genericTypeInfo()));
                }
            });
            typeInfo.getProperties().forEach((name, propertyInfo) -> {
                if ((kind != PropertyKind.ENUMERABLE || typeInfo.isInterface()) && propertyInfo.getter() != null
                        && !propertyInfo.getter().isStatic() && propertyInfo.getter().access() == MemberAccess.PUBLIC) {
                    types.put(name, new GenericTypeInfo.ElementType(
                            propertyInfo.getter().returnType(), propertyInfo.getter().signature().returnTypeInfo()));
                }
            });
            if (typeInfo.isDeclaredInTypeScript() && (kind == PropertyKind.INDEXED
                    || kind == PropertyKind.DECLARED && typeInfo.isInterface())) {
                addMethodTypes(typeInfo, types);
            }
            if (!typeArguments.isEmpty()) {
                // A type argument is an object in the class file
                types.replaceAll((name, type) -> {
                    GenericTypeInfo.ElementType argumentType = type.substitute(typeArguments);
                    return argumentType.type().equals(type.type()) ? argumentType
                            : new GenericTypeInfo.ElementType(argumentType.getBoxedType(), argumentType.genericTypeInfo());
                });
            }
        }
        return types;
    }

    /**
     * Get the number of the first arguments that a call needs.
     *
     * @param pats the parameters
     * @return the number
     */
    public int getRequiredParameterCount(List<? extends ISwc4jAstPat> pats) {
        int count = pats.size() - (!pats.isEmpty() && pats.get(pats.size() - 1) instanceof Swc4jAstRestPat ? 1 : 0);
        while (count > 0 && isOmittable(pats, count - 1)) {
            count--;
        }
        return count;
    }

    private String getSourceCode() {
        return compiler.getMemory().getScopedSourceCode().getSourceCode();
    }

    private Integer getTupleLiteralIndex(ISwc4jAstTsType indexType) {
        if (indexType instanceof Swc4jAstTsLitType litType && litType.getLit() instanceof Swc4jAstNumber number) {
            double value = number.getValue();
            if (value >= 0
                    && value == Math.floor(value)
                    && !Double.isInfinite(value)
                    && !Double.isNaN(value)
                    && value <= Integer.MAX_VALUE) {
                return (int) value;
            }
        }
        return null;
    }

    /**
     * Get the type annotation of a parameter or a variable.
     *
     * @param pat the name or the pattern
     * @return the type annotation
     */
    public Optional<Swc4jAstTsTypeAnn> getTypeAnn(ISwc4jAstPat pat) {
        return pat instanceof Swc4jAstBindingIdent bindingIdent ? bindingIdent.getTypeAnn()
                : pat instanceof Swc4jAstArrayPat arrayPat ? arrayPat.getTypeAnn()
                : pat instanceof Swc4jAstObjectPat objectPat ? objectPat.getTypeAnn()
                : pat instanceof Swc4jAstRestPat restPat ? restPat.getTypeAnn() : Optional.empty();
    }

    /** Look up the declaration without forcing the types of its other members. */
    private ScopedTypeAliasRegistry.TypeAlias getObjectAlias(ISwc4jAstTsType type) {
        if (type instanceof Swc4jAstTsTypeRef ref) {
            String name = AstUtils.extractQualifiedName(ref.getTypeName());
            if (!compiler.getMemory().getCompilationContext().isTypeParameter(name)) {
                var alias = findTypeAlias(name);
                if (alias != null && alias.type() instanceof Swc4jAstTsTypeLit) {
                    return alias;
                }
            }
        }
        return null;
    }

    private Map<String, GenericTypeInfo.ElementType> getTypeLiteralMembers(Swc4jAstTsTypeLit typeLit, String requested)
            throws Swc4jByteCodeCompilerException {
        Map<String, GenericTypeInfo.ElementType> members = new LinkedHashMap<>();
        for (ISwc4jAstTsTypeElement element : typeLit.getMembers()) {
            if (requested != null && !requested.equals(AstUtils.extractSignatureName(compiler, element))) {
                continue;
            }
            if (element instanceof Swc4jAstTsPropertySignature property) {
                GenericTypeInfo.ElementType type = toValueType(property.getTypeAnn());
                members.put(AstUtils.extractSignatureName(compiler, property.getKey()),
                        property.isOptional() ? toOptionalType(type) : type);
            } else if (element instanceof Swc4jAstTsMethodSignature method) {
                members.put(AstUtils.extractSignatureName(compiler, method.getKey()),
                        toFunctionType(method.getTypeParams(), method.getParams(), method.getTypeAnn()));
            } else if (element instanceof Swc4jAstTsGetterSignature getter) {
                members.put(AstUtils.extractSignatureName(compiler, getter.getKey()), toValueType(getter.getTypeAnn()));
            } else if (element instanceof Swc4jAstTsSetterSignature setter) {
                members.putIfAbsent(AstUtils.extractSignatureName(compiler, setter.getKey()),
                        toValueType(getTypeAnn((ISwc4jAstPat) setter.getParam())));
            }
        }
        return members;
    }

    private TypeScope getTypeScope() {
        return new TypeScope(compiler.getMemory().getScopedPackage().getCurrentPackage(),
                compiler.getMemory().getCompilationContext().getTypeParameterScopes());
    }

    private boolean isObjectShape(GenericTypeInfo.ElementType type) {
        return type.isKind(GenericTypeInfo.Kind.OBJECT) || ValueConversionUtils.isRecordSource(compiler, type.type());
    }

    /**
     * Get the union of two types. A number does not add another type of numbers.
     */
    private GenericTypeInfo.ElementType getUnionType(
            GenericTypeInfo.ElementType type1, GenericTypeInfo.ElementType type2) {
        List<GenericTypeInfo.ElementType> types = new ArrayList<>();
        for (GenericTypeInfo.ElementType type : type1.isKind(GenericTypeInfo.Kind.UNION)
                ? List.of(type1, type2) : List.of(type2, type1)) {
            for (GenericTypeInfo.ElementType unionType : type.isKind(GenericTypeInfo.Kind.UNION)
                    ? type.genericTypeInfo().getElementTypes() : List.of(type)) {
                boolean isNumber = TypeConversionUtils.isNumericPrimitive(
                        TypeConversionUtils.getPrimitiveType(unionType.type()));
                if (types.stream().noneMatch(otherType -> otherType.equals(unionType)
                        || otherType.getBoxedType().equals(unionType.getBoxedType())
                        && Objects.equals(otherType.genericTypeInfo(), unionType.genericTypeInfo())
                        || isNumber && TypeConversionUtils.isNumericPrimitive(
                        TypeConversionUtils.getPrimitiveType(otherType.type())))) {
                    types.add(unionType);
                }
            }
        }
        return types.size() == 1 ? types.get(0) : GenericTypeInfo.ElementType.OBJECT.withTypeInfo(
                GenericTypeInfo.ofUnion(List.copyOf(types), () -> types));
    }

    /**
     * Get the different types of a union without null and undefined.
     */
    private List<GenericTypeInfo.ElementType> getUnionTypes(Swc4jAstTsUnionType unionType)
            throws Swc4jByteCodeCompilerException {
        List<GenericTypeInfo.ElementType> elementTypes = new ArrayList<>();
        for (ISwc4jAstTsType tsType : unionType.getTypes()) {
            if (isNullType(tsType)) {
                continue;
            }
            GenericTypeInfo.ElementType elementType = toElementType(tsType);
            boolean isUnion = elementType.genericTypeInfo() != null && elementType.genericTypeInfo().getVariable() == null
                    && elementType.isKind(GenericTypeInfo.Kind.UNION);
            for (GenericTypeInfo.ElementType type : isUnion
                    ? elementType.genericTypeInfo().getElementTypes() : List.of(elementType)) {
                if (!elementTypes.contains(type)) {
                    elementTypes.add(type);
                }
            }
        }
        return elementTypes;
    }

    /**
     * Create the exception for a name that is unknown.
     *
     * @param ident the name
     * @return the exception
     * @throws Swc4jByteCodeCompilerException if a type with this name cannot be resolved
     */
    public Swc4jByteCodeCompilerException getUnresolvedException(Swc4jAstIdent ident)
            throws Swc4jByteCodeCompilerException {
        String name = ident.getSym();
        String message = "Unresolved identifier: " + name;
        if (resolveClass(name) != null) {
            message += ". It is a type, not a value";
        } else if (compiler.getMemory().getClassResolver().resolveOrNull("java.lang." + name) != null) {
            message += ". The class java.lang." + name + " has to be imported: import { " + name + " } from 'java.lang'";
        } else if (compiler.getMemory().getScopedStandaloneFunctionRegistry().getPackages().stream()
                .anyMatch(packageName -> packageName.equals(name) || packageName.endsWith("." + name))) {
            message += ". The namespace has no exported member with this name";
        }
        return new Swc4jByteCodeCompilerException(getSourceCode(), ident, message);
    }

    /**
     * Get the type of a variable of the current function, of an outer function or of the module.
     *
     * @param name the name
     * @return the type descriptor or null if there is no such variable
     * @throws Swc4jByteCodeCompilerException if the type of a module variable is not known yet
     */
    public String getVariableType(String name) throws Swc4jByteCodeCompilerException {
        String type = compiler.getMemory().getCompilationContext().getInferredType(name, null);
        if (type == null) {
            MemberResolver.ResolvedField field = findModuleVariable(name);
            type = field == null ? null : field.fieldInfo().descriptor();
        }
        return type;
    }

    private ScopedTypeAliasRegistry.TypeAlias getVisibleTypeAlias(String qualifiedName) {
        ScopedTypeAliasRegistry.TypeAlias typeAlias =
                compiler.getMemory().getScopedTypeAliasRegistry().getTypeAlias(qualifiedName);
        return typeAlias != null && compiler.getMemory().getScopedJavaTypeRegistry()
                .isVisible(typeAlias.isExported(), typeAlias.packageName()) ? typeAlias : null;
    }

    /**
     * Does a type declare a property or a method.
     *
     * @param elementType the type
     * @param name        the name of the member
     * @return true : yes, false : no
     */
    public boolean hasMember(GenericTypeInfo.ElementType elementType, String name) {
        return getMemberType(elementType, name) != null || TypeConversionUtils.isObjectDescriptor(elementType.type())
                && !ConstantJavaType.LJAVA_LANG_OBJECT.equals(elementType.type())
                && compiler.getMemberResolver().getMethods(
                TypeConversionUtils.descriptorToInternalName(elementType.type()), name).stream()
                .anyMatch(method -> !method.methodInfo().isStatic());
    }

    /**
     * Was a type ignored since {@link #resetPendingTypes()}, because it depends on a function whose type is inferred.
     *
     * @return true : yes, false : no
     */
    public boolean hasPendingTypes() {
        return hasPendingTypes;
    }

    private <T> T inTypeAlias(
            ScopedTypeAliasRegistry.TypeAlias typeAlias,
            Swc4jAstTsTypeParamInstantiation typeArgs,
            TypeSupplier<T> action) throws Swc4jByteCodeCompilerException {
        TypeParameterScope typeParameterScope = new TypeParameterScope();
        if (typeAlias.typeParamDecl() != null) {
            List<Swc4jAstTsTypeParam> typeParams = typeAlias.typeParamDecl().getParams();
            for (int i = 0; i < typeParams.size(); i++) {
                Swc4jAstTsTypeParam typeParam = typeParams.get(i);
                boolean hasTypeArg = typeArgs != null && i < typeArgs.getParams().size();
                typeParameterScope.addTypeParameter(typeParam.getName().getSym(),
                        hasTypeArg ? null : typeParam.getDefault().or(typeParam::getConstraint).orElse(null));
                if (hasTypeArg) {
                    // The type argument belongs to the scope that uses the alias
                    typeParameterScope.setTypeArgument(
                            typeParam.getName().getSym(), toElementType(typeArgs.getParams().get(i)));
                } else if (typeParam.getDefault().isPresent()) {
                    typeParameterScope.setTypeArgument(typeParam.getName().getSym(), inTypeScope(
                            new TypeScope(typeAlias.packageName(), List.of(typeParameterScope)),
                            () -> resolveDefault(typeParam)));
                }
            }
        }
        // The alias is resolved in its own namespace, and it does not see the type parameters around its use
        return inTypeScope(new TypeScope(typeAlias.packageName(),
                typeParameterScope.isEmpty() ? List.of() : List.of(typeParameterScope)), action);
    }

    private <T> T inTypeScope(TypeScope typeScope, TypeSupplier<T> action) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        List<TypeParameterScope> outerScopes = context.getTypeParameterScopes();
        compiler.getMemory().getScopedPackage().enterPackage(typeScope.packageName);
        context.setTypeParameterScopes(typeScope.typeParameterScopes);
        try {
            return action.get();
        } catch (Swc4jByteCodeCompilerException e) {
            // The members of a type are resolved by its methods, which cannot declare the exception
            throw TypeResolver.<RuntimeException>throwUnchecked(e);
        } finally {
            context.setTypeParameterScopes(outerScopes);
            compiler.getMemory().getScopedPackage().exitScope();
        }
    }

    /**
     * Apply the surrounding function type to each expression that can supply the value.
     *
     * @param expr the expression
     * @param typeInfo the contextual type
     */
    public void contextualize(ISwc4jAstExpr expr, GenericTypeInfo typeInfo) {
        if (typeInfo == null || typeInfo.getKind() != GenericTypeInfo.Kind.FUNCTION) {
            return;
        }
        ISwc4jAstExpr value = AstUtils.stripParentheses(expr);
        if (value instanceof Swc4jAstArrowExpr || value instanceof Swc4jAstFnExpr) {
            compiler.getMemory().getCallbackTypes().put(value, typeInfo);
        } else if (value instanceof Swc4jAstCondExpr cond) {
            contextualize(cond.getCons(), typeInfo);
            contextualize(cond.getAlt(), typeInfo);
        } else if (value instanceof Swc4jAstBinExpr binary && (binary.getOp() == Swc4jAstBinaryOp.NullishCoalescing
                || binary.getOp() == Swc4jAstBinaryOp.LogicalOr || binary.getOp() == Swc4jAstBinaryOp.LogicalAnd)) {
            contextualize(binary.getLeft(), typeInfo);
            contextualize(binary.getRight(), typeInfo);
        } else if (value instanceof Swc4jAstSeqExpr seq && !seq.getExprs().isEmpty()) {
            contextualize(seq.getExprs().get(seq.getExprs().size() - 1), typeInfo);
        }
    }

    private GenericTypeInfo.ElementType inferAlternative(Alternative alternative) throws Swc4jByteCodeCompilerException {
        if (alternative.testExpr != null) {
            TypeGuardUtils.enter(compiler, alternative.testExpr, alternative.outcome, alternative.expr);
        }
        try {
            return inferElementType(alternative.expr);
        } catch (PendingTypeException e) {
            // A recursive call has the type of the other alternatives
            setPendingType();
            return null;
        } finally {
            if (alternative.testExpr != null) {
                TypeGuardUtils.exit(compiler);
            }
        }
    }

    /**
     * Infer the element type of an array literal.
     *
     * @param arrayLit array literal
     * @return element type descriptor, or Object if unknown
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String inferArrayElementType(Swc4jAstArrayLit arrayLit) throws Swc4jByteCodeCompilerException {
        String elementType = null;
        boolean hasNull = false;
        for (var elem : arrayLit.getElems()) {
            if (elem.isEmpty()) {
                continue;
            }
            if (elem.get().getSpread().isPresent()) {
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            String type = inferTypeFromExpr(elem.get().getExpr());
            if (type != null && elementType != null && isCharacter(type) != isCharacter(elementType)) {
                // The list contains a Character, which is not a Number
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            hasNull |= type == null;
            elementType = getCommonType(elementType == null ? type : elementType, type == null ? elementType : type);
        }
        if (elementType == null) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        return hasNull ? TypeConversionUtils.getWrapperType(elementType) : elementType;
    }

    /**
     * Infer the type of an expression that has the value of one of two other expressions. A literal or a function adopts
     * the type of the other expression if it fits.
     *
     * @param alternative1 the first expression
     * @param alternative2 the second expression
     * @return the type, whose descriptor is null if both are the null literal
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferCommonType(Alternative alternative1, Alternative alternative2)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType type1 = inferAlternative(alternative1);
        if (type1 != null && !type1.returnsOnlyNull()) {
            contextualize(alternative2.expr, type1.genericTypeInfo());
        }
        GenericTypeInfo.ElementType type2 = inferAlternative(alternative2);
        ISwc4jAstExpr expr1 = alternative1.expr;
        ISwc4jAstExpr expr2 = alternative2.expr;
        if (type1 == null || type2 == null) {
            GenericTypeInfo.ElementType known = type1 == null ? type2 : type1;
            if (known == null || known.type() == null) {
                throw new PendingTypeException("the expression");
            }
            return known;
        }
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(type1.type()) && type1.type().equals(type2.type())) {
            // A conditional key may select a different property on each branch.
            if (LiteralUtils.getConstant(expr1) instanceof String first) {
                type1 = type1.withTypeInfo(GenericTypeInfo.ofConstants(Set.of(first)));
            }
            if (LiteralUtils.getConstant(expr2) instanceof String second) {
                type2 = type2.withTypeInfo(GenericTypeInfo.ofConstants(Set.of(second)));
            }
        }
        boolean isContextual1 = LiteralUtils.isContextual(expr1);
        boolean isContextual2 = LiteralUtils.isContextual(expr2);
        if (isContextual1 != isContextual2) {
            GenericTypeInfo.ElementType type = isContextual1 ? type2 : type1;
            if (type.type() != null && !TypeConversionUtils.isPrimitiveType(type.type())
                    && !ArithmeticUtils.isUnknown(compiler, type)
                    && !type.returnsOnlyNull()
                    && LiteralTypeUtils.isFitting(compiler, isContextual1 ? expr1 : expr2, type)) {
                return type;
            }
        } else if (isContextual1 && (LiteralUtils.isEmptyLiteral(expr1) || LiteralUtils.isEmptyLiteral(expr2))
                && type1.type().equals(type2.type())) {
            return LiteralUtils.isEmptyLiteral(expr1) ? type2 : type1;
        }
        return getCommonType(type1, type2);
    }

    /**
     * Get the type of a variable or a field without a type annotation.
     *
     * @param declaration the variable or the field
     * @param init        the initializer
     * @param isConst     true if no assignment can change the value, so that its type is the value itself
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferDeclaredType(
            ISwc4jAst declaration, Optional<ISwc4jAstExpr> init, boolean isConst) throws Swc4jByteCodeCompilerException {
        // A constant can have the declared type of its value, because the type guard applies to the constant, too
        boolean isEntered = isConst && init.isPresent() && TypeGuardUtils.enterOperands(compiler, init.get());
        GenericTypeInfo.ElementType elementType = init.isEmpty()
                ? GenericTypeInfo.ElementType.OBJECT : inferElementType(init.get());
        if (isEntered) {
            TypeGuardUtils.exit(compiler);
        }
        if (elementType.type() == null || ConstantJavaType.ABBR_VOID.equals(elementType.type())
                || elementType.isKind(GenericTypeInfo.Kind.NEVER)) {
            return GenericTypeInfo.ElementType.OBJECT;
        }
        if (init.isPresent()) {
            addInferredSources(init.get(), declaration, elementType.type());
        }
        GenericTypeInfo typeInfo = elementType.genericTypeInfo();
        Object constant = typeInfo != null || !isConst || init.isEmpty() ? null : LiteralUtils.getConstant(init.get());
        return new GenericTypeInfo.ElementType(
                compiler.getMemory().getInferredTypes().getType(declaration, elementType.type()),
                constant != null ? GenericTypeInfo.ofConstants(Set.of(constant))
                        : typeInfo != null && typeInfo.isConstant() && !isConst ? null : typeInfo);
    }

    /**
     * Infer the type of an expression. Every expression is only inferred once as long as the visible names do not
     * change.
     *
     * @param expr the expression
     * @return the type, whose descriptor is null for the null literal
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        GenericTypeInfo.ElementType elementType = context.getExpressionTypes().get(expr);
        if (elementType == null) {
            elementType = inferExpressionType(expr);
            context.getExpressionTypes().put(expr, elementType);
        }
        return elementType;
    }

    private GenericTypeInfo.ElementType inferExpressionType(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return inferElementType(parenExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsSatisfiesExpr tsSatisfiesExpr) {
            return compiler.getTsSatisfiesExpressionProcessor().inferElementType(tsSatisfiesExpr);
        } else if (expr instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return inferElementType(tsNonNullExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsConstAssertion tsConstAssertion) {
            return LiteralTypeUtils.getConstantType(
                    compiler, tsConstAssertion.getExpr(), inferElementType(tsConstAssertion.getExpr()));
        } else if (expr instanceof Swc4jAstTsInstantiation tsInstantiation) {
            // The type arguments of a function belong to the value, whatever its calls pass
            return compiler.getCallExpressionProcessor().getFunctionalInterfaceProcessor().resolveTypeArguments(
                    inferElementType(tsInstantiation.getExpr()), Optional.of(tsInstantiation.getTypeArgs()), List.of());
        } else if (expr instanceof Swc4jAstTsAsExpr tsAsExpr) {
            return toValueType(tsAsExpr.getTypeAnn());
        } else if (expr instanceof Swc4jAstTsTypeAssertion tsTypeAssertion) {
            return toValueType(tsTypeAssertion.getTypeAnn());
        } else if (expr instanceof Swc4jAstIdent ident) {
            return inferIdentType(ident);
        } else if (expr instanceof Swc4jAstMemberExpr || expr instanceof Swc4jAstSuperPropExpr) {
            ValueLocation location = ValueLocation.of(compiler, expr);
            if (location != null) {
                return new GenericTypeInfo.ElementType(location.getType(), location.getGenericTypeInfo());
            }
            FunctionTypeResolver.FunctionReference reference = compiler.getFunctionTypeResolver().findReference(expr);
            return reference == null ? GenericTypeInfo.ElementType.OBJECT
                    : compiler.getFunctionTypeResolver().getReferenceType(reference);
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            return compiler.getCallExpressionProcessor().inferElementType(callExpr);
        } else if (expr instanceof Swc4jAstOptChainExpr optChainExpr) {
            return compiler.getOptionalChainExpressionProcessor().inferElementType(optChainExpr);
        } else if (expr instanceof Swc4jAstNewExpr newExpr) {
            return compiler.getNewExpressionProcessor().inferElementType(newExpr);
        } else if (expr instanceof Swc4jAstAssignExpr assignExpr) {
            return compiler.getAssignExpressionProcessor().inferElementType(assignExpr);
        } else if (expr instanceof Swc4jAstBinExpr binExpr) {
            return compiler.getBinaryExpressionProcessor().inferElementType(binExpr);
        } else if (expr instanceof Swc4jAstCondExpr condExpr) {
            return compiler.getConditionalExpressionProcessor().inferElementType(condExpr);
        } else if (expr instanceof Swc4jAstSeqExpr seqExpr) {
            var exprs = seqExpr.getExprs();
            return exprs.isEmpty() ? new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_VOID, null)
                    : inferElementType(exprs.get(exprs.size() - 1));
        } else if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            return compiler.getArrowExpressionProcessor().inferElementType(arrowExpr);
        } else if (expr instanceof Swc4jAstFnExpr fnExpr) {
            return compiler.getArrowExpressionProcessor().inferElementType(
                    compiler.getFunctionExpressionProcessor().toArrowExpr(fnExpr));
        } else if (expr instanceof Swc4jAstTaggedTpl taggedTpl) {
            return compiler.getTaggedTemplateLiteralProcessor().inferElementType(taggedTpl);
        } else if (expr instanceof Swc4jAstArrayLit arrayLit) {
            return new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_ARRAYLIST,
                    compiler.getArrayLiteralProcessor().inferTypeInfo(arrayLit));
        } else if (expr instanceof Swc4jAstObjectLit objectLit) {
            return new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP,
                    compiler.getObjectLiteralProcessor().inferTypeInfo(objectLit));
        }
        String type = ConstantJavaType.LJAVA_LANG_OBJECT;
        if (expr instanceof Swc4jAstNull) {
            type = null;
        } else if (expr instanceof Swc4jAstNumber number) {
            type = compiler.getNumberLiteralProcessor().inferType(number, false);
        } else if (expr instanceof Swc4jAstBool) {
            type = ConstantJavaType.ABBR_BOOLEAN;
        } else if (expr instanceof Swc4jAstBigInt) {
            type = ConstantJavaType.LJAVA_MATH_BIGINTEGER;
        } else if (expr instanceof Swc4jAstStr || expr instanceof Swc4jAstTpl) {
            type = ConstantJavaType.LJAVA_LANG_STRING;
        } else if (expr instanceof Swc4jAstRegex) {
            type = ConstantJavaType.LJAVA_UTIL_REGEX_PATTERN;
        } else if (expr instanceof Swc4jAstThisExpr) {
            return new GenericTypeInfo.ElementType(ThisUtils.getThisType(compiler),
                    compiler.getMemory().getCompilationContext().getLexicalClassTypeInfo());
        } else if (expr instanceof Swc4jAstUpdateExpr updateExpr) {
            type = compiler.getUpdateExpressionProcessor().inferType(updateExpr);
        } else if (expr instanceof Swc4jAstUnaryExpr unaryExpr) {
            type = compiler.getUnaryExpressionProcessor().inferType(unaryExpr);
        } else if (expr instanceof Swc4jAstClassExpr) {
            type = ConstantJavaType.LJAVA_LANG_CLASS;
        }
        return new GenericTypeInfo.ElementType(type, null);
    }

    /**
     * Infer the part of the type of an expression that its descriptor cannot express.
     *
     * @param expr the expression
     * @return the information or null if it is not known
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo inferGenericTypeInfo(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        return inferElementType(expr).genericTypeInfo();
    }

    private GenericTypeInfo.ElementType inferIdentType(Swc4jAstIdent ident) throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.of(compiler, ident);
        if (location != null) {
            return new GenericTypeInfo.ElementType(location.getType(), location.getGenericTypeInfo());
        }
        FunctionTypeResolver.FunctionReference reference = compiler.getFunctionTypeResolver().findReference(ident);
        if (reference != null) {
            return compiler.getFunctionTypeResolver().getReferenceType(reference);
        }
        // These names are no keywords, so a variable can hide them
        if (!ident.isUndefined() && !ident.isNaN() && !ident.isInfinity()) {
            throw getUnresolvedException(ident);
        }
        return new GenericTypeInfo.ElementType(ident.isUndefined() ? null : ConstantJavaType.ABBR_DOUBLE, null);
    }

    /**
     * Get the common type of the return statements of a function, or null if it returns nothing.
     */
    private GenericTypeInfo.ElementType inferReturnType(Swc4jAstFunctionBody functionBody)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType returnType = null;
        boolean isReturningNull = false;
        boolean isReturningNever = false;
        boolean isPending = false;
        for (GenericTypeInfo.ElementType type : compiler.getVariableAnalyzer().inferReturnTypes(functionBody)) {
            if (type == null) {
                isPending = true;
                setPendingType();
            } else if (type.isKind(GenericTypeInfo.Kind.NEVER)) {
                isReturningNever = true;
            } else if (type.type() == null) {
                isReturningNull = true;
            } else if (!ConstantJavaType.ABBR_VOID.equals(type.type())) {
                returnType = getCommonType(returnType, type);
            }
        }
        if (returnType == null) {
            if (isPending) {
                // Every result depends on the function itself
                throw new PendingTypeException("the function");
            }
            return isReturningNull ? GenericTypeInfo.ElementType.NULL_RESULT
                    : isReturningNever ? GenericTypeInfo.ElementType.OBJECT : null;
        }
        return isReturningNull
                ? new GenericTypeInfo.ElementType(returnType.getBoxedType(), returnType.genericTypeInfo()) : returnType;
    }

    /**
     * Infer the type descriptor of an expression.
     *
     * @param expr the expression
     * @return the type descriptor or null for the null literal
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String inferTypeFromExpr(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        return inferElementType(expr).type();
    }

    private boolean isBuiltInType(ISwc4jAstTsEntityName entityName, String builtInName) {
        return builtInName.equals(AstUtils.extractQualifiedName(entityName)) && !isDeclaredType(builtInName);
    }

    private boolean isDeclaredClass(String descriptor) {
        return TypeConversionUtils.isObjectDescriptor(descriptor)
                && !ConstantJavaType.LJAVA_LANG_STRING.equals(descriptor)
                && !TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(descriptor));
    }

    /**
     * Is a name a type parameter, or a class, an interface, an enum, an alias or an import that is visible in the current
     * package. These types hide the types that the compiler knows itself.
     */
    private boolean isDeclaredType(String typeName) {
        var memory = compiler.getMemory();
        if (memory.getCompilationContext().isTypeParameter(typeName)
                || memory.getScopedJavaTypeRegistry().getLocalType(typeName) != null) {
            return true;
        }
        String packageName = memory.getScopedPackage().getCurrentPackage();
        while (true) {
            String qualifiedName = packageName.isEmpty() ? typeName : packageName + "." + typeName;
            if (memory.getScopedJavaTypeRegistry().getVisibleType(qualifiedName) != null
                    || getVisibleTypeAlias(qualifiedName) != null) {
                return true;
            }
            if (packageName.isEmpty()) {
                return false;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
    }

    /**
     * Does a type contain null, any or unknown, so that null can be a value of its own.
     *
     * @param typeAnn the type annotation
     * @return true : yes, or there is no annotation, false : no
     */
    public boolean isNullable(Optional<Swc4jAstTsTypeAnn> typeAnn) {
        return acceptsNullish(typeAnn, false);
    }

    /** Overload matching can also accept undefined, which still selects a parameter default. */
    boolean acceptsNullish(Optional<Swc4jAstTsTypeAnn> typeAnn, boolean undefined) {
        return typeAnn.isEmpty() || acceptsNullish(typeAnn.get().getTypeAnn(), undefined, new HashSet<>());
    }

    private boolean acceptsNullish(ISwc4jAstTsType type, boolean undefined,
                                   Set<ScopedTypeAliasRegistry.TypeAlias> visited) {
        if (type instanceof Swc4jAstTsTypeRef ref) {
            var alias = findTypeAlias(AstUtils.extractQualifiedName(ref.getTypeName()));
            return alias != null && visited.add(alias) && acceptsNullish(alias.type(), undefined, visited);
        }
        return isNullable(type) || undefined && type instanceof Swc4jAstTsKeywordType keyword
                && keyword.getKind() == Swc4jAstTsKeywordTypeKind.TsUndefinedKeyword
                || type instanceof Swc4jAstTsUnionType union && union.getTypes().stream().anyMatch(t -> acceptsNullish(t, undefined, visited))
                || type instanceof Swc4jAstTsParenthesizedType paren && acceptsNullish(paren.getTypeAnn(), undefined, visited);
    }

    /**
     * Check if a call can omit a parameter.
     *
     * @param pat the parameter
     * @return true if the parameter has a default value or if it is optional
     */
    public boolean isOmittable(ISwc4jAstPat pat) {
        return pat instanceof Swc4jAstAssignPat || isOptional(pat);
    }

    /**
     * Check if a call can omit a parameter and all parameters after it.
     *
     * @param pats  the parameters
     * @param index the index of the parameter
     * @return true : yes, false : no, or the parameter is a rest parameter, for which the call passes an empty array
     */
    public boolean isOmittable(List<? extends ISwc4jAstPat> pats, int index) {
        return !(pats.get(index) instanceof Swc4jAstRestPat) && pats.subList(index, pats.size()).stream()
                .allMatch(pat -> pat instanceof Swc4jAstRestPat || isOmittable(pat));
    }

    /**
     * Check if a parameter is optional, as in {@code x?: int}.
     *
     * @param pat the parameter
     * @return true if null stands for a missing argument
     */
    public boolean isOptional(ISwc4jAstPat pat) {
        return pat instanceof Swc4jAstBindingIdent bindingIdent ? bindingIdent.getId().isOptional()
                : pat instanceof Swc4jAstArrayPat arrayPat ? arrayPat.isOptional()
                : pat instanceof Swc4jAstObjectPat objectPat && objectPat.isOptional();
    }

    /**
     * Check if an expression is the name undefined.
     *
     * @param expr the expression
     * @return true if it is undefined and not a variable with this name
     * @throws Swc4jByteCodeCompilerException if the type of a module variable is not known yet
     */
    public boolean isUndefined(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        return AstUtils.stripParentheses(expr) instanceof Swc4jAstIdent ident && ident.isUndefined()
                && getVariableType(ident.getSym()) == null;
    }

    private GenericTypeInfo mapGenericTypeInfo(ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        if (tsType instanceof Swc4jAstTsParenthesizedType parenthesizedType) {
            return mapGenericTypeInfo(parenthesizedType.getTypeAnn());
        }
        if (tsType instanceof Swc4jAstTsOptionalType optionalType) {
            return mapGenericTypeInfo(optionalType.getTypeAnn());
        }
        if (tsType instanceof Swc4jAstTsTypeOperator typeOperator) {
            if (typeOperator.getOp() == Swc4jAstTsTypeOperatorOp.KeyOf) {
                return getKeyTypeInfo(typeOperator);
            }
            return mapGenericTypeInfo(typeOperator.getTypeAnn());
        }
        if (tsType instanceof Swc4jAstTsArrayType arrayType) {
            return GenericTypeInfo.ofArray(toValueType(arrayType.getElemType()));
        }
        if (tsType instanceof Swc4jAstTsRestType restType) {
            return mapGenericTypeInfo(restType.getTypeAnn());
        }
        if (tsType instanceof Swc4jAstTsTupleType tupleType) {
            List<GenericTypeInfo.ElementType> elementTypes = new ArrayList<>();
            int requiredCount = 0;
            int restIndex = -1;
            for (Swc4jAstTsTupleElement tupleElement : tupleType.getElemTypes()) {
                boolean isRest = tupleElement.getTy() instanceof Swc4jAstTsRestType
                        || tupleElement.getLabel().orElse(null) instanceof Swc4jAstRestPat;
                if (isRest) {
                    restIndex = elementTypes.size();
                }
                boolean isOptional = tupleElement.getTy() instanceof Swc4jAstTsOptionalType
                        || tupleElement.getLabel().orElse(null) instanceof Swc4jAstBindingIdent bindingIdent
                        && isOptional(bindingIdent);
                requiredCount += isRest || isOptional ? 0 : 1;
                // Only the elements before a rest element have a fixed position
                ISwc4jAstTsType element = tupleElement.getTy() instanceof Swc4jAstTsRestType rest
                        ? rest.getTypeAnn() : tupleElement.getTy();
                var type = toValueType(element);
                if (isRest) {
                    type = type.genericTypeInfo() != null && type.genericTypeInfo().getElementType() != null
                            ? type.genericTypeInfo().getElementType() : TypeConversionUtils.isArrayDescriptor(type.type())
                            ? new GenericTypeInfo.ElementType(TypeConversionUtils.getArrayElementType(type.type()), null)
                            : GenericTypeInfo.ElementType.OBJECT;
                }
                elementTypes.add(type);
            }
            return GenericTypeInfo.ofTuple(elementTypes).withLength(requiredCount, restIndex);
        }
        if (tsType instanceof Swc4jAstTsFnType fnType) {
            return toFunctionType(fnType.getTypeParams(), fnType.getParams(), Optional.of(fnType.getTypeAnn()))
                    .genericTypeInfo();
        }
        if (tsType instanceof Swc4jAstTsTypeLit typeLit) {
            return mapTypeLiteralInfo(typeLit);
        }
        if (tsType instanceof Swc4jAstTsUnionType unionType) {
            List<GenericTypeInfo.ElementType> elementTypes = getUnionTypes(unionType);
            if (elementTypes.isEmpty()) {
                return null;
            }
            GenericTypeInfo.ElementType elementType = elementTypes.size() == 1
                    ? elementTypes.get(0) : GenericTypeInfo.ElementType.OBJECT.withTypeInfo(
                    GenericTypeInfo.ofUnion(List.copyOf(elementTypes), () -> elementTypes));
            boolean isNullable = unionType.getTypes().stream().anyMatch(TypeResolver::isNullType)
                    || elementTypes.stream().anyMatch(type -> type.genericTypeInfo() != null
                    && type.genericTypeInfo().isNullable());
            GenericTypeInfo info = isNullable ? toNullableInfo(elementType) : elementType.genericTypeInfo();
            if (isNullable && info == null && ConstantJavaType.LJAVA_LANG_STRING.equals(elementType.type())) {
                info = GenericTypeInfo.ofClass(List.of()).asNullable();
            }
            if (isNullable && !isNullable(unionType)) {
                return (info == null ? GenericTypeInfo.ofClass(List.of()) : info).withUndefined();
            }
            return info;
        }
        if (tsType instanceof Swc4jAstTsIntersectionType intersectionType) {
            return mapIntersectionInfo(intersectionType);
        }
        if (tsType instanceof Swc4jAstTsLitType litType) {
            ISwc4jAstTsLit lit = litType.getLit();
            Object value = lit instanceof Swc4jAstStr str ? str.getValue() : lit instanceof Swc4jAstBool bool ? bool.isValue()
                    : lit instanceof Swc4jAstNumber number ? ConstantUtils.getNumber(number) : null;
            return value == null ? null : GenericTypeInfo.ofLiterals(Set.of(
                    value instanceof BigDecimal number ? number.stripTrailingZeros() : value));
        }
        if (tsType instanceof Swc4jAstTsKeywordType keywordType) {
            return switch (keywordType.getKind()) {
                case TsNeverKeyword -> GenericTypeInfo.NEVER;
                case TsNullKeyword -> GenericTypeInfo.ElementType.NULL_RESULT.genericTypeInfo();
                default -> null;
            };
        }
        if (tsType instanceof Swc4jAstTsIndexedAccessType indexedAccessType) {
            return resolveIndexedAccessType(indexedAccessType).genericTypeInfo();
        }
        if (tsType instanceof Swc4jAstTsTypeQuery typeQuery
                && typeQuery.getExprName() instanceof ISwc4jAstTsEntityName entityName) {
            var value = getQueriedValue(entityName);
            return value == null ? null : value.genericTypeInfo();
        }
        return tsType instanceof Swc4jAstTsTypeRef typeRef ? mapTypeRefInfo(typeRef) : null;
    }

    private String mapImportTypeToDescriptor(Swc4jAstTsImportType importType) throws Swc4jByteCodeCompilerException {
        if (importType.getQualifier().isEmpty()) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        String qualifierName = AstUtils.extractQualifiedName(importType.getQualifier().get());
        if (qualifierName == null || qualifierName.isEmpty()) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        String importPath = importType.getArg().getValue();
        if (importPath == null || importPath.isEmpty() || importPath.startsWith(".")) {
            return mapTypeNameToDescriptor(importType, qualifierName, null);
        }
        String resolvedTypeName = importPath.replace('/', '.') + "." + qualifierName;
        return mapTypeNameToDescriptor(importType, resolvedTypeName, null);
    }

    private GenericTypeInfo mapIntersectionInfo(Swc4jAstTsIntersectionType intersectionType)
            throws Swc4jByteCodeCompilerException {
        List<GenericTypeInfo.ElementType> elementTypes = new ArrayList<>();
        for (ISwc4jAstTsType tsType : getIntersectionTypes(intersectionType)) {
            GenericTypeInfo.ElementType elementType = toElementType(tsType);
            List<GenericTypeInfo.ElementType> parts = elementType.isKind(GenericTypeInfo.Kind.INTERSECTION)
                    ? elementType.genericTypeInfo().getElementTypes() : List.of(elementType);
            for (var part : parts) {
                if (!elementTypes.contains(part)) {
                    elementTypes.add(part);
                }
            }
        }
        if (elementTypes.size() < 2) {
            return elementTypes.isEmpty() ? null : elementTypes.get(0).genericTypeInfo();
        }
        if (elementTypes.stream().anyMatch(type -> type.genericTypeInfo() != null
                && type.genericTypeInfo().getVariable() != null)) {
            return GenericTypeInfo.ofIntersection(elementTypes, this::intersect);
        }
        if (elementTypes.stream().allMatch(type -> ConstantJavaType.LJAVA_LANG_STRING.equals(type.type()))) {
            return elementTypes.stream().map(GenericTypeInfo.ElementType::genericTypeInfo)
                    .filter(info -> info != null && info.getLiterals() != null).findFirst().orElse(null);
        }
        if (elementTypes.stream().anyMatch(type -> type.isKind(GenericTypeInfo.Kind.UNION))) {
            return elementTypes.stream().reduce(this::intersect).orElseThrow().genericTypeInfo();
        }
        if (elementTypes.stream().noneMatch(elementType -> elementType.isKind(GenericTypeInfo.Kind.OBJECT))) {
            return GenericTypeInfo.ofIntersection(elementTypes);
        }
        return getIntersectionMembers(elementTypes);
    }

    /** Combine object members now or after substitution of a generic spread. */
    public GenericTypeInfo.ElementType intersect(GenericTypeInfo.ElementType left, GenericTypeInfo.ElementType right) {
        List<GenericTypeInfo.ElementType> types = List.of(left, right);
        if (types.stream().anyMatch(type -> type.genericTypeInfo() != null && type.genericTypeInfo().getVariable() != null)) {
            return GenericTypeInfo.ElementType.OBJECT.withTypeInfo(GenericTypeInfo.ofIntersection(types, this::intersect));
        }
        if (left.isKind(GenericTypeInfo.Kind.UNION) || right.isKind(GenericTypeInfo.Kind.UNION)) {
            // Distribute the other members over each variant so a discriminant still narrows the result.
            boolean first = left.isKind(GenericTypeInfo.Kind.UNION);
            var variants = (first ? left : right).genericTypeInfo().getElementTypes();
            return GenericTypeInfo.ElementType.OBJECT.withTypeInfo(GenericTypeInfo.ofUnion(types, () -> variants.stream()
                    .map(variant -> first ? intersect(variant, right) : intersect(left, variant)).toList()));
        }
        return GenericTypeInfo.ElementType.OBJECT.withTypeInfo(getIntersectionMembers(types));
    }

    /**
     * Expose all known members of an intersection while retaining its original type for substitution.
     *
     * @param type the type of the receiver
     * @return the structural type used to read its properties
     */
    public GenericTypeInfo.ElementType toVisibleType(GenericTypeInfo.ElementType type) {
        return type.isKind(GenericTypeInfo.Kind.INTERSECTION)
                ? GenericTypeInfo.ElementType.OBJECT.withTypeInfo(getIntersectionMembers(type.genericTypeInfo().getElementTypes()))
                : type;
    }

    private GenericTypeInfo getIntersectionMembers(List<GenericTypeInfo.ElementType> elementTypes) {
        TypeScope typeScope = getTypeScope();
        return GenericTypeInfo.ofObject(List.copyOf(elementTypes), () -> inTypeScope(typeScope, () -> {
            Map<String, GenericTypeInfo.ElementType> members = new LinkedHashMap<>();
            for (GenericTypeInfo.ElementType elementType : elementTypes) {
                Map<String, GenericTypeInfo.ElementType> otherMembers =
                        elementType.genericTypeInfo() == null ? null : elementType.genericTypeInfo().getMembers();
                members.putAll(otherMembers == null ? getPropertyTypes(elementType, PropertyKind.DECLARED) : otherMembers);
            }
            return members;
        }), () -> {
            Set<String> optionalMembers = new HashSet<>();
            elementTypes.forEach(elementType -> optionalMembers.addAll(getOptionalMembers(elementType)));
            optionalMembers.removeIf(name -> elementTypes.stream().anyMatch(elementType ->
                    getMemberType(elementType, name) != null && !getOptionalMembers(elementType).contains(name)));
            return optionalMembers;
        });
    }

    private String mapIntersectionTypeToDescriptor(
            Swc4jAstTsIntersectionType intersectionType) throws Swc4jByteCodeCompilerException {
        String descriptor = null;
        for (ISwc4jAstTsType tsType : getIntersectionTypes(intersectionType)) {
            String nextDescriptor = mapTsTypeToDescriptor(tsType);
            if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(nextDescriptor)
                    || descriptor != null && !descriptor.equals(nextDescriptor)
                    && !(isDeclaredClass(descriptor) && isDeclaredClass(nextDescriptor))) {
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            // The members of the other types are reached by a cast
            descriptor = descriptor == null
                    || ClassHierarchyUtils.isAssignable(compiler, nextDescriptor, descriptor) ? nextDescriptor : descriptor;
        }
        return descriptor == null ? ConstantJavaType.LJAVA_LANG_OBJECT : descriptor;
    }

    /**
     * Get the descriptor of a Java type in the compiler options. The class does not have to exist during the
     * compilation.
     */
    private String mapJavaTypeNameToDescriptor(String typeName) {
        String primitiveDescriptor = getPrimitiveDescriptor(typeName);
        if (primitiveDescriptor != null) {
            return primitiveDescriptor;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().getVisibleType(typeName);
        if (typeInfo != null) {
            return "L" + typeInfo.getInternalName() + ";";
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveNestedOrNull(typeName);
        return clazz == null ? "L" + typeName.replace('.', '/') + ";" : clazz.descriptorString();
    }

    private String mapRestTypeToDescriptor(
            Swc4jAstTsRestType restType) throws Swc4jByteCodeCompilerException {
        String componentDescriptor = mapTsTypeToDescriptor(restType.getTypeAnn());
        if (componentDescriptor.startsWith(ConstantJavaType.ARRAY_PREFIX)) {
            return componentDescriptor;
        }
        if (ConstantJavaType.ABBR_VOID.equals(componentDescriptor)) {
            return ConstantJavaType.ARRAY_LJAVA_LANG_OBJECT;
        }
        return ConstantJavaType.ARRAY_PREFIX + componentDescriptor;
    }

    private String mapTsLiteralTypeToDescriptor(
            ISwc4jAstTsLit lit) {
        if (lit instanceof Swc4jAstBigInt) {
            return ConstantJavaType.LJAVA_MATH_BIGINTEGER;
        }
        if (lit instanceof Swc4jAstBool) {
            return ConstantJavaType.ABBR_BOOLEAN;
        }
        if (lit instanceof Swc4jAstNumber number) {
            double value = number.getValue();
            if (value == Math.floor(value)
                    && !Double.isInfinite(value)
                    && !Double.isNaN(value)
                    && value >= Integer.MIN_VALUE
                    && value <= Integer.MAX_VALUE) {
                return ConstantJavaType.ABBR_INTEGER;
            }
            return ConstantJavaType.ABBR_DOUBLE;
        }
        if (lit instanceof Swc4jAstStr || lit instanceof Swc4jAstTsTplLitType) {
            return ConstantJavaType.LJAVA_LANG_STRING;
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    /**
     * Map ts type to descriptor string.
     *
     * @param tsType the ts type
     * @return the string
     * @throws Swc4jByteCodeCompilerException if a type reference cannot be resolved
     */
    public String mapTsTypeToDescriptor(
            ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        if (tsType == null) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        } else if (tsType instanceof Swc4jAstTsOptionalType optionalType) {
            return mapTsTypeToDescriptor(optionalType.getTypeAnn());
        } else if (tsType instanceof Swc4jAstTsParenthesizedType parenthesizedType) {
            return mapTsTypeToDescriptor(parenthesizedType.getTypeAnn());
        } else if (tsType instanceof Swc4jAstTsThisType) {
            String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
            return currentClass == null ? ConstantJavaType.LJAVA_LANG_OBJECT : "L" + currentClass + ";";
        } else if (tsType instanceof Swc4jAstTsTypeLit typeLit) {
            if (isCallable(typeLit)) {
                Swc4jAstTsCallSignatureDecl callSignature = (Swc4jAstTsCallSignatureDecl) typeLit.getMembers().get(0);
                return toFunctionType(
                        callSignature.getTypeParams(), callSignature.getParams(), callSignature.getTypeAnn()).type();
            }
            // The members of an object without a class are accessed at runtime
            return isIndexed(typeLit) ? ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP : ConstantJavaType.LJAVA_LANG_OBJECT;
        } else if (tsType instanceof Swc4jAstTsArrayType arrayType) {
            // type[] syntax - maps to Java array
            String elemType = checkValueType(arrayType.getElemType(), mapTsTypeToDescriptor(arrayType.getElemType()));
            return ConstantJavaType.ARRAY_PREFIX + elemType;
        } else if (tsType instanceof Swc4jAstTsRestType restType) {
            return mapRestTypeToDescriptor(restType);
        } else if (tsType instanceof Swc4jAstTsUnionType unionType) {
            return mapUnionTypeToDescriptor(unionType);
        } else if (tsType instanceof Swc4jAstTsIntersectionType intersectionType) {
            return mapIntersectionTypeToDescriptor(intersectionType);
        } else if (tsType instanceof Swc4jAstTsTupleType) {
            // Tuples are represented as ordered Lists at runtime.
            return ConstantJavaType.LJAVA_UTIL_LIST;
        } else if (tsType instanceof Swc4jAstTsLitType litType) {
            return mapTsLiteralTypeToDescriptor(litType.getLit());
        } else if (tsType instanceof Swc4jAstTsMappedType) {
            // Mapped object types are compiled to LinkedHashMap.
            return ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP;
        } else if (tsType instanceof Swc4jAstTsIndexedAccessType indexedAccessType) {
            return resolveIndexedAccessType(indexedAccessType).type();
        } else if (tsType instanceof Swc4jAstTsTypeOperator typeOperator) {
            return mapTypeOperatorToDescriptor(typeOperator);
        } else if (tsType instanceof Swc4jAstTsTypeQuery typeQuery) {
            return mapTypeQueryToDescriptor(typeQuery);
        } else if (tsType instanceof Swc4jAstTsImportType importType) {
            return mapImportTypeToDescriptor(importType);
        } else if (tsType instanceof Swc4jAstTsTypePredicate typePredicate) {
            // The function returns whether the argument has the type, or it only returns if the argument has it
            return typePredicate.isAsserts() ? ConstantJavaType.ABBR_VOID : ConstantJavaType.ABBR_BOOLEAN;
        } else if (tsType instanceof Swc4jAstTsConditionalType conditionalType) {
            throw new Swc4jByteCodeCompilerException(
                    getSourceCode(),
                    conditionalType,
                    "Conditional types are not supported in runtime type mapping.");
        } else if (tsType instanceof Swc4jAstTsInferType inferType) {
            throw new Swc4jByteCodeCompilerException(
                    getSourceCode(),
                    inferType,
                    "Infer types are not supported in runtime type mapping.");
        } else if (tsType instanceof Swc4jAstTsKeywordType keywordType) {
            // Handle TypeScript keyword types (boolean, number, string, etc.)
            return switch (keywordType.getKind()) {
                case TsAnyKeyword, TsIntrinsicKeyword, TsNeverKeyword, TsNullKeyword,
                     TsObjectKeyword, TsSymbolKeyword, TsUndefinedKeyword, TsUnknownKeyword ->
                        ConstantJavaType.LJAVA_LANG_OBJECT;
                case TsBooleanKeyword -> ConstantJavaType.ABBR_BOOLEAN;
                case TsNumberKeyword -> ConstantJavaType.ABBR_DOUBLE;  // Default to double for number
                case TsStringKeyword -> ConstantJavaType.LJAVA_LANG_STRING;
                case TsBigIntKeyword -> ConstantJavaType.LJAVA_MATH_BIGINTEGER;
                case TsVoidKeyword -> ConstantJavaType.ABBR_VOID;
            };
        } else if (tsType instanceof Swc4jAstTsTypeRef typeRef) {
            String typeName = AstUtils.extractQualifiedName(typeRef.getTypeName());
            if (isBuiltInType(typeRef.getTypeName(), ConstantJavaType.TYPE_ALIAS_ARRAY)) {
                // Array<T> syntax - maps to List interface (more flexible than ArrayList)
                return ConstantJavaType.LJAVA_UTIL_LIST;
            }
            if (isBuiltInType(typeRef.getTypeName(), ConstantJavaType.TYPE_ALIAS_RECORD)) {
                // Record<K, V> syntax - maps to LinkedHashMap
                return ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP;
            }
            return mapTypeNameToDescriptor(typeRef, typeName, typeRef.getTypeParams().orElse(null));
        } else if (tsType instanceof Swc4jAstTsFnType fnType) {
            // Function type syntax: (a: int, b: int) => int
            // Generate a custom functional interface at compile time
            return toFunctionType(fnType.getTypeParams(), fnType.getParams(), Optional.of(fnType.getTypeAnn())).type();
        }
        throw new Swc4jByteCodeCompilerException(
                getSourceCode(), tsType, "Unsupported type: " + tsType.getType().name());
    }

    private GenericTypeInfo mapTypeLiteralInfo(Swc4jAstTsTypeLit typeLit) throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstTsTypeElement> elements = typeLit.getMembers();
        if (isCallable(typeLit)) {
            Swc4jAstTsCallSignatureDecl callSignature = (Swc4jAstTsCallSignatureDecl) elements.get(0);
            return toFunctionType(callSignature.getTypeParams(), callSignature.getParams(), callSignature.getTypeAnn())
                    .genericTypeInfo();
        }
        if (isIndexed(typeLit)) {
            Swc4jAstTsIndexSignature indexSignature = (Swc4jAstTsIndexSignature) elements.get(0);
            return GenericTypeInfo.ofRecord(extractParameterType((ISwc4jAstPat) indexSignature.getParams().get(0)),
                    toValueType(indexSignature.getTypeAnn()));
        }
        // The type can contain itself, so its members are resolved later in the scope of the type
        TypeScope typeScope = getTypeScope();
        return GenericTypeInfo.ofObject(new GenericTypeInfo.ObjectKey(typeLit, typeScope.getTypeArguments()),
                () -> inTypeScope(typeScope, () -> getTypeLiteralMembers(typeLit, null)),
                () -> inTypeScope(typeScope, () -> getOptionalMembers(typeLit)));
    }

    /**
     * Map the name of a type to a JVM descriptor.
     *
     * @param ast      the AST node that contains the name
     * @param typeName the simple or qualified name
     * @param typeArgs the type arguments or null
     * @return the type descriptor
     * @throws Swc4jByteCodeCompilerException if there is no such type
     */
    public String mapTypeNameToDescriptor(
            ISwc4jAst ast, String typeName, Swc4jAstTsTypeParamInstantiation typeArgs)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        if (context.isTypeParameter(typeName)) {
            GenericTypeInfo.ElementType typeArgument = context.getTypeArgument(typeName);
            if (typeArgument != null) {
                return typeArgument.type();
            }
            // Type erasure: a type parameter without a constraint is an Object
            Optional<ISwc4jAstTsType> constraint = context.resolveTypeParameter(typeName);
            if (constraint.orElse(null) instanceof Swc4jAstTsTypeRef typeRef
                    && typeName.equals(AstUtils.extractQualifiedName(typeRef.getTypeName()))) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), constraint.get(),
                        "The type parameter " + typeName + " has a constraint that refers to itself");
            }
            if (constraint.isEmpty()) {
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            if (!resolvingErasure.add(constraint.get())) {
                if (constraint.get() instanceof Swc4jAstTsTypeRef ref
                        && context.isTypeParameter(AstUtils.extractQualifiedName(ref.getTypeName()))) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), ast,
                            "Circular constraint on type parameter " + typeName);
                }
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            try {
                return mapTsTypeToDescriptor(constraint.get());
            } finally {
                resolvingErasure.remove(constraint.get());
            }
        }
        String descriptor = findTypeDescriptor(typeName, typeArgs);
        // Java exceptions also satisfy the JavaScript error types. Construction still uses the concrete class.
        if (TypeConversionUtils.isObjectDescriptor(descriptor)
                && ErrorApiUtils.isJsError(TypeConversionUtils.descriptorToInternalName(descriptor))) {
            return ConstantJavaType.LJAVA_LANG_THROWABLE;
        }
        GenericTypeInfo.EnumMember enumMember = descriptor == null ? findEnumMember(typeName) : null;
        if (enumMember != null) {
            return enumMember.type();
        }
        if (descriptor == null && "Object".equals(typeName)) {
            // TypeScript has this type, too, so it does not need an alias
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        if (descriptor == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast, "Unresolved type: '" + typeName + "'. "
                    + "Import it or register it as a type alias.");
        }
        return descriptor;
    }

    private GenericTypeInfo getKeyTypeInfo(Swc4jAstTsTypeOperator operator) throws Swc4jByteCodeCompilerException {
        var alias = getObjectAlias(operator.getTypeAnn());
        if (alias != null) {
            var ref = (Swc4jAstTsTypeRef) operator.getTypeAnn();
            return inTypeAlias(alias, ref.getTypeParams().orElse(null), () -> {
                Set<Object> names = new HashSet<>();
                for (var element : ((Swc4jAstTsTypeLit) alias.type()).getMembers()) {
                    if (element instanceof Swc4jAstTsIndexSignature) {
                        return null;
                    }
                    String name = AstUtils.extractSignatureName(compiler, element);
                    if (name != null) {
                        names.add(name);
                    }
                }
                return keyLiterals(names);
            });
        }
        GenericTypeInfo.ElementType owner = toElementType(operator.getTypeAnn());
        // A constraint only guarantees a subset of the keys of the eventual argument.
        if (owner.genericTypeInfo() != null && owner.genericTypeInfo().getVariable() != null) {
            return null;
        }
        if (owner.isKind(GenericTypeInfo.Kind.TUPLE) || owner.isKind(GenericTypeInfo.Kind.ARRAY)
                || owner.isKind(GenericTypeInfo.Kind.RECORD)) {
            return null;
        }
        Set<Object> keys = new HashSet<>(getMemberTypes(owner, true).keySet());
        if (TypeConversionUtils.isObjectDescriptor(owner.type())) {
            String name = TypeConversionUtils.descriptorToInternalName(owner.type());
            JavaTypeInfo info = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(name);
            if (info != null) {
                if (compiler.getMemberResolver().findIndexTypeInfo(name) != null || keys.contains(JavaTypeInfo.INDEX_PROPERTY)) {
                    return null;
                }
                if (!info.getEnumValues().isEmpty()) {
                    keys.clear();
                    keys.addAll(info.getEnumValues().keySet());
                } else {
                    collectKeys(info, keys, new HashSet<>());
                }
            }
        }
        return keys.contains(JavaTypeInfo.INDEX_PROPERTY) ? null : keyLiterals(keys);
    }

    private void collectKeys(JavaTypeInfo info, Set<Object> keys, Set<String> visited) {
        if (!visited.add(info.getInternalName())) {
            return;
        }
        keys.addAll(info.getPendingMethods());
        keys.remove(ConstantJavaMethod.METHOD_INIT);
        info.getFields().forEach((key, field) -> {
            if (!field.isStatic() && field.access() == MemberAccess.PUBLIC) {
                keys.add(key);
            }
        });
        info.getParentTypeInfos().forEach(parent -> collectKeys(parent, keys, visited));
    }

    private GenericTypeInfo keyLiterals(Set<Object> keys) {
        Set<Object> literals = new HashSet<>();
        for (Object key : keys) {
            literals.add(key instanceof String name && name.matches("0|[1-9][0-9]*") ? new BigDecimal(name) : key);
        }
        return literals.isEmpty() ? null : GenericTypeInfo.ofLiterals(literals);
    }

    private String mapTypeOperatorToDescriptor(
            Swc4jAstTsTypeOperator typeOperator) throws Swc4jByteCodeCompilerException {
        return switch (typeOperator.getOp()) {
            case KeyOf -> {
                var owner = toElementType(typeOperator.getTypeAnn());
                GenericTypeInfo info = owner.genericTypeInfo();
                if (info != null && info.getVariable() != null) {
                    yield ConstantJavaType.LJAVA_LANG_OBJECT;
                }
                if (info != null && info.isRecord()) {
                    yield info.getKeyType();
                }
                if (TypeConversionUtils.isObjectDescriptor(owner.type())) {
                    var type = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                            TypeConversionUtils.descriptorToInternalName(owner.type()));
                    if (type != null && type.getIndexTypeInfo() != null) {
                        yield type.getIndexTypeInfo().getKeyType();
                    }
                    var index = type == null ? null : type.getProperty(JavaTypeInfo.INDEX_PROPERTY);
                    if (index != null && index.getter() != null) {
                        yield ScoreUtils.parseParameterDescriptors(index.getter().descriptor()).get(0);
                    }
                }
                GenericTypeInfo keys = getKeyTypeInfo(typeOperator);
                yield keys != null && keys.getLiterals().stream().anyMatch(BigDecimal.class::isInstance)
                        ? ConstantJavaType.LJAVA_LANG_OBJECT : ConstantJavaType.LJAVA_LANG_STRING;
            }
            case ReadOnly, Unique -> mapTsTypeToDescriptor(typeOperator.getTypeAnn());
        };
    }

    /** Resolve a type query with the same member lookup as the corresponding value expression. */
    private GenericTypeInfo.ElementType getQueriedValue(ISwc4jAstTsEntityName name)
            throws Swc4jByteCodeCompilerException {
        if (name instanceof Swc4jAstIdent ident) {
            if (getVariableType(ident.getSym()) == null) {
                String owner = CallUtils.getFunctionOwner(compiler, ident.getSym());
                if (owner == null) {
                    return null;
                }
                compiler.getMemberResolver().checkPendingMember(owner, ident.getSym());
            }
            return inferElementType(ident);
        }
        String qualified = AstUtils.extractQualifiedName(name);
        if (qualified == null || resolveClass(qualified) != null) {
            return null;
        }
        String[] parts = qualified.split("\\.");
        ISwc4jAstExpr expr = Swc4jAstIdent.create(parts[0]);
        for (int i = 1; i < parts.length; i++) {
            expr = Swc4jAstMemberExpr.create(expr, Swc4jAstIdentName.create(parts[i]));
        }
        var value = inferElementType(expr);
        if (ArithmeticUtils.isUnknown(compiler, value) && expr instanceof Swc4jAstMemberExpr member
                && resolveClass(qualified.substring(0, qualified.lastIndexOf('.'))) == null) {
            var receiver = inferElementType(member.getObj());
            return getMemberTypes(receiver, true).getOrDefault(parts[parts.length - 1], value);
        }
        return value;
    }

    private String mapTypeQueryToDescriptor(
            Swc4jAstTsTypeQuery typeQuery) throws Swc4jByteCodeCompilerException {
        ISwc4jAstTsTypeQueryExpr exprName = typeQuery.getExprName();
        if (exprName instanceof Swc4jAstTsImportType importType) {
            return mapImportTypeToDescriptor(importType);
        }
        if (exprName instanceof ISwc4jAstTsEntityName entityName) {
            String qualifiedName = AstUtils.extractQualifiedName(entityName);
            if (qualifiedName == null || qualifiedName.isEmpty()) {
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            var value = getQueriedValue(entityName);
            return value == null ? mapTypeNameToDescriptor(typeQuery, qualifiedName, null) : value.type();
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    private String getRecordKeyType(ISwc4jAstTsType key) throws Swc4jByteCodeCompilerException {
        String type = toValueType(key).type();
        String valueType = ValueConversionUtils.getEnumValueType(compiler, type);
        return valueType == null ? type : valueType;
    }

    private GenericTypeInfo mapTypeRefInfo(Swc4jAstTsTypeRef typeRef) throws Swc4jByteCodeCompilerException {
        String typeName = AstUtils.extractQualifiedName(typeRef.getTypeName());
        CompilationContext context = compiler.getMemory().getCompilationContext();
        if (context.isTypeParameter(typeName)) {
            GenericTypeInfo.ElementType typeArgument = context.getTypeArgument(typeName);
            if (typeArgument != null) {
                return typeArgument.genericTypeInfo();
            }
            Swc4jAstTsTypeParam typeParam = context.getTypeParam(typeName);
            ISwc4jAstTsType constraint = context.resolveTypeParameter(typeName).orElse(null);
            TypeScope typeScope = getTypeScope();
            return typeParam == null ? null : GenericTypeInfo.ofVariable(typeParam,
                    () -> {
                        if (constraint == null || !resolvingBounds.add(typeParam)) {
                            return null;
                        }
                        try {
                            return inTypeScope(typeScope, () -> getGenericTypeInfo(constraint));
                        } finally {
                            resolvingBounds.remove(typeParam);
                        }
                    });
        }
        Swc4jAstTsTypeParamInstantiation typeParams = typeRef.getTypeParams().orElse(null);
        ScopedTypeAliasRegistry.TypeAlias typeAlias = findTypeAlias(typeName);
        if (typeAlias != null) {
            return resolveTypeAlias(typeAlias, typeParams).genericTypeInfo();
        }
        List<ISwc4jAstTsType> typeArgs = typeParams == null ? List.of() : typeParams.getParams();
        if (isBuiltInType(typeRef.getTypeName(), ConstantJavaType.TYPE_ALIAS_ARRAY)) {
            return typeArgs.size() == 1 ? GenericTypeInfo.ofArray(toValueType(typeArgs.get(0))) : null;
        }
        if (isBuiltInType(typeRef.getTypeName(), ConstantJavaType.TYPE_ALIAS_RECORD)) {
            // Record without type arguments has string keys and values of any type
            return typeArgs.size() == 2
                    ? GenericTypeInfo.ofRecord(getRecordKeyType(typeArgs.get(0)), toValueType(typeArgs.get(1)))
                    : GenericTypeInfo.ofRecord(ConstantJavaType.LJAVA_LANG_STRING, GenericTypeInfo.ElementType.OBJECT);
        }
        String descriptor = findTypeDescriptor(typeName, typeParams);
        GenericTypeInfo.EnumMember enumMember = descriptor == null ? findEnumMember(typeName) : null;
        if (enumMember != null) {
            return GenericTypeInfo.ofLiterals(Set.of(enumMember));
        }
        if (descriptor == null || !TypeConversionUtils.isObjectDescriptor(descriptor)
                || ConstantJavaType.LJAVA_LANG_OBJECT.equals(descriptor)
                || ConstantJavaType.LJAVA_LANG_STRING.equals(descriptor)) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry()
                .resolveByInternalName(TypeConversionUtils.descriptorToInternalName(descriptor));
        if (typeInfo == null || !typeInfo.isDeclaredInTypeScript()) {
            // The descriptor does not tell that the value was declared with the class of Java
            return GenericTypeInfo.ofClass(toTypeArguments(typeRef.getTypeParams()));
        }
        HeritageUtils.checkTypeArguments(compiler, typeRef, typeInfo, typeArgs);
        List<GenericTypeInfo.ElementType> arguments = HeritageUtils.complete(
                compiler, typeRef, typeInfo, toTypeArguments(typeRef.getTypeParams()));
        return arguments.isEmpty() ? null : GenericTypeInfo.ofClass(arguments);
    }

    private String mapUnionTypeToDescriptor(
            Swc4jAstTsUnionType unionType) throws Swc4jByteCodeCompilerException {
        String descriptor = null;
        boolean isNullable = false;
        for (ISwc4jAstTsType candidateType : unionType.getTypes()) {
            if (isNullType(candidateType)) {
                isNullable = true;
                continue;
            }
            String candidateDescriptor;
            try {
                candidateDescriptor = mapTsTypeToDescriptor(candidateType);
            } catch (Swc4jByteCodeCompilerException e) {
                if (descriptor == null || !hasRecursiveTypeAlias) {
                    throw e;
                }
                // A list of the union itself is no value of the other types
                candidateDescriptor = ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            descriptor = descriptor == null ? candidateDescriptor : getCommonUnionType(descriptor, candidateDescriptor);
            if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(descriptor)) {
                break;
            }
        }
        return descriptor == null ? ConstantJavaType.LJAVA_LANG_OBJECT
                : isNullable ? TypeConversionUtils.getWrapperType(descriptor) : descriptor;
    }

    /**
     * Start the inference of a group of functions.
     */
    public void resetPendingTypes() {
        hasPendingTypes = false;
    }

    /**
     * Find the class that a name refers to at the current position.
     *
     * @param name the simple or qualified name
     * @return the class, or null if there is none or if the name stands for another type
     * @throws Swc4jByteCodeCompilerException if the name is an alias that cannot be resolved
     */
    public JavaTypeInfo resolveClass(String name) throws Swc4jByteCodeCompilerException {
        String descriptor = name == null ? null : findTypeDescriptor(name, null);
        if (descriptor == null || !TypeConversionUtils.isObjectDescriptor(descriptor)) {
            return null;
        }
        String internalName = TypeConversionUtils.descriptorToInternalName(descriptor);
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        if (typeInfo != null) {
            return typeInfo;
        }
        int lastSlash = internalName.lastIndexOf('/');
        return new JavaTypeInfo(
                internalName.substring(lastSlash + 1),
                internalName.substring(0, Math.max(0, lastSlash)).replace('/', '.'),
                internalName,
                ClassHierarchyUtils.isInterface(compiler, internalName) ? JavaType.INTERFACE : JavaType.CLASS);
    }

    /**
     * Find the class that a name refers to at the current position.
     *
     * @param ast  the AST node that contains the name
     * @param name the simple or qualified name
     * @return the class
     * @throws Swc4jByteCodeCompilerException if there is no such class
     */
    public JavaTypeInfo resolveClass(ISwc4jAst ast, String name) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = resolveClass(name);
        if (typeInfo == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast,
                    "Unresolved type: '" + name + "'. Import it or register it as a type alias.");
        }
        return typeInfo;
    }

    /**
     * Resolve a computed name, guarding nested lookups through a constant initializer.
     *
     * @param expr the expression used as the name
     * @return the constant value or null for a dynamic key
     * @throws Swc4jByteCodeCompilerException if the expression depends on itself
     */
    public Object resolveConstant(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        if (!resolvingConstants.add(expr)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), expr, "Circular constant initializer");
        }
        try {
            return LiteralUtils.evaluateConstant(compiler, expr, null);
        } finally {
            resolvingConstants.remove(expr);
        }
    }

    /**
     * Resolve a default type argument in the current type parameter scope.
     *
     * @param parameter the parameter with a default
     * @return its default argument
     * @throws Swc4jByteCodeCompilerException if the default depends on itself
     */
    public GenericTypeInfo.ElementType resolveDefault(Swc4jAstTsTypeParam parameter)
            throws Swc4jByteCodeCompilerException {
        if (!resolvingDefaults.add(parameter)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), parameter,
                    "The default type of " + parameter.getName().getSym() + " refers to itself");
        }
        try {
            return toElementType(parameter.getDefault().orElseThrow());
        } finally {
            resolvingDefaults.remove(parameter);
        }
    }

    private GenericTypeInfo.ElementType resolveIndexedAccessType(Swc4jAstTsIndexedAccessType indexedAccessType)
            throws Swc4jByteCodeCompilerException {
        if (!resolvingIndexes.add(indexedAccessType)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), indexedAccessType, "Circular indexed access type");
        }
        try {
            return getIndexedAccessType(indexedAccessType);
        } finally {
            resolvingIndexes.remove(indexedAccessType);
        }
    }

    private GenericTypeInfo.ElementType getIndexedAccessType(Swc4jAstTsIndexedAccessType indexedAccessType)
            throws Swc4jByteCodeCompilerException {
        var alias = getObjectAlias(indexedAccessType.getObjType());
        ISwc4jAstTsType keyType = indexedAccessType.getIndexType();
        while (keyType instanceof Swc4jAstTsParenthesizedType paren) {
            keyType = paren.getTypeAnn();
        }
        if (alias != null) {
            // Resolve only the requested properties. Resolving the whole alias here may revisit this very index.
            var keys = toElementType(keyType).genericTypeInfo();
            if (keys != null && keys.getLiterals() != null) {
                var ref = (Swc4jAstTsTypeRef) indexedAccessType.getObjType();
                GenericTypeInfo.ElementType result = null;
                for (Object key : keys.getLiterals()) {
                    String name = key instanceof BigDecimal number ? number.stripTrailingZeros().toPlainString() : key.toString();
                    var member = inTypeAlias(alias, ref.getTypeParams().orElse(null), () ->
                            getTypeLiteralMembers((Swc4jAstTsTypeLit) alias.type(), name).get(name));
                    if (member == null) {
                        result = null;
                        break;
                    }
                    result = getCommonType(result, member);
                }
                if (result != null) {
                    return result;
                }
            }
        }
        GenericTypeInfo.ElementType objectType = toElementType(indexedAccessType.getObjType());
        GenericTypeInfo genericTypeInfo = objectType.genericTypeInfo();
        ISwc4jAstTsType indexType = indexedAccessType.getIndexType();
        if (genericTypeInfo != null && genericTypeInfo.getVariable() != null) {
            return getIndexedType(objectType, toElementType(indexType));
        }
        GenericTypeInfo.ElementType elementType = null;
        if (indexType instanceof Swc4jAstTsLitType litType && litType.getLit() instanceof Swc4jAstStr str) {
            Map<String, GenericTypeInfo.ElementType> members =
                    genericTypeInfo == null ? null : genericTypeInfo.getMembers();
            if (members == null && TypeConversionUtils.isObjectDescriptor(objectType.type())) {
                String owner = TypeConversionUtils.descriptorToInternalName(objectType.type());
                compiler.getMemberResolver().findAccessibleField(indexedAccessType, owner, str.getValue(), objectType.type());
                compiler.getMemberResolver().checkPendingMember(owner, str.getValue());
            }
            elementType = getMemberTypes(objectType, true).get(str.getValue());
        }
        GenericTypeInfo.ElementType indexElementType = elementType != null ? null : toElementType(indexType);
        if (elementType == null && indexElementType.genericTypeInfo() != null) {
            elementType = getIndexedType(objectType, indexElementType);
            elementType = GenericTypeInfo.ElementType.OBJECT.equals(elementType) ? null : elementType;
        }
        if (elementType == null && genericTypeInfo != null) {
            Integer index = getTupleLiteralIndex(indexType);
            String primitive = TypeConversionUtils.getPrimitiveType(indexElementType.type());
            if (genericTypeInfo.isTuple() && index == null && TypeConversionUtils.isNumericPrimitive(primitive)
                    && (!ArithmeticUtils.isFloatingPoint(primitive) || indexType instanceof Swc4jAstTsKeywordType)) {
                for (var item : genericTypeInfo.getElementTypes()) {
                    elementType = getCommonType(elementType, item);
                }
            } else {
                elementType = !genericTypeInfo.isTuple() ? genericTypeInfo.getElementType()
                        : index == null ? null : genericTypeInfo.getElementType(index);
            }
        }
        return elementType == null ? GenericTypeInfo.ElementType.OBJECT : elementType;
    }

    private GenericTypeInfo.ElementType resolveTypeAlias(
            ScopedTypeAliasRegistry.TypeAlias typeAlias, Swc4jAstTsTypeParamInstantiation typeArgs)
            throws Swc4jByteCodeCompilerException {
        Map<ScopedTypeAliasRegistry.TypeAlias, GenericTypeInfo.ElementType> typeAliasTypes =
                compiler.getMemory().getTypeAliasTypes();
        GenericTypeInfo.ElementType elementType = typeAliasTypes.get(typeAlias);
        if (elementType != null) {
            return elementType;
        }
        if (resolvingTypeAliases.contains(typeAlias)) {
            if (typeInfoDepth > 0) {
                // An array of the type itself is an array of objects
                hasRecursiveTypeAlias = true;
                return GenericTypeInfo.ElementType.OBJECT;
            }
            throw new Swc4jByteCodeCompilerException(getSourceCode(), typeAlias.type(),
                    "The type alias " + typeAlias.name() + " refers to itself");
        }
        try {
            elementType = inTypeAlias(typeAlias, typeArgs, () -> {
                // The type arguments can use the alias, too
                resolvingTypeAliases.add(typeAlias);
                return toElementType(typeAlias.type());
            });
        } finally {
            resolvingTypeAliases.remove(typeAlias);
        }
        if (typeAlias.typeParamDecl() == null
                && (!hasRecursiveTypeAlias || resolvingTypeAliases.isEmpty() && typeInfoDepth == 0)) {
            typeAliasTypes.put(typeAlias, elementType);
        }
        hasRecursiveTypeAlias &= !resolvingTypeAliases.isEmpty();
        return elementType;
    }

    /**
     * Remember that a type was ignored, because it depends on a function whose type is being inferred.
     */
    public void setPendingType() {
        hasPendingTypes = true;
    }

    /**
     * Get the type of a type annotation.
     *
     * @param tsType the type annotation
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType toElementType(ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        if (tsType instanceof Swc4jAstTsTypeRef typeRef && typeRef.getTypeName() instanceof Swc4jAstIdent ident) {
            GenericTypeInfo.ElementType typeArgument =
                    compiler.getMemory().getCompilationContext().getTypeArgument(ident.getSym());
            if (typeArgument != null) {
                return typeArgument;
            }
        }
        return new GenericTypeInfo.ElementType(mapTsTypeToDescriptor(tsType), getGenericTypeInfo(tsType));
    }

    /**
     * Get the type of a function from its signature.
     *
     * @param typeParams the type parameters
     * @param params     the parameters
     * @param typeAnn    the type of the result, which is void if it is missing
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType toFunctionType(
            Optional<Swc4jAstTsTypeParamDecl> typeParams,
            List<ISwc4jAstTsFnParam> params,
            Optional<Swc4jAstTsTypeAnn> typeAnn) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope = typeParams.map(TypeParameterScope::fromDecl).orElse(null);
        context.pushTypeParameterScope(typeParameterScope);
        try {
            List<GenericTypeInfo.ElementType> paramTypes = new ArrayList<>();
            boolean isVarArgs = false;
            for (ISwc4jAstTsFnParam param : params) {
                ISwc4jAstPat pat = (ISwc4jAstPat) param;
                paramTypes.add(new GenericTypeInfo.ElementType(
                        extractParameterType(pat), extractGenericTypeInfo(getTypeAnn(pat))));
                isVarArgs = param instanceof Swc4jAstRestPat;
            }
            GenericTypeInfo.ElementType returnType = typeAnn.isEmpty()
                    ? new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_VOID, null)
                    : toElementType(typeAnn.get().getTypeAnn());
            int required = getRequiredParameterCount(params.stream().map(ISwc4jAstPat.class::cast).toList());
            return new GenericTypeInfo.ElementType(compiler.getFunctionTypeResolver().getInterfaceDescriptor(
                    paramTypes.stream().map(GenericTypeInfo.ElementType::type).toList(), returnType.type(), isVarArgs, required),
                    GenericTypeInfo.ofFunction(paramTypes, returnType).withRequiredParameterCount(required));
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
    }

    /**
     * Add null to a type that consists of several values or types. The descriptor does not tell it.
     */
    private GenericTypeInfo toNullableInfo(GenericTypeInfo.ElementType type) {
        GenericTypeInfo typeInfo = type.genericTypeInfo();
        if (typeInfo != null) {
            return typeInfo.isConstant() || typeInfo.getLiterals() == null && !type.isKind(GenericTypeInfo.Kind.UNION)
                    ? typeInfo : typeInfo.asNullable();
        }
        if (ConstantJavaType.LJAVA_LANG_BOOLEAN.equals(type.getBoxedType())) {
            return GenericTypeInfo.ofLiterals(Set.of(true, false)).asNullable();
        }
        JavaTypeInfo enumTypeInfo = ValueConversionUtils.getEnumValueType(compiler, type.type()) == null ? null
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(type.type()));
        return enumTypeInfo == null ? null : GenericTypeInfo.ofLiterals(enumTypeInfo.getEnumValues().keySet().stream()
                .map(name -> new GenericTypeInfo.EnumMember(type.type(), name)).collect(Collectors.toSet())).asNullable();
    }

    /**
     * Get the type of an optional parameter or property, whose value can be undefined.
     *
     * @param type the declared type
     * @return the type
     */
    public GenericTypeInfo.ElementType toOptionalType(GenericTypeInfo.ElementType type) {
        return new GenericTypeInfo.ElementType(type.getBoxedType(), toNullableInfo(type));
    }

    /**
     * Get the types of type arguments.
     *
     * @param typeArgs the type arguments
     * @return the types
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public List<GenericTypeInfo.ElementType> toTypeArguments(Optional<Swc4jAstTsTypeParamInstantiation> typeArgs)
            throws Swc4jByteCodeCompilerException {
        List<GenericTypeInfo.ElementType> types = new ArrayList<>();
        for (ISwc4jAstTsType tsType : typeArgs.map(Swc4jAstTsTypeParamInstantiation::getParams).orElse(List.of())) {
            types.add(toElementType(tsType));
        }
        return types;
    }

    /**
     * Get the type of a type annotation of a variable, a parameter, a property or an element.
     *
     * @param tsType the type annotation
     * @return the type
     * @throws Swc4jByteCodeCompilerException if the type has no values
     */
    public GenericTypeInfo.ElementType toValueType(ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType elementType = toElementType(tsType);
        checkValueType(tsType, elementType.type());
        return elementType;
    }

    /**
     * Get the type of an optional type annotation of a variable, a parameter, a property or an element.
     *
     * @param typeAnn the type annotation
     * @return the type, which is Object if there is no annotation
     * @throws Swc4jByteCodeCompilerException if the type has no values
     */
    public GenericTypeInfo.ElementType toValueType(Optional<Swc4jAstTsTypeAnn> typeAnn)
            throws Swc4jByteCodeCompilerException {
        return typeAnn.isEmpty() ? GenericTypeInfo.ElementType.OBJECT : toValueType(typeAnn.get().getTypeAnn());
    }

    /**
     * Get the type of the variable of a parameter. The JVM passes the values of a rest parameter as an array, but the
     * function gets a list unless the parameter is declared as an array.
     *
     * @param pat  the parameter
     * @param type the type of the parameter
     * @return the type of the variable
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType toVariableType(ISwc4jAstPat pat, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        Optional<Swc4jAstTsTypeAnn> typeAnn = getTypeAnn(pat);
        boolean isList = pat instanceof Swc4jAstRestPat && (typeAnn.isEmpty()
                || !TypeConversionUtils.isArrayDescriptor(mapTsTypeToDescriptor(typeAnn.get().getTypeAnn())));
        return isList ? new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_UTIL_LIST, type.genericTypeInfo()) : type;
    }

    @FunctionalInterface
    private interface TypeSupplier<T> {
        T get() throws Swc4jByteCodeCompilerException;
    }

    /**
     * An expression that is only evaluated if a condition has an outcome.
     *
     * @param expr     the expression
     * @param testExpr the condition or null
     * @param outcome  the outcome
     */
    public record Alternative(ISwc4jAstExpr expr, ISwc4jAstExpr testExpr, boolean outcome) {
    }

    private record TypeScope(String packageName, List<TypeParameterScope> typeParameterScopes) {
        private Map<String, GenericTypeInfo.ElementType> getTypeArguments() {
            Map<String, GenericTypeInfo.ElementType> typeArguments = new HashMap<>();
            typeParameterScopes.forEach(scope -> typeArguments.putAll(scope.getTypeBindings()));
            return typeArguments;
        }
    }

    private enum PropertyKind {
        DECLARED,
        ENUMERABLE,
        INDEXED
    }
}
