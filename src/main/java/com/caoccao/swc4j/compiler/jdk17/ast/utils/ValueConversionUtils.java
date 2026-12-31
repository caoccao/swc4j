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

import com.caoccao.swc4j.ast.expr.Swc4jAstAssignExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.FunctionTypeResolver;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.InterfaceAdapterResolver;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * Converts the value at the top of the operand stack to the type of the place that takes it: a variable,
 * a field, an element, an argument or a result.
 */
public final class ValueConversionUtils {
    private ValueConversionUtils() {
    }

    private static boolean box(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, String fromType, String toType) {
        String wrapperType = TypeConversionUtils.getWrapperType(fromType);
        String targetPrimitiveType = TypeConversionUtils.getPrimitiveType(toType);
        if (TypeConversionUtils.isPrimitiveType(targetPrimitiveType)) {
            // The place takes one wrapper type only, for example Long for an int
            if (!convertPrimitive(code, fromType, targetPrimitiveType)) {
                return false;
            }
            TypeConversionUtils.boxPrimitiveType(code, classWriter, targetPrimitiveType, toType);
            return true;
        }
        if (ConstantJavaType.ABBR_CHARACTER.equals(fromType) && ConstantJavaType.LJAVA_LANG_STRING.equals(toType)) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(ConstantJavaType.JAVA_LANG_STRING,
                    ConstantJavaMethod.METHOD_VALUE_OF, ConstantJavaDescriptor.C__LJAVA_LANG_STRING));
            return true;
        }
        if (!ClassHierarchyUtils.isAssignable(compiler, wrapperType, toType)) {
            return false;
        }
        TypeConversionUtils.boxPrimitiveType(code, classWriter, fromType, wrapperType);
        return true;
    }

    /**
     * Check the source type at an assignment to an interface before type erasure.
     *
     * @param compiler the compiler
     * @param ast      the value being converted
     * @param fromType the source descriptor
     * @param toType   the target descriptor
     * @throws Swc4jByteCodeCompilerException if a required member is missing or incompatible
     */
    public static void checkMembers(ByteCodeCompiler compiler, ISwc4jAst ast, String fromType, String toType)
            throws Swc4jByteCodeCompilerException {
        boolean isFunction = compiler.getFunctionTypeResolver().isPureFunctionType(fromType);
        String missingMember = !isFunction && getDeclaredType(compiler, fromType) == null
                ? null : compiler.getInterfaceAdapterResolver().findMissingMember(fromType, toType);
        if (missingMember != null && ast instanceof ISwc4jAstExpr expr) {
            var value = compiler.getTypeResolver().inferElementType(expr);
            if (value.isKind(GenericTypeInfo.Kind.INTERSECTION)) {
                missingMember = compiler.getInterfaceAdapterResolver().findMissingMember(
                        compiler.getTypeResolver().toVisibleType(value).genericTypeInfo(), toType);
            }
        }
        if (missingMember != null) {
            String typeName = TypeConversionUtils.descriptorToTypeName(toType);
            throw new Swc4jByteCodeCompilerException(compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    isFunction ? "A function cannot be converted to " + typeName + ", because " + typeName
                            + " does not have exactly one abstract method"
                            : "Type " + getTypeName(compiler, fromType) + " cannot be converted to " + typeName
                            + ", because it has no public member " + missingMember + " that fits. Declare the class with "
                            + "implements " + typeName + ", or cast the value if a subclass implements it");
        }
    }

    /**
     * Convert a value.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param fromType    the type of the value, null if it is not known
     * @param toType      the type of the place, null for any type
     * @throws Swc4jByteCodeCompilerException if the value does not fit
     */
    public static void convert(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String fromType,
            String toType) throws Swc4jByteCodeCompilerException {
        if (fromType == null || toType == null || fromType.equals(toType) || ConstantJavaType.ABBR_VOID.equals(toType)) {
            return;
        }
        String enumValueType = CodeBuilder.TYPE_NULL.equals(fromType) ? null : getEnumValueType(compiler, fromType);
        if (enumValueType != null && (ConstantJavaType.LJAVA_LANG_STRING.equals(toType)
                || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(toType)))) {
            // A member of an enum is used like its value
            code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                    TypeConversionUtils.descriptorToInternalName(fromType), ConstantJavaMethod.METHOD_GET_VALUE,
                    "()" + enumValueType));
            convert(compiler, code, classWriter, ast, enumValueType, toType);
            return;
        }
        String targetValueType = CodeBuilder.TYPE_NULL.equals(fromType) ? null : getEnumValueType(compiler, toType);
        boolean isEnumValue = ConstantJavaType.ABBR_INTEGER.equals(targetValueType)
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(fromType));
        if (isEnumValue || targetValueType != null && ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType)) {
            if (isEnumValue && isCombination(ast)) {
                throw new Swc4jByteCodeCompilerException(
                        compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                        "Type " + getTypeName(compiler, fromType) + " cannot be converted to "
                                + getTypeName(compiler, toType)
                                + ", because a combination of flags is no member of the enum. "
                                + "Declare its type as int or number");
            }
            convert(compiler, code, classWriter, ast, fromType, ConstantJavaType.LJAVA_LANG_OBJECT);
            generateEnumConversion(code, classWriter, toType);
            return;
        }
        boolean isConverted;
        if (ConstantJavaType.ABBR_VOID.equals(fromType)) {
            isConverted = false;
        } else if (CodeBuilder.TYPE_NULL.equals(fromType)) {
            isConverted = !TypeConversionUtils.isPrimitiveType(toType);
        } else if (TypeConversionUtils.isPrimitiveType(fromType) && compiler.getInterfaceAdapterResolver().isObjectInterface(toType)) {
            box(compiler, code, classWriter, fromType, ConstantJavaType.LJAVA_LANG_OBJECT);
            compiler.getInterfaceAdapterResolver().generateAdaptation(code, classWriter, ast, toType);
            isConverted = true;
        } else if (TypeConversionUtils.isPrimitiveType(fromType)) {
            isConverted = TypeConversionUtils.isPrimitiveType(toType)
                    ? convertPrimitive(code, fromType, toType)
                    : box(compiler, code, classWriter, fromType, toType);
        } else {
            isConverted = TypeConversionUtils.isPrimitiveType(toType)
                    ? unbox(compiler, code, classWriter, fromType, toType)
                    : convertReference(compiler, code, classWriter, ast, fromType, toType);
        }
        if (!isConverted) {
            throw new Swc4jByteCodeCompilerException(
                    compiler.getMemory().getScopedSourceCode().getSourceCode(), ast,
                    "Type " + getTypeName(compiler, fromType) + " cannot be converted to "
                            + getTypeName(compiler, toType));
        }
    }

    /**
     * Convert an object that a collection contains to its declared type. A number is converted, because other code
     * can add numbers of another type, and null stays null.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param toType      the declared type descriptor
     * @throws Swc4jByteCodeCompilerException if the type cannot be converted
     */
    public static void convertElement(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String toType)
            throws Swc4jByteCodeCompilerException {
        String primitiveType = TypeConversionUtils.getPrimitiveType(toType);
        if (TypeConversionUtils.isPrimitiveType(toType) || !TypeConversionUtils.isNumericPrimitive(primitiveType)
                || ConstantJavaType.ABBR_CHARACTER.equals(primitiveType)) {
            convert(compiler, code, classWriter, ast, ConstantJavaType.LJAVA_LANG_OBJECT, toType);
            return;
        }
        String internalName = TypeConversionUtils.descriptorToInternalName(toType);
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils",
                "to" + internalName.substring(internalName.lastIndexOf('/') + 1), "(Ljava/lang/Object;)" + toType));
    }

    /**
     * Convert a value to its declared type. An object that a collection or a callback passes can be a number of
     * another type.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param fromType    the type descriptor of the value
     * @param toType      the declared type descriptor
     * @throws Swc4jByteCodeCompilerException if the type cannot be converted
     */
    public static void convertElement(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String fromType,
            String toType) throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP.equals(fromType) && isRecordSource(compiler, toType)
                && !compiler.getObjectLiteralProcessor().isInstanceType(toType)) {
            // Recover a concrete type argument from the record view used by its erased bound.
            generateUnwrapping(code, classWriter);
            code.checkcast(classWriter.getConstantPool().addClass(TypeConversionUtils.toInternalName(toType)));
        } else if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType)) {
            convertElement(compiler, code, classWriter, ast, toType);
        } else {
            convert(compiler, code, classWriter, ast, fromType, toType);
        }
    }

    private static boolean convertPrimitive(CodeBuilder code, String fromType, String toType) {
        if (fromType.equals(toType)) {
            return true;
        }
        if (ConstantJavaType.ABBR_BOOLEAN.equals(fromType) || ConstantJavaType.ABBR_BOOLEAN.equals(toType)) {
            return false;
        }
        TypeConversionUtils.convertPrimitiveType(code, fromType, toType);
        return true;
    }

    private static boolean convertReference(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String fromType,
            String toType) throws Swc4jByteCodeCompilerException {
        if (ClassHierarchyUtils.isAssignable(compiler, fromType, toType)) {
            return true;
        }
        if (ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP.equals(toType)
                && (ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType) || isRecordSource(compiler, fromType))) {
            generateRecordView(code, classWriter);
            return true;
        }
        FunctionTypeResolver functionTypeResolver = compiler.getFunctionTypeResolver();
        if (!functionTypeResolver.isPureFunctionType(fromType) && functionTypeResolver.isFunctionType(fromType)
                && getDeclaredType(compiler, toType) != null && getDeclaredType(compiler, toType).isInterface()) {
            compiler.getInterfaceAdapterResolver().generateAdaptation(code, classWriter, ast, toType);
            return true;
        }
        if (functionTypeResolver.isAdaptable(fromType, toType)) {
            functionTypeResolver.generateAdaptation(code, classWriter, ast, fromType, toType);
            return true;
        }
        if (functionTypeResolver.isDifferentFunction(fromType, toType)) {
            return false;
        }
        String fromPrimitiveType = TypeConversionUtils.getPrimitiveType(fromType);
        String toPrimitiveType = TypeConversionUtils.getPrimitiveType(toType);
        if ((TypeConversionUtils.isNumericPrimitive(fromPrimitiveType) || ArithmeticUtils.isErased(compiler, fromType))
                && TypeConversionUtils.isNumericPrimitive(toPrimitiveType)
                && !ConstantJavaType.ABBR_CHARACTER.equals(toPrimitiveType)) {
            // null stays null, and a number of another type is converted
            convertElement(compiler, code, classWriter, ast, toType);
            return true;
        }
        if (isArrayConversion(compiler, fromType, toType) || ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType)
                && (TypeConversionUtils.isArrayDescriptor(toType) || ConstantJavaType.LJAVA_UTIL_LIST.equals(toType)
                || ConstantJavaType.LJAVA_UTIL_ARRAYLIST.equals(toType))) {
            // The value of an unknown type can also be the other kind of array
            generateArrayConversion(code, classWriter, toType);
            return true;
        }
        InterfaceAdapterResolver interfaceAdapterResolver = compiler.getInterfaceAdapterResolver();
        if (interfaceAdapterResolver.isAdaptable(fromType, toType)) {
            if (!ClassHierarchyUtils.isAssignable(compiler, toType, fromType)) {
                checkMembers(compiler, ast, fromType, toType);
            }
            interfaceAdapterResolver.generateAdaptation(code, classWriter, ast, toType);
            return true;
        }
        if (!ClassHierarchyUtils.isAssignable(compiler, toType, fromType) && (isClosedType(compiler, fromType, toType)
                || !isOpenType(compiler, fromType) && !isOpenType(compiler, toType))) {
            return false;
        }
        if (isAdapterPossible(compiler, fromType, toType)) {
            generateUnwrapping(code, classWriter);
        } else if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType)
                && ConstantJavaType.LJAVA_LANG_STRING.equals(toType)) {
            generateValueOfReference(code, classWriter);
        }
        code.checkcast(classWriter.getConstantPool().addClass(TypeConversionUtils.toInternalName(toType)));
        return true;
    }

    private static void generateArrayConversion(CodeBuilder code, ClassWriter classWriter, String toType) {
        var cp = classWriter.getConstantPool();
        int targetClass = cp.addClass(TypeConversionUtils.toInternalName(toType));
        if (TypeConversionUtils.isArrayDescriptor(toType)) {
            code.ldc(targetClass);
            code.invokestatic(cp.addMethodRef(
                    ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_STATIC_API_UTILS,
                    "toArray", "(Ljava/lang/Object;Ljava/lang/Class;)Ljava/lang/Object;"));
        } else {
            code.invokestatic(cp.addMethodRef(
                    ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_STATIC_API_UTILS,
                    "ofArray", ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
        }
        code.checkcast(targetClass);
    }

    /**
     * Generate a cast without a conversion.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node for messages
     * @param fromType    the type of the value
     * @param toType      the type to cast to
     * @throws Swc4jByteCodeCompilerException if the adapter of an interface cannot be generated
     */
    public static void generateCast(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAst ast,
            String fromType,
            String toType) throws Swc4jByteCodeCompilerException {
        if (!TypeConversionUtils.isPrimitiveType(toType) && !ClassHierarchyUtils.isAssignable(compiler, fromType, toType)) {
            if (ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP.equals(toType)
                    && (ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType) || isRecordSource(compiler, fromType))) {
                generateRecordView(code, classWriter);
                return;
            }
            JavaTypeInfo fromInfo = getDeclaredType(compiler, fromType);
            JavaTypeInfo toInfo = getDeclaredType(compiler, toType);
            if (fromInfo != null && toInfo != null && toInfo.isInterface()) {
                // A class or interface in an intersection need not explicitly implement its other interfaces.
                compiler.getInterfaceAdapterResolver().generateAdaptation(code, classWriter, ast, toType);
                return;
            }
            if (isAdapterPossible(compiler, fromType, toType) || fromInfo != null && fromInfo.isInterface()) {
                generateUnwrapping(code, classWriter);
            }
            code.checkcast(classWriter.getConstantPool().addClass(TypeConversionUtils.toInternalName(toType)));
        }
    }

    /**
     * Convert the value on the stack to the member of an enum of the program.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param toType      the type descriptor of the enum
     */
    public static void generateEnumConversion(CodeBuilder code, ClassWriter classWriter, String toType) {
        var cp = classWriter.getConstantPool();
        int enumClass = cp.addClass(TypeConversionUtils.descriptorToInternalName(toType));
        code.ldc(enumClass);
        code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils", "toEnumMember",
                "(Ljava/lang/Object;Ljava/lang/Class;)Ljava/lang/Object;"));
        code.checkcast(enumClass);
    }

    /**
     * Replace an adapter on the stack by the object that it stands for.
     */
    private static void generateUnwrapping(CodeBuilder code, ClassWriter classWriter) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils", "unwrap",
                ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
    }

    /**
     * Replace a member of an enum on the stack by its value, and an adapter by the object that it stands for.
     */
    private static void generateValueOfReference(CodeBuilder code, ClassWriter classWriter) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils", "toValue",
                ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT));
    }

    private static void generateRecordView(CodeBuilder code, ClassWriter classWriter) {
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils", "asRecord",
                "(Ljava/lang/Object;)Ljava/util/LinkedHashMap;"));
    }

    /** Can this class expose program properties through a record view? */
    public static boolean isRecordSource(ByteCodeCompiler compiler, String type) {
        var info = getDeclaredType(compiler, type);
        return info != null && !info.isEnum() && !info.isFunction();
    }

    private static JavaTypeInfo getDeclaredType(ByteCodeCompiler compiler, String type) {
        JavaTypeInfo typeInfo = !TypeConversionUtils.isObjectDescriptor(type) ? null
                : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(
                TypeConversionUtils.descriptorToInternalName(type));
        return typeInfo != null && typeInfo.isDeclaredInTypeScript() ? typeInfo : null;
    }

    /**
     * Get the type of the values of an enum of the program.
     *
     * @param compiler the compiler
     * @param type     the type descriptor or null
     * @return the type descriptor of the values or null if the type is no enum of the program
     */
    public static String getEnumValueType(ByteCodeCompiler compiler, String type) {
        JavaTypeInfo typeInfo = getDeclaredType(compiler, type);
        return typeInfo == null || !typeInfo.isEnum() ? null
                : typeInfo.getEnumValues().values().iterator().next() instanceof String
                ? ConstantJavaType.LJAVA_LANG_STRING : ConstantJavaType.ABBR_INTEGER;
    }

    private static String getTypeName(ByteCodeCompiler compiler, String type) {
        if (CodeBuilder.TYPE_NULL.equals(type)) {
            return type;
        }
        JavaTypeInfo typeInfo = getDeclaredType(compiler, type);
        return typeInfo != null && typeInfo.isFunction() ? "function" : TypeConversionUtils.descriptorToTypeName(type);
    }

    /**
     * Can a value be an adapter although the wanted type is the one of the object that the adapter stands for.
     */
    private static boolean isAdapterPossible(ByteCodeCompiler compiler, String fromType, String toType) {
        JavaTypeInfo fromInfo = getDeclaredType(compiler, fromType);
        JavaTypeInfo toInfo = getDeclaredType(compiler, toType);
        return fromInfo != null && fromInfo.isInterface() && (toInfo == null || !toInfo.isInterface())
                || ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType) && (toInfo != null && !toInfo.isInterface()
                || ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP.equals(toType)
                || ConstantJavaType.LJAVA_UTIL_MAP.equals(toType));
    }

    /**
     * Can the elements of a list be copied to a Java array, or the other way round. The elements of an array of numbers can
     * also be copied to an array of objects.
     *
     * @param compiler the compiler
     * @param fromType the type of the value
     * @param toType   the type to convert to
     * @return true : yes, false : no
     */
    public static boolean isArrayConversion(ByteCodeCompiler compiler, String fromType, String toType) {
        if (TypeConversionUtils.isArrayDescriptor(fromType) && TypeConversionUtils.isArrayDescriptor(toType)) {
            String fromElementType = TypeConversionUtils.getArrayElementType(fromType);
            String toElementType = TypeConversionUtils.getArrayElementType(toType);
            return TypeConversionUtils.isPrimitiveType(fromElementType)
                    && !TypeConversionUtils.isPrimitiveType(toElementType)
                    && ClassHierarchyUtils.isAssignable(
                    compiler, TypeConversionUtils.getWrapperType(fromElementType), toElementType);
        }
        return TypeConversionUtils.isArrayDescriptor(toType)
                ? ClassHierarchyUtils.isAssignable(compiler, fromType, ConstantJavaType.LJAVA_UTIL_LIST)
                : TypeConversionUtils.isArrayDescriptor(fromType)
                && (ConstantJavaType.LJAVA_UTIL_LIST.equals(toType) || ConstantJavaType.LJAVA_UTIL_ARRAYLIST.equals(toType));
    }

    /**
     * Can no value of a type have another type, although one of them is an interface.
     */
    private static boolean isClosedType(ByteCodeCompiler compiler, String fromType, String toType) {
        JavaTypeInfo fromInfo = getDeclaredType(compiler, fromType);
        boolean isToInterface = TypeConversionUtils.isObjectDescriptor(toType)
                && ClassHierarchyUtils.isInterface(compiler, TypeConversionUtils.descriptorToInternalName(toType));
        boolean isFromClass = ConstantJavaType.LJAVA_LANG_STRING.equals(fromType)
                || fromInfo != null && !fromInfo.isInterface();
        return isFromClass && isToInterface || getDeclaredType(compiler, toType) != null
                && ClassHierarchyUtils.isAssignable(compiler, fromType, ConstantJavaType.LJAVA_UTIL_LIST);
    }

    private static boolean isCombination(ISwc4jAst ast) {
        ISwc4jAst innerAst = ast instanceof ISwc4jAstExpr expr ? AstUtils.stripParentheses(expr) : ast;
        return innerAst instanceof Swc4jAstBinExpr binExpr && ArithmeticUtils.isBitwise(binExpr.getOp())
                || innerAst instanceof Swc4jAstAssignExpr assignExpr && switch (assignExpr.getOp()) {
            case BitAndAssign, BitOrAssign, BitXorAssign, LShiftAssign, RShiftAssign, ZeroFillRShiftAssign -> true;
            default -> false;
        };
    }

    /**
     * Check if a type can have sub types that implement anything, or if nothing is known about it.
     */
    private static boolean isOpenType(ByteCodeCompiler compiler, String type) {
        if (!TypeConversionUtils.isObjectDescriptor(type)) {
            return false;
        }
        String internalName = TypeConversionUtils.descriptorToInternalName(type);
        return ClassHierarchyUtils.isInterface(compiler, internalName)
                || !ClassHierarchyUtils.isKnown(compiler, internalName);
    }

    private static boolean unbox(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, String fromType, String toType) {
        if (ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(fromType) && ConstantJavaType.ABBR_BOOLEAN.equals(toType)) {
            // The sign is -1, 0 or 1, whose lowest bit tells zero from the other numbers
            code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.JAVA_MATH_BIGINTEGER, "signum", ConstantJavaDescriptor.__I));
            code.iconst(1);
            code.iand();
            return true;
        }
        String primitiveType = TypeConversionUtils.getPrimitiveType(fromType);
        if (TypeConversionUtils.isPrimitiveType(primitiveType)) {
            if (!primitiveType.equals(toType) && (ConstantJavaType.ABBR_BOOLEAN.equals(primitiveType)
                    || ConstantJavaType.ABBR_BOOLEAN.equals(toType))) {
                return false;
            }
            TypeConversionUtils.unboxWrapperType(code, classWriter, fromType);
            TypeConversionUtils.convertPrimitiveType(code, primitiveType, toType);
            return true;
        }
        String wrapperType = TypeConversionUtils.getWrapperType(toType);
        boolean isNumber = !ConstantJavaType.ABBR_BOOLEAN.equals(toType) && !ConstantJavaType.ABBR_CHARACTER.equals(toType);
        if (isNumber && ClassHierarchyUtils.isAssignable(compiler, fromType, ConstantJavaType.LJAVA_LANG_NUMBER)) {
            unboxNumber(code, classWriter, toType);
            return true;
        }
        if (!ClassHierarchyUtils.isAssignable(compiler, wrapperType, fromType)) {
            return false;
        }
        // The value has an erased type. A number may have another width than the place.
        if (isNumber && ConstantJavaType.LJAVA_LANG_OBJECT.equals(fromType)) {
            generateValueOfReference(code, classWriter);
        }
        code.checkcast(classWriter.getConstantPool().addClass(
                isNumber ? ConstantJavaType.JAVA_LANG_NUMBER : TypeConversionUtils.descriptorToInternalName(wrapperType)));
        if (isNumber) {
            unboxNumber(code, classWriter, toType);
        } else {
            TypeConversionUtils.unboxWrapperType(code, classWriter, wrapperType);
        }
        return true;
    }

    private static void unboxNumber(CodeBuilder code, ClassWriter classWriter, String toType) {
        String methodName = switch (toType) {
            case ConstantJavaType.ABBR_BYTE -> ConstantJavaMethod.METHOD_BYTE_VALUE;
            case ConstantJavaType.ABBR_SHORT -> ConstantJavaMethod.METHOD_SHORT_VALUE;
            case ConstantJavaType.ABBR_LONG -> ConstantJavaMethod.METHOD_LONG_VALUE;
            case ConstantJavaType.ABBR_FLOAT -> ConstantJavaMethod.METHOD_FLOAT_VALUE;
            case ConstantJavaType.ABBR_DOUBLE -> ConstantJavaMethod.METHOD_DOUBLE_VALUE;
            default -> ConstantJavaMethod.METHOD_INT_VALUE;
        };
        code.invokevirtual(classWriter.getConstantPool().addMethodRef(
                ConstantJavaType.JAVA_LANG_NUMBER, methodName, "()" + toType));
    }
}
