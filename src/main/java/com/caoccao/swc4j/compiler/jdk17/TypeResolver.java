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
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ThisUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.ScopedJavaTypeRegistry;
import com.caoccao.swc4j.compiler.memory.ScopedTypeAliasRegistry;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Optional;
import java.util.Set;

/**
 * The type Type resolver.
 */
public final class TypeResolver {
    private final ByteCodeCompiler compiler;
    /**
     * The aliases that are resolved at the moment, which find aliases that refer to themselves.
     */
    private final Set<ScopedTypeAliasRegistry.TypeAlias> resolvingTypeAliases =
            Collections.newSetFromMap(new IdentityHashMap<>());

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

    private static boolean isCharacter(String type) {
        return ConstantJavaType.ABBR_CHARACTER.equals(TypeConversionUtils.getPrimitiveType(type));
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

    /**
     * Analyze return type return type info.
     *
     * @param function     the function
     * @param functionBody the function body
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

        // If no body (e.g., abstract method), default to void
        if (functionBody == null) {
            return new ReturnTypeInfo(ReturnType.VOID, 0, null, null);
        }

        // Fall back to type inference from return statements (including nested ones)
        String returnType = inferReturnType(functionBody);
        if (returnType != null) {
            // If type is ConstantJavaType.ABBR_VOID (void), return void type info
            if (ConstantJavaType.ABBR_VOID.equals(returnType)) {
                return new ReturnTypeInfo(ReturnType.VOID, 0, null, null);
            }
            // Otherwise, create ReturnTypeInfo from the inferred type
            return createReturnTypeInfoFromDescriptor(returnType);
        }

        // No return statements found - default to void
        return new ReturnTypeInfo(ReturnType.VOID, 0, null, null);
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
        if (pat instanceof Swc4jAstAssignPat assignPat) {
            return extractParameterType(assignPat.getLeft());
        }
        Optional<Swc4jAstTsTypeAnn> typeAnn = getTypeAnn(pat);
        boolean isRest = pat instanceof Swc4jAstRestPat;
        if (typeAnn.isEmpty()) {
            return isRest ? ConstantJavaType.ARRAY_LJAVA_LANG_OBJECT : ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        ISwc4jAstTsType tsType = typeAnn.get().getTypeAnn();
        String type = mapTsTypeToDescriptor(tsType);
        if (isRest && !TypeConversionUtils.isArrayDescriptor(type)) {
            GenericTypeInfo genericTypeInfo = getGenericTypeInfo(tsType);
            if (genericTypeInfo == null || genericTypeInfo.isRecord() || genericTypeInfo.getElementType() == null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), pat, "A rest parameter needs an array type");
            }
            return ConstantJavaType.ARRAY_PREFIX + genericTypeInfo.getElementType().type();
        }
        return isOptional(pat) ? TypeConversionUtils.getWrapperType(type) : type;
    }

    /**
     * Extract type string.
     *
     * @param bindingIdent the binding ident
     * @param init         the init
     * @return the string
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String extractType(
            Swc4jAstBindingIdent bindingIdent,
            Optional<ISwc4jAstExpr> init) throws Swc4jByteCodeCompilerException {
        // Check for explicit type annotation
        var typeAnn = bindingIdent.getTypeAnn();
        if (typeAnn.isPresent()) {
            ISwc4jAstTsType tsType = typeAnn.get().getTypeAnn();
            return mapTsTypeToDescriptor(tsType);
        }

        // Type inference from initializer
        if (init.isPresent()) {
            String type = inferTypeFromExpr(init.get());
            // If type is null (e.g., for null literal), default to Object
            return type != null ? type : ConstantJavaType.LJAVA_LANG_OBJECT;
        }

        return ConstantJavaType.LJAVA_LANG_OBJECT; // Default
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
                        throw new Swc4jByteCodeCompilerException(getSourceCode(), null,
                                "The type of the variable " + name + " cannot be inferred. Add a type annotation");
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
                return mapTypeAliasToDescriptor(typeAlias, typeArgs);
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
        return clazz == null ? null : clazz.descriptorString();
    }

    /**
     * Get the type that can hold the values of two types.
     *
     * @param type1 the first type, or null for a null
     * @param type2 the second type, or null for a null
     * @return the common type, or null if both are null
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
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        boolean isPrimitive1 = TypeConversionUtils.isPrimitiveType(type1);
        boolean isPrimitive2 = TypeConversionUtils.isPrimitiveType(type2);
        if (isPrimitive1 && isPrimitive2 && !ConstantJavaType.ABBR_BOOLEAN.equals(type1)
                && !ConstantJavaType.ABBR_BOOLEAN.equals(type2)) {
            return getWidenedType(type1, type2);
        }
        String wrapperType1 = TypeConversionUtils.getWrapperType(type1);
        String wrapperType2 = TypeConversionUtils.getWrapperType(type2);
        if (wrapperType1.equals(wrapperType2)) {
            return wrapperType1; // The primitive cannot hold a null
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
     * Get the declared content of a collection type.
     *
     * @param tsType the type
     * @return the type info, or null if the type is no collection or if its content is not declared
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public GenericTypeInfo getGenericTypeInfo(ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        if (tsType instanceof Swc4jAstTsParenthesizedType parenthesizedType) {
            return getGenericTypeInfo(parenthesizedType.getTypeAnn());
        }
        if (tsType instanceof Swc4jAstTsOptionalType optionalType) {
            return getGenericTypeInfo(optionalType.getTypeAnn());
        }
        if (tsType instanceof Swc4jAstTsTypeOperator typeOperator) {
            return getGenericTypeInfo(typeOperator.getTypeAnn());
        }
        if (tsType instanceof Swc4jAstTsArrayType arrayType) {
            return GenericTypeInfo.ofArray(toElementType(arrayType.getElemType()));
        }
        if (tsType instanceof Swc4jAstTsTupleType tupleType) {
            List<GenericTypeInfo.ElementType> elementTypes = new ArrayList<>();
            for (Swc4jAstTsTupleElement tupleElement : tupleType.getElemTypes()) {
                if (tupleElement.getTy() instanceof Swc4jAstTsRestType) {
                    // The positions after a rest element are not known
                    break;
                }
                elementTypes.add(toElementType(tupleElement.getTy()));
            }
            return elementTypes.isEmpty() ? null : GenericTypeInfo.ofTuple(elementTypes);
        }
        if (!(tsType instanceof Swc4jAstTsTypeRef typeRef)) {
            return null;
        }
        String typeName = AstUtils.extractQualifiedName(typeRef.getTypeName());
        ScopedTypeAliasRegistry.TypeAlias typeAlias = findTypeAlias(typeName);
        if (typeAlias != null) {
            Swc4jAstTsTypeParamInstantiation typeArgs = typeRef.getTypeParams().orElse(null);
            return inTypeAlias(typeAlias, typeArgs, () -> getGenericTypeInfo(typeAlias.type()));
        }
        List<ISwc4jAstTsType> typeArgs = typeRef.getTypeParams()
                .map(Swc4jAstTsTypeParamInstantiation::getParams).orElse(List.of());
        if (ConstantJavaType.TYPE_ALIAS_ARRAY.equals(typeName) && typeArgs.size() == 1) {
            return GenericTypeInfo.ofArray(toElementType(typeArgs.get(0)));
        }
        if (ConstantJavaType.TYPE_ALIAS_RECORD.equals(typeName)) {
            return typeArgs.size() == 2
                    ? GenericTypeInfo.ofRecord(mapTsTypeToDescriptor(typeArgs.get(0)), toElementType(typeArgs.get(1)))
                    : GenericTypeInfo.ofRecord(ConstantJavaType.LJAVA_LANG_STRING,
                    new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_OBJECT, null));
        }
        return null;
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
     * Run an action where the names in the type of an alias are looked up: in the namespace of its declaration and
     * with the type arguments.
     */
    private <T> T inTypeAlias(
            ScopedTypeAliasRegistry.TypeAlias typeAlias,
            Swc4jAstTsTypeParamInstantiation typeArgs,
            TypeSupplier<T> action) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope = new TypeParameterScope();
        if (typeAlias.typeParamDecl() != null) {
            List<Swc4jAstTsTypeParam> typeParams = typeAlias.typeParamDecl().getParams();
            for (int i = 0; i < typeParams.size(); i++) {
                Swc4jAstTsTypeParam typeParam = typeParams.get(i);
                boolean hasTypeArg = typeArgs != null && i < typeArgs.getParams().size();
                typeParameterScope.addTypeParameter(typeParam.getName().getSym(),
                        hasTypeArg ? null : typeParam.getDefault().or(typeParam::getConstraint).orElse(null));
                if (hasTypeArg) {
                    // The arguments belong to the scope that uses the alias
                    typeParameterScope.setTypeArgument(
                            typeParam.getName().getSym(), toElementType(typeArgs.getParams().get(i)));
                }
            }
        }
        if (!resolvingTypeAliases.add(typeAlias)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), typeAlias.type(),
                    "The type alias " + typeAlias.name() + " refers to itself");
        }
        compiler.getMemory().getScopedPackage().enterPackage(typeAlias.packageName());
        context.pushTypeParameterScope(typeParameterScope);
        try {
            return action.get();
        } finally {
            if (!typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
            compiler.getMemory().getScopedPackage().exitScope();
            resolvingTypeAliases.remove(typeAlias);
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
     * Infer the type of an expression together with the types of its elements. This resolves a chain of members and
     * calls only once.
     *
     * @param expr the expression
     * @return the types, whose type descriptor is null for null
     * @throws Swc4jByteCodeCompilerException if the type cannot be determined
     */
    public GenericTypeInfo.ElementType inferElementType(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return inferElementType(parenExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return inferElementType(tsNonNullExpr.getExpr());
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            return compiler.getCallExpressionProcessor().inferElementType(callExpr);
        } else if (expr instanceof Swc4jAstOptChainExpr optChainExpr) {
            return compiler.getOptionalChainExpressionProcessor().inferElementType(optChainExpr);
        }
        ValueLocation location = ValueLocation.of(compiler, expr);
        return location != null
                ? new GenericTypeInfo.ElementType(location.getType(), location.getGenericTypeInfo())
                : new GenericTypeInfo.ElementType(inferTypeFromExpr(expr), inferGenericTypeInfo(expr));
    }

    /**
     * Get the declared content of the collection that an expression returns.
     *
     * @param expr the expression
     * @return the type info or null if it is not known
     * @throws Swc4jByteCodeCompilerException if the type of the expression cannot be resolved
     */
    public GenericTypeInfo inferGenericTypeInfo(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return inferGenericTypeInfo(parenExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return inferGenericTypeInfo(tsNonNullExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsAsExpr tsAsExpr) {
            return getGenericTypeInfo(tsAsExpr.getTypeAnn());
        } else if (expr instanceof Swc4jAstTsTypeAssertion tsTypeAssertion) {
            return getGenericTypeInfo(tsTypeAssertion.getTypeAnn());
        } else if (expr instanceof Swc4jAstIdent || expr instanceof Swc4jAstMemberExpr
                || expr instanceof Swc4jAstSuperPropExpr) {
            ValueLocation location = ValueLocation.of(compiler, expr);
            return location == null ? null : location.getGenericTypeInfo();
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            return compiler.getCallExpressionProcessor().inferElementType(callExpr).genericTypeInfo();
        } else if (expr instanceof Swc4jAstOptChainExpr optChainExpr) {
            return compiler.getOptionalChainExpressionProcessor().inferElementType(optChainExpr).genericTypeInfo();
        } else if (expr instanceof Swc4jAstCondExpr condExpr) {
            GenericTypeInfo genericTypeInfo = inferGenericTypeInfo(condExpr.getCons());
            return genericTypeInfo != null && genericTypeInfo.equals(inferGenericTypeInfo(condExpr.getAlt()))
                    ? genericTypeInfo : null;
        }
        return null;
    }

    /**
     * Infer the type that holds the values of all return statements. A function that returns an int on one path and
     * a double on another one returns a double.
     */
    private String inferReturnType(Swc4jAstFunctionBody functionBody) throws Swc4jByteCodeCompilerException {
        String returnType = null;
        for (String type : compiler.getVariableAnalyzer().inferReturnTypes(functionBody)) {
            // A null has any reference type
            String valueType = type == null ? ConstantJavaType.LJAVA_LANG_OBJECT : type;
            if (returnType == null || ConstantJavaType.ABBR_VOID.equals(returnType)) {
                returnType = valueType;
            } else if (!ConstantJavaType.ABBR_VOID.equals(valueType)) {
                returnType = getCommonType(returnType, valueType);
            }
        }
        return returnType;
    }

    /**
     * Infer the type of the value that an expression leaves on the stack without a type hint.
     *
     * @param expr the expression
     * @return the descriptor, or null for a null, which has the type of its surroundings
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public String inferTypeFromExpr(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        if (expr instanceof Swc4jAstParenExpr parenExpr) {
            return inferTypeFromExpr(parenExpr.getExpr());
        } else if (expr instanceof Swc4jAstNull) {
            return null;
        } else if (expr instanceof Swc4jAstNumber number) {
            return compiler.getNumberLiteralProcessor().inferType(number, false);
        } else if (expr instanceof Swc4jAstBool) {
            return ConstantJavaType.ABBR_BOOLEAN;
        } else if (expr instanceof Swc4jAstBigInt) {
            return ConstantJavaType.LJAVA_MATH_BIGINTEGER;
        } else if (expr instanceof Swc4jAstStr || expr instanceof Swc4jAstTpl) {
            return ConstantJavaType.LJAVA_LANG_STRING;
        } else if (expr instanceof Swc4jAstRegex) {
            return ConstantJavaType.LJAVA_UTIL_REGEX_PATTERN;
        } else if (expr instanceof Swc4jAstArrayLit) {
            return ConstantJavaType.LJAVA_UTIL_ARRAYLIST;
        } else if (expr instanceof Swc4jAstObjectLit) {
            return ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP;
        } else if (expr instanceof Swc4jAstIdent ident) {
            return inferTypeFromIdent(ident);
        } else if (expr instanceof Swc4jAstThisExpr) {
            return ThisUtils.getThisType(compiler);
        } else if (expr instanceof Swc4jAstMemberExpr || expr instanceof Swc4jAstSuperPropExpr) {
            ValueLocation location = ValueLocation.of(compiler, expr);
            if (location != null) {
                return location.getType();
            }
            FunctionTypeResolver.FunctionReference reference = compiler.getFunctionTypeResolver().findReference(expr);
            return reference == null ? ConstantJavaType.LJAVA_LANG_OBJECT
                    : compiler.getFunctionTypeResolver().getReferenceType(reference);
        } else if (expr instanceof Swc4jAstCallExpr callExpr) {
            return compiler.getCallExpressionProcessor().inferType(callExpr);
        } else if (expr instanceof Swc4jAstOptChainExpr optChainExpr) {
            return compiler.getOptionalChainExpressionProcessor().inferType(optChainExpr);
        } else if (expr instanceof Swc4jAstNewExpr newExpr) {
            return "L" + compiler.getNewExpressionProcessor().getInternalName(newExpr) + ";";
        } else if (expr instanceof Swc4jAstAssignExpr assignExpr) {
            return compiler.getAssignExpressionProcessor().inferType(assignExpr);
        } else if (expr instanceof Swc4jAstUpdateExpr updateExpr) {
            return compiler.getUpdateExpressionProcessor().inferType(updateExpr);
        } else if (expr instanceof Swc4jAstBinExpr binExpr) {
            return compiler.getBinaryExpressionProcessor().inferType(binExpr);
        } else if (expr instanceof Swc4jAstUnaryExpr unaryExpr) {
            return compiler.getUnaryExpressionProcessor().inferType(unaryExpr);
        } else if (expr instanceof Swc4jAstCondExpr condExpr) {
            return compiler.getConditionalExpressionProcessor().inferType(condExpr);
        } else if (expr instanceof Swc4jAstSeqExpr seqExpr) {
            var exprs = seqExpr.getExprs();
            return exprs.isEmpty() ? ConstantJavaType.ABBR_VOID : inferTypeFromExpr(exprs.get(exprs.size() - 1));
        } else if (expr instanceof Swc4jAstArrowExpr arrowExpr) {
            return compiler.getArrowExpressionProcessor().getInterfaceDescriptor(arrowExpr);
        } else if (expr instanceof Swc4jAstFnExpr fnExpr) {
            return compiler.getArrowExpressionProcessor().getInterfaceDescriptor(
                    compiler.getFunctionExpressionProcessor().toArrowExpr(fnExpr));
        } else if (expr instanceof Swc4jAstClassExpr) {
            return ConstantJavaType.LJAVA_LANG_CLASS;
        } else if (expr instanceof Swc4jAstTaggedTpl taggedTpl) {
            return compiler.getTaggedTemplateLiteralProcessor().inferType(taggedTpl);
        } else if (expr instanceof Swc4jAstTsAsExpr tsAsExpr) {
            return mapTsTypeToDescriptor(tsAsExpr.getTypeAnn());
        } else if (expr instanceof Swc4jAstTsTypeAssertion tsTypeAssertion) {
            return mapTsTypeToDescriptor(tsTypeAssertion.getTypeAnn());
        } else if (expr instanceof Swc4jAstTsSatisfiesExpr tsSatisfiesExpr) {
            // The type is only checked, the expression keeps its own one
            return inferTypeFromExpr(tsSatisfiesExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return inferTypeFromExpr(tsNonNullExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsConstAssertion tsConstAssertion) {
            return inferTypeFromExpr(tsConstAssertion.getExpr());
        } else if (expr instanceof Swc4jAstTsInstantiation tsInstantiation) {
            return inferTypeFromExpr(tsInstantiation.getExpr());
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    private String inferTypeFromIdent(Swc4jAstIdent ident) throws Swc4jByteCodeCompilerException {
        String type = getVariableType(ident.getSym());
        if (type != null) {
            return type;
        }
        FunctionTypeResolver.FunctionReference reference = compiler.getFunctionTypeResolver().findReference(ident);
        if (reference != null) {
            return compiler.getFunctionTypeResolver().getReferenceType(reference);
        }
        // These names are no keywords, so a variable can hide them
        return ident.isUndefined() ? null
                : ident.isNaN() || ident.isInfinity() ? ConstantJavaType.ABBR_DOUBLE : ConstantJavaType.LJAVA_LANG_OBJECT;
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

    private String mapIndexedAccessTypeToDescriptor(
            Swc4jAstTsIndexedAccessType indexedAccessType) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo genericTypeInfo = getGenericTypeInfo(indexedAccessType.getObjType());
        if (genericTypeInfo == null) {
            // The type has to exist, even if nothing is known about its members
            mapTsTypeToDescriptor(indexedAccessType.getObjType());
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        Integer index = getTupleLiteralIndex(indexedAccessType.getIndexType());
        GenericTypeInfo.ElementType elementType = !genericTypeInfo.isTuple() ? genericTypeInfo.getElementType()
                : index == null ? null : genericTypeInfo.getElementType(index);
        return elementType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : elementType.type();
    }

    private String mapIntersectionTypeToDescriptor(
            Swc4jAstTsIntersectionType intersectionType) throws Swc4jByteCodeCompilerException {
        if (intersectionType.getTypes().isEmpty()) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        String descriptor = mapTsTypeToDescriptor(intersectionType.getTypes().get(0));
        for (int i = 1; i < intersectionType.getTypes().size(); i++) {
            String nextDescriptor = mapTsTypeToDescriptor(intersectionType.getTypes().get(i));
            if (!descriptor.equals(nextDescriptor)) {
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
        }
        return descriptor;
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
        } else if (tsType instanceof Swc4jAstTsTypeLit) {
            // The members of an object without a class are accessed at runtime
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        } else if (tsType instanceof Swc4jAstTsArrayType arrayType) {
            // type[] syntax - maps to Java array
            String elemType = mapTsTypeToDescriptor(arrayType.getElemType());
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
            return mapIndexedAccessTypeToDescriptor(indexedAccessType);
        } else if (tsType instanceof Swc4jAstTsTypeOperator typeOperator) {
            return mapTypeOperatorToDescriptor(typeOperator);
        } else if (tsType instanceof Swc4jAstTsTypeQuery typeQuery) {
            return mapTypeQueryToDescriptor(typeQuery);
        } else if (tsType instanceof Swc4jAstTsImportType importType) {
            return mapImportTypeToDescriptor(importType);
        } else if (tsType instanceof Swc4jAstTsTypePredicate) {
            // Type predicates are function-return boolean contracts at runtime.
            return ConstantJavaType.ABBR_BOOLEAN;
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
            if (ConstantJavaType.TYPE_ALIAS_ARRAY.equals(typeName)) {
                // Array<T> syntax - maps to List interface (more flexible than ArrayList)
                return ConstantJavaType.LJAVA_UTIL_LIST;
            }
            if (ConstantJavaType.TYPE_ALIAS_RECORD.equals(typeName)) {
                // Record<K, V> syntax - maps to LinkedHashMap
                return ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP;
            }
            return mapTypeNameToDescriptor(typeRef, typeName, typeRef.getTypeParams().orElse(null));
        } else if (tsType instanceof Swc4jAstTsFnType fnType) {
            // Function type syntax: (a: int, b: int) => int
            // Generate a custom functional interface at compile time
            List<String> paramTypes = new ArrayList<>();
            boolean isVarArgs = false;
            for (ISwc4jAstTsFnParam param : fnType.getParams()) {
                paramTypes.add(extractParameterType((ISwc4jAstPat) param));
                isVarArgs = param instanceof Swc4jAstRestPat;
            }
            return compiler.getFunctionTypeResolver().getInterfaceDescriptor(
                    paramTypes, mapTsTypeToDescriptor(fnType.getTypeAnn().getTypeAnn()), isVarArgs);
        }
        throw new Swc4jByteCodeCompilerException(
                getSourceCode(), tsType, "Unsupported type: " + tsType.getType().name());
    }

    private String mapTypeAliasToDescriptor(
            ScopedTypeAliasRegistry.TypeAlias typeAlias, Swc4jAstTsTypeParamInstantiation typeArgs)
            throws Swc4jByteCodeCompilerException {
        return inTypeAlias(typeAlias, typeArgs, () -> mapTsTypeToDescriptor(typeAlias.type()));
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
            return constraint.isPresent()
                    ? mapTsTypeToDescriptor(constraint.get()) : ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        String descriptor = findTypeDescriptor(typeName, typeArgs);
        if (descriptor == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), ast, "Unresolved type: '" + typeName + "'. "
                    + "Import it or register it as a type alias.");
        }
        return descriptor;
    }

    private String mapTypeOperatorToDescriptor(
            Swc4jAstTsTypeOperator typeOperator) throws Swc4jByteCodeCompilerException {
        return switch (typeOperator.getOp()) {
            case KeyOf -> ConstantJavaType.LJAVA_LANG_STRING;
            case ReadOnly, Unique -> mapTsTypeToDescriptor(typeOperator.getTypeAnn());
        };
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
            String variableType = getVariableType(qualifiedName);
            return variableType == null ? mapTypeNameToDescriptor(typeQuery, qualifiedName, null) : variableType;
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    private String mapUnionTypeToDescriptor(
            Swc4jAstTsUnionType unionType) throws Swc4jByteCodeCompilerException {
        if (unionType.getTypes().isEmpty()) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        String descriptor = null;
        for (ISwc4jAstTsType candidateType : unionType.getTypes()) {
            String candidateDescriptor = mapTsTypeToDescriptor(candidateType);
            if (ConstantJavaType.ABBR_VOID.equals(candidateDescriptor)) {
                candidateDescriptor = ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            if (descriptor == null) {
                descriptor = candidateDescriptor;
            } else {
                // A primitive type holds its own values only, any other mix is an object
                descriptor = descriptor.equals(candidateDescriptor) ? descriptor
                        : TypeConversionUtils.isPrimitiveType(descriptor)
                        && TypeConversionUtils.isPrimitiveType(candidateDescriptor)
                        ? getWidenedType(descriptor, candidateDescriptor) : ConstantJavaType.LJAVA_LANG_OBJECT;
            }
            if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(descriptor)) {
                break;
            }
        }
        return descriptor != null ? descriptor : ConstantJavaType.LJAVA_LANG_OBJECT;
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

    private GenericTypeInfo.ElementType toElementType(ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        if (tsType instanceof Swc4jAstTsTypeRef typeRef && typeRef.getTypeName() instanceof Swc4jAstIdent ident) {
            GenericTypeInfo.ElementType typeArgument =
                    compiler.getMemory().getCompilationContext().getTypeArgument(ident.getSym());
            if (typeArgument != null) {
                return typeArgument;
            }
        }
        return new GenericTypeInfo.ElementType(mapTsTypeToDescriptor(tsType), getGenericTypeInfo(tsType));
    }

    @FunctionalInterface
    private interface TypeSupplier<T> {
        T get() throws Swc4jByteCodeCompilerException;
    }
}
