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
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.ast.ts.*;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ThisUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

/**
 * The type Type resolver.
 */
public final class TypeResolver {
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new Type resolver.
     *
     * @param compiler the compiler
     */
    public TypeResolver(ByteCodeCompiler compiler) {
        this.compiler = compiler;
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
     * Analyzes a type annotation and returns the corresponding ReturnTypeInfo.
     *
     * @param typeAnn the TypeScript type annotation
     * @return ReturnTypeInfo based on the type annotation
     * @throws Swc4jByteCodeCompilerException if type analysis fails
     */
    public ReturnTypeInfo analyzeReturnTypeFromAnnotation(Swc4jAstTsTypeAnn typeAnn)
            throws Swc4jByteCodeCompilerException {
        var tsType = typeAnn.getTypeAnn();
        String descriptor = mapTsTypeToDescriptor(tsType);
        return ReturnTypeInfo.of(getSourceCode(), tsType, descriptor);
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
     * Extract default value expression from a parameter pattern.
     *
     * @param pat the parameter pattern
     * @return the default value expression, or null if not a default parameter
     */
    public ISwc4jAstExpr extractDefaultValue(ISwc4jAstPat pat) {
        if (pat instanceof Swc4jAstAssignPat assignPat) {
            return assignPat.getRight();
        }
        return null;
    }

    /**
     * Extract GenericTypeInfo from a BindingIdent's type annotation if it's a Record type.
     * Phase 2: Support for {@code Record<K, V>} type validation
     *
     * @param bindingIdent binding identifier with potential type annotation
     * @return GenericTypeInfo if the type annotation is a Record type, null otherwise
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo extractGenericTypeInfo(
            Swc4jAstBindingIdent bindingIdent) throws Swc4jByteCodeCompilerException {
        var typeAnn = bindingIdent.getTypeAnn();
        if (typeAnn.isEmpty()) {
            return null;
        }

        ISwc4jAstTsType tsType = typeAnn.get().getTypeAnn();

        // Check if it's a Record type by calling parseRecordType
        // parseRecordType returns null if it's not a Record type
        return parseRecordType(tsType);
    }

    /**
     * Extract member expr prop name string.
     *
     * @param memberExpr the member expr
     * @return the string
     */
    public String extractMemberExprPropName(Swc4jAstMemberExpr memberExpr) {
        if (memberExpr.getProp() instanceof Swc4jAstIdentName identName) {
            return identName.getSym();
        }
        if (memberExpr.getProp() instanceof Swc4jAstPrivateName privateName) {
            return privateName.getName();
        }
        if (memberExpr.getProp() instanceof Swc4jAstComputedPropName computedProp) {
            if (computedProp.getExpr() instanceof Swc4jAstStr str) {
                return str.getValue();
            }
        }
        return null;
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
     * Extract type from parameter pattern (regular param or varargs).
     *
     * @param pat the pat
     * @return the string
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String extractParameterType(
            ISwc4jAstPat pat) throws Swc4jByteCodeCompilerException {
        if (pat instanceof Swc4jAstRestPat restPat) {
            // Varargs parameter - extract type from RestPat's type annotation
            var typeAnn = restPat.getTypeAnn();
            if (typeAnn.isPresent()) {
                ISwc4jAstTsType tsType = typeAnn.get().getTypeAnn();
                // RestPat type annotation is already an array type (int[])
                // We need to map it to the corresponding JVM array descriptor
                return mapTsTypeToDescriptor(tsType);
            }
            // Default to Object[] for untyped varargs
            return ConstantJavaType.ARRAY_LJAVA_LANG_OBJECT;
        } else if (pat instanceof Swc4jAstBindingIdent bindingIdent) {
            // Regular parameter - extract type from type annotation
            var typeAnn = bindingIdent.getTypeAnn();
            if (typeAnn.isPresent()) {
                ISwc4jAstTsType tsType = typeAnn.get().getTypeAnn();
                return mapTsTypeToDescriptor(tsType);
            }
            // Default to Object for untyped parameters
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        } else if (pat instanceof Swc4jAstAssignPat assignPat) {
            // Default parameter - extract type from left side
            return extractParameterType(assignPat.getLeft());
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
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
     * Get an interface with one method for a function type. Equal function types share the interface.
     *
     * @param paramTypes the types of the parameters
     * @param returnType the type of the result
     * @return the descriptor of the interface
     * @throws Swc4jByteCodeCompilerException if the interface cannot be generated
     */
    public String generateFunctionalInterface(List<String> paramTypes, String returnType)
            throws Swc4jByteCodeCompilerException {
        String methodName = "call";
        String methodDescriptor = "(" + String.join("", paramTypes) + ")" + returnType;
        var interfaceNames = compiler.getMemory().getFunctionInterfaceNames();
        String interfaceName = interfaceNames.get(methodDescriptor);
        if (interfaceName == null) {
            String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
            do {
                String simpleName = "$Fn$" + compiler.getMemory().getNextFnInterfaceCounter();
                interfaceName = currentClass == null ? simpleName : currentClass + "/" + simpleName;
            } while (compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(interfaceName) != null);
            interfaceNames.put(methodDescriptor, interfaceName);
            try {
                ClassWriter classWriter = new ClassWriter(interfaceName, ConstantJavaType.JAVA_LANG_OBJECT);
                classWriter.setAccessFlags(0x0601);  // ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT
                classWriter.addAbstractMethod(methodName, methodDescriptor);
                compiler.getMemory().getByteCodeMap().put(interfaceName.replace('/', '.'), classWriter.toByteArray());
            } catch (IOException | IllegalStateException e) {
                throw new Swc4jByteCodeCompilerException(
                        getSourceCode(), null, "Failed to generate functional interface: " + e.getMessage(), e);
            }
            compiler.getMemory().getScopedFunctionalInterfaceRegistry()
                    .register(interfaceName, methodName, paramTypes, returnType);
            JavaTypeInfo typeInfo = new JavaTypeInfo(interfaceName, "", interfaceName, JavaType.INTERFACE);
            typeInfo.setDeclaredInTypeScript(true);
            typeInfo.addMethod(methodName, new MethodInfo(
                    methodName, methodDescriptor, returnType, false, false, true, MemberAccess.PUBLIC));
            compiler.getMemory().getScopedJavaTypeRegistry().registerClass(interfaceName, typeInfo);
        }
        return "L" + interfaceName + ";";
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
     * Check if a parameter has a default value.
     *
     * @param pat the parameter pattern
     * @return true if the parameter has a default value
     */
    public boolean hasDefaultValue(ISwc4jAstPat pat) {
        return pat instanceof Swc4jAstAssignPat;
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
            hasNull |= type == null;
            elementType = getCommonType(elementType == null ? type : elementType, type == null ? elementType : type);
        }
        if (elementType == null) {
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }
        return hasNull ? TypeConversionUtils.getWrapperType(elementType) : elementType;
    }

    /**
     * Infer the JVM type descriptor for an object literal property key.
     * <p>
     * Handles different property name types:
     * - IdentName → String (identifier keys are always strings)
     * - Str → String (string literal keys)
     * - Number → Integer, Long, or Double based on the actual numeric value
     * - BigInt → Long or BigInteger based on size
     * - ComputedPropName → Inferred from the computed expression
     *
     * @param key Property name AST node
     * @return JVM type descriptor (e.g., "Ljava/lang/String;", "Ljava/lang/Integer;", "D")
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String inferKeyType(
            ISwc4jAstPropName key) throws Swc4jByteCodeCompilerException {
        if (key == null) {
            return ConstantJavaType.LJAVA_LANG_STRING; // Default to String
        }

        // IdentName keys are always strings
        if (key instanceof Swc4jAstIdentName) {
            return ConstantJavaType.LJAVA_LANG_STRING;
        }

        // String literal keys
        if (key instanceof Swc4jAstStr) {
            return ConstantJavaType.LJAVA_LANG_STRING;
        }

        // Numeric keys - infer specific numeric type
        if (key instanceof Swc4jAstNumber number) {
            double value = number.getValue();

            // Check if it's a whole number (no decimal part)
            if (value == Math.floor(value) && !Double.isInfinite(value)) {
                // It's an integer value
                long longValue = (long) value;

                // Check if it fits in an int
                if (longValue >= Integer.MIN_VALUE && longValue <= Integer.MAX_VALUE) {
                    return ConstantJavaType.LJAVA_LANG_INTEGER;
                }

                // It needs a long
                return ConstantJavaType.LJAVA_LANG_LONG;
            }

            // It has a decimal part - use Double
            return ConstantJavaType.LJAVA_LANG_DOUBLE;
        }

        // BigInt keys - always Long or BigInteger
        if (key instanceof Swc4jAstBigInt bigInt) {
            // For now, default to Long
            // In the future, could parse the BigInt value and choose BigInteger if needed
            return ConstantJavaType.LJAVA_LANG_LONG;
        }

        // Computed property names - infer from expression
        if (key instanceof Swc4jAstComputedPropName computed) {
            ISwc4jAstExpr expr = computed.getExpr();
            String inferredType = inferTypeFromExpr(expr);
            return inferredType != null ? inferredType : ConstantJavaType.LJAVA_LANG_STRING;
        }

        // Default to String for any unknown key type
        return ConstantJavaType.LJAVA_LANG_STRING;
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
            return compiler.getMemory().getCompilationContext()
                    .getInferredType(ident.getSym(), ConstantJavaType.LJAVA_LANG_OBJECT);
        } else if (expr instanceof Swc4jAstThisExpr) {
            return ThisUtils.getThisType(compiler);
        } else if (expr instanceof Swc4jAstMemberExpr || expr instanceof Swc4jAstSuperPropExpr) {
            ValueLocation location = ValueLocation.of(compiler, expr);
            return location == null ? ConstantJavaType.LJAVA_LANG_OBJECT : location.getType();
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
            return mapTsTypeToDescriptor(tsSatisfiesExpr.getTypeAnn());
        } else if (expr instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return inferTypeFromExpr(tsNonNullExpr.getExpr());
        } else if (expr instanceof Swc4jAstTsConstAssertion tsConstAssertion) {
            return inferTypeFromExpr(tsConstAssertion.getExpr());
        } else if (expr instanceof Swc4jAstTsInstantiation tsInstantiation) {
            return inferTypeFromExpr(tsInstantiation.getExpr());
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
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
            return mapTypeNameToDescriptor(qualifierName);
        }
        String resolvedTypeName = importPath.replace('/', '.') + "." + qualifierName;
        return mapTypeNameToDescriptor(resolvedTypeName);
    }

    private String mapIndexedAccessTypeToDescriptor(
            Swc4jAstTsIndexedAccessType indexedAccessType) throws Swc4jByteCodeCompilerException {
        ISwc4jAstTsType objType = indexedAccessType.getObjType();
        ISwc4jAstTsType indexType = indexedAccessType.getIndexType();

        if (objType instanceof Swc4jAstTsArrayType arrayType) {
            return mapTsTypeToDescriptor(arrayType.getElemType());
        }

        if (objType instanceof Swc4jAstTsTypeRef typeRef
                && typeRef.getTypeName() instanceof Swc4jAstIdent ident
                && ConstantJavaType.TYPE_ALIAS_ARRAY.equals(ident.getSym())
                && typeRef.getTypeParams().isPresent()
                && typeRef.getTypeParams().get().getParams().size() == 1) {
            return mapTsTypeToDescriptor(typeRef.getTypeParams().get().getParams().get(0));
        }

        if (objType instanceof Swc4jAstTsTupleType tupleType) {
            Integer tupleIndex = getTupleLiteralIndex(indexType);
            if (tupleIndex != null && tupleIndex < tupleType.getElemTypes().size()) {
                return mapTsTypeToDescriptor(tupleType.getElemTypes().get(tupleIndex).getTy());
            }
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }

        String objDescriptor = mapTsTypeToDescriptor(objType);
        if (objDescriptor.startsWith(ConstantJavaType.ARRAY_PREFIX)) {
            return TypeConversionUtils.getArrayElementType(objDescriptor);
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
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
            return ConstantJavaType.ABBR_LONG;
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
                case TsBigIntKeyword -> ConstantJavaType.ABBR_LONG;  // Map to long
                case TsVoidKeyword -> ConstantJavaType.ABBR_VOID;
            };
        } else if (tsType instanceof Swc4jAstTsTypeRef typeRef) {
            ISwc4jAstTsEntityName entityName = typeRef.getTypeName();
            if (entityName instanceof Swc4jAstIdent ident) {
                String typeName = ident.getSym();
                // Check if this is Array<T> generic syntax
                if (ConstantJavaType.TYPE_ALIAS_ARRAY.equals(typeName)) {
                    // Array<T> syntax - maps to List interface (more flexible than ArrayList)
                    return ConstantJavaType.LJAVA_UTIL_LIST;
                }
                // Phase 2: Check if this is Record<K, V> generic syntax
                if (ConstantJavaType.TYPE_ALIAS_RECORD.equals(typeName)) {
                    // Record<K, V> syntax - maps to LinkedHashMap
                    return ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP;
                }
                return mapTypeNameToDescriptor(typeName);
            }
        } else if (tsType instanceof Swc4jAstTsFnType fnType) {
            // Function type syntax: (a: int, b: int) => int
            // Generate a custom functional interface at compile time
            List<String> paramTypes = new ArrayList<>();
            for (ISwc4jAstTsFnParam param : fnType.getParams()) {
                paramTypes.add(param instanceof ISwc4jAstPat pat
                        ? extractParameterType(pat) : ConstantJavaType.LJAVA_LANG_OBJECT);
            }
            return generateFunctionalInterface(paramTypes, mapTsTypeToDescriptor(fnType.getTypeAnn().getTypeAnn()));
        }
        // Default to Object for unknown types
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    /**
     * Map type name to descriptor string.
     *
     * @param typeName the type name
     * @return the string
     * @throws Swc4jByteCodeCompilerException if the type cannot be resolved
     */
    public String mapTypeNameToDescriptor(
            String typeName) throws Swc4jByteCodeCompilerException {
        // First check if this is a type parameter (for generics support)
        var context = compiler.getMemory().getCompilationContext();
        if (context.isTypeParameter(typeName)) {
            // Type parameter - resolve to its constraint type (type erasure)
            var constraintOpt = context.resolveTypeParameter(typeName);
            if (constraintOpt.isPresent()) {
                // Has constraint (e.g., T extends Number) - erase to constraint type
                return mapTsTypeToDescriptor(constraintOpt.get());
            } else {
                // No constraint - erase to Object
                return ConstantJavaType.LJAVA_LANG_OBJECT;
            }
        }

        // A declared class wins, which can be in the default package or in the current namespace
        JavaTypeInfo typeInfo = compiler.getMemory().resolveJavaType(typeName);
        if (typeInfo != null) {
            return "L" + typeInfo.getInternalName() + ";";
        }
        String resolvedType = compiler.getMemory().getScopedTypeAliasRegistry().resolve(typeName);
        if (resolvedType == null) {
            resolvedType = typeName;
        }

        return switch (resolvedType) {
            case ConstantJavaType.TYPEOF_BOOLEAN -> ConstantJavaType.ABBR_BOOLEAN;
            case ConstantJavaType.PRIMITIVE_BYTE -> ConstantJavaType.ABBR_BYTE;
            case ConstantJavaType.PRIMITIVE_CHAR -> ConstantJavaType.ABBR_CHARACTER;
            case ConstantJavaType.PRIMITIVE_DOUBLE -> ConstantJavaType.ABBR_DOUBLE;
            case ConstantJavaType.PRIMITIVE_FLOAT -> ConstantJavaType.ABBR_FLOAT;
            case ConstantJavaType.PRIMITIVE_INT -> ConstantJavaType.ABBR_INTEGER;
            case ConstantJavaType.PRIMITIVE_LONG -> ConstantJavaType.ABBR_LONG;
            case ConstantJavaType.PRIMITIVE_SHORT -> ConstantJavaType.ABBR_SHORT;
            case ConstantJavaType.PRIMITIVE_VOID -> ConstantJavaType.ABBR_VOID;
            default -> {
                // Check if this is an enum type - resolve to fully qualified name
                String qualifiedName = resolveEnumTypeName(resolvedType);
                // If the type name was not resolved (no package prefix, not an enum, not qualified),
                // it would produce an invalid descriptor like "LObject;" — throw instead.
                // Exclude single uppercase letter names (likely generic type parameters like T, K, V)
                // that may not be registered in the current context during early analysis phases.
                if (qualifiedName.equals(resolvedType) && !resolvedType.contains(".")
                        && resolvedType.length() > 1) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), null,
                            "Unresolved type: '" + typeName + "'. "
                                    + "Import it or register it as a type alias.");
                }
                yield "L" + qualifiedName.replace('.', '/') + ";";
            }
        };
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
            if (qualifiedName.contains(".")) {
                return mapTypeNameToDescriptor(qualifiedName);
            }
            CompilationContext context = compiler.getMemory().getCompilationContext();
            String inferredType = context.getInferredType(qualifiedName, null);
            if (inferredType != null) {
                return inferredType;
            }
            String resolvedAlias = compiler.getMemory().getScopedTypeAliasRegistry().resolve(qualifiedName);
            if (resolvedAlias != null) {
                return mapTypeNameToDescriptor(resolvedAlias);
            }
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
     * Parses {@code Array<T>} type annotation and extracts the element type.
     * <p>
     * Supports:
     * <ul>
     * <li>{@code Array<number>} → "I" (int)</li>
     * <li>{@code Array<string>} → "Ljava/lang/String;"</li>
     * <li>{@code Array<Array<number>>} → nested array handling</li>
     * </ul>
     *
     * @param tsType TypeScript type annotation (expected to be TsTypeRef for Array)
     * @return element type descriptor, or null if not an Array type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public String parseArrayType(ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        if (!(tsType instanceof Swc4jAstTsTypeRef typeRef)) {
            return null;
        }

        // Check if this is an "Array" type
        ISwc4jAstTsEntityName entityName = typeRef.getTypeName();
        if (!(entityName instanceof Swc4jAstIdent ident)) {
            return null;
        }

        String typeName = ident.getSym();
        if (!ConstantJavaType.TYPE_ALIAS_ARRAY.equals(typeName)) {
            return null;
        }

        // Extract type parameter
        Optional<Swc4jAstTsTypeParamInstantiation> typeParamsOpt = typeRef.getTypeParams();
        if (typeParamsOpt.isEmpty()) {
            // Array without type parameter - default to Array<Object>
            return ConstantJavaType.LJAVA_LANG_OBJECT;
        }

        Swc4jAstTsTypeParamInstantiation typeParams = typeParamsOpt.get();
        List<ISwc4jAstTsType> params = typeParams.getParams();

        if (params.isEmpty() || params.size() > 1) {
            // Array type must have exactly 1 type parameter
            return null;
        }

        // Parse element type (first and only parameter)
        ISwc4jAstTsType elementTsType = params.get(0);
        return mapTsTypeToDescriptor(elementTsType);
    }

    /**
     * Parse {@code Record<K, V>} type annotation to extract generic type parameters.
     * <p>
     * Supports:
     * - {@code Record<string, number>} → GenericTypeInfo.of("Ljava/lang/String;", "I")
     * - {@code Record<number, string>} → GenericTypeInfo.of("Ljava/lang/Integer;", "Ljava/lang/String;")
     * - {@code Record<string, Record<string, number>>} → GenericTypeInfo.ofNested(...)
     *
     * @param tsType TypeScript type annotation (expected to be TsTypeRef with type params)
     * @return GenericTypeInfo containing key and value type descriptors, or null if not a Record type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo parseRecordType(
            ISwc4jAstTsType tsType) throws Swc4jByteCodeCompilerException {
        if (!(tsType instanceof Swc4jAstTsTypeRef typeRef)) {
            return null;
        }

        // Check if this is a "Record" type
        ISwc4jAstTsEntityName entityName = typeRef.getTypeName();
        if (!(entityName instanceof Swc4jAstIdent ident)) {
            return null;
        }

        String typeName = ident.getSym();
        if (!ConstantJavaType.TYPE_ALIAS_RECORD.equals(typeName)) {
            return null;
        }

        // Extract type parameters
        Optional<Swc4jAstTsTypeParamInstantiation> typeParamsOpt = typeRef.getTypeParams();
        if (typeParamsOpt.isEmpty()) {
            // Record without type parameters - default to Record<string, Object>
            return GenericTypeInfo.of(ConstantJavaType.LJAVA_LANG_STRING, ConstantJavaType.LJAVA_LANG_OBJECT);
        }

        Swc4jAstTsTypeParamInstantiation typeParams = typeParamsOpt.get();
        List<ISwc4jAstTsType> params = typeParams.getParams();

        if (params.size() != 2) {
            // Record type must have exactly 2 type parameters
            return null;
        }

        // Parse key type (first parameter)
        ISwc4jAstTsType keyTsType = params.get(0);
        String keyType = mapTsTypeToDescriptor(keyTsType);

        // Parse value type (second parameter)
        ISwc4jAstTsType valueTsType = params.get(1);

        // Check if value type is a nested Record
        GenericTypeInfo nestedInfo = parseRecordType(valueTsType);
        if (nestedInfo != null) {
            // Nested Record type: Record<K, Record<K2, V2>>
            return GenericTypeInfo.ofNested(keyType, nestedInfo);
        }

        // Check if value type is an Array
        String arrayElementType = parseArrayType(valueTsType);
        if (arrayElementType != null) {
            // Array value type: Record<K, Array<T>>
            return GenericTypeInfo.ofArray(keyType, arrayElementType);
        }

        // Simple Record type: Record<K, V>
        String valueType = mapTsTypeToDescriptor(valueTsType);
        return GenericTypeInfo.of(keyType, valueType);
    }

    /**
     * Resolve an enum type name to its fully qualified name.
     * If the type is an enum registered in EnumRegistry, returns the qualified name.
     * Otherwise, returns the type name as-is with package prefix if available.
     */
    private String resolveEnumTypeName(String typeName) {
        // If already qualified (contains '.'), return as-is
        if (typeName.contains(".")) {
            return typeName;
        }

        // Try to find the enum in the registry by checking if any member exists
        // We use a dummy member name since we just want to know if the enum exists
        for (String qualifiedName : compiler.getMemory().getScopedJavaTypeRegistry().getAllEnumNames()) {
            if (qualifiedName.endsWith("." + typeName)) {
                return qualifiedName;
            }
        }

        // Not an enum or not registered yet - add package prefix if available
        String packagePrefix = compiler.getOptions().packagePrefix();
        if (!packagePrefix.isEmpty()) {
            return packagePrefix + "." + typeName;
        }

        return typeName;
    }
}
