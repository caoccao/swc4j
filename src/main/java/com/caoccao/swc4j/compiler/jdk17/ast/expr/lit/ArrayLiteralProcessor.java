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

package com.caoccao.swc4j.compiler.jdk17.ast.expr.lit;

import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArrayStaticApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;
import java.util.Optional;

/**
 * Generates array literals, which are {@link java.util.ArrayList}s or Java arrays if the target is an array.
 */
public final class ArrayLiteralProcessor extends BaseAstProcessor<Swc4jAstArrayLit> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ArrayLiteralProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    private static boolean isCharacter(GenericTypeInfo.ElementType type) {
        return ConstantJavaType.ABBR_CHARACTER.equals(TypeConversionUtils.getPrimitiveType(type.type()));
    }

    /**
     * Get the type of a list with elements of a type. The type of integers is not known, because the list can get
     * fractions later.
     *
     * @param compiler    the compiler
     * @param elementType the type of the elements or null
     * @return the type information or null if the type is not known
     */
    public static GenericTypeInfo toElementTypeInfo(ByteCodeCompiler compiler, GenericTypeInfo.ElementType elementType) {
        if (elementType == null || elementType.type() == null || ConstantJavaType.ABBR_VOID.equals(elementType.type())
                || ArithmeticUtils.isUnknown(compiler, elementType)) {
            return null;
        }
        String primitiveType = TypeConversionUtils.getPrimitiveType(elementType.type());
        return TypeConversionUtils.isNumericPrimitive(primitiveType) && !ArithmeticUtils.isFloatingPoint(primitiveType)
                ? null : GenericTypeInfo.ofArray(
                new GenericTypeInfo.ElementType(elementType.getBoxedType(), elementType.withoutLiterals()));
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrayLit arrayLit,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String targetType = returnTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        GenericTypeInfo genericTypeInfo = returnTypeInfo == null ? null : returnTypeInfo.genericTypeInfo();
        List<Optional<Swc4jAstExprOrSpread>> elems = arrayLit.getElems();
        // A literal next to elements with a type gets their type
        GenericTypeInfo.ElementType contextType = genericTypeInfo != null ? null : inferContextType(arrayLit);
        if (TypeConversionUtils.isArrayDescriptor(targetType)) {
            generateJavaArray(code, classWriter, arrayLit, new GenericTypeInfo.ElementType(
                    TypeConversionUtils.getArrayElementType(targetType),
                    genericTypeInfo == null || genericTypeInfo.getElementType() == null
                            ? null : genericTypeInfo.getElementType().genericTypeInfo()));
            return;
        }
        var cp = classWriter.getConstantPool();
        code.newInstance(cp.addClass(ConstantJavaType.JAVA_UTIL_ARRAYLIST));
        code.dup();
        code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYLIST,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        for (int i = 0; i < elems.size(); i++) {
            Swc4jAstExprOrSpread elem = elems.get(i).orElse(null);
            code.dup();
            if (elem == null) {
                // A hole is read as undefined
                code.aconst_null();
            } else if (elem.getSpread().isPresent()) {
                String type = compiler.getTypeResolver().inferTypeFromExpr(elem.getExpr());
                if (!ArithmeticUtils.isErased(compiler, type)
                        && IterationUtils.getIterationType(compiler, type) == null) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), elem,
                            "A value of the type " + TypeConversionUtils.descriptorToTypeName(type)
                                    + " cannot be spread in an array");
                }
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, elem.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
                code.invokestatic(cp.addMethodRef(
                        ArrayStaticApiUtils.class.getName().replace('.', '/'),
                        "toList", "(Ljava/lang/Object;)Ljava/util/List;"));
                code.invokevirtual(cp.addMethodRef(
                        ConstantJavaType.JAVA_UTIL_ARRAYLIST, "addAll", "(Ljava/util/Collection;)Z"));
                code.pop();
                continue;
            } else {
                compiler.getExpressionProcessor().generateElement(code, classWriter, elem.getExpr(),
                        genericTypeInfo != null && genericTypeInfo.isArray() ? genericTypeInfo.getElementType(i)
                                : contextType != null && LiteralUtils.isContextual(elem.getExpr())
                                && LiteralTypeUtils.isFitting(compiler, elem.getExpr(), contextType) ? contextType : null);
            }
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYLIST,
                    ConstantJavaMethod.METHOD_ADD, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z));
            code.pop();
        }
    }

    private void generateJavaArray(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstArrayLit arrayLit, GenericTypeInfo.ElementType type)
            throws Swc4jByteCodeCompilerException {
        String elementType = type.type();
        List<Optional<Swc4jAstExprOrSpread>> elems = arrayLit.getElems();
        CodeGeneratorUtils.loadInt(code, classWriter, elems.size());
        CodeGeneratorUtils.newArray(code, classWriter, elementType);
        for (int i = 0; i < elems.size(); i++) {
            Swc4jAstExprOrSpread elem = elems.get(i).orElse(null);
            if (elem == null) {
                if (TypeConversionUtils.isPrimitiveType(elementType)) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), arrayLit,
                            "An array of " + TypeConversionUtils.descriptorToTypeName(elementType)
                                    + " cannot have empty elements");
                }
                // The element is null already
                continue;
            }
            if (elem.getSpread().isPresent()) {
                throw new Swc4jByteCodeCompilerException(
                        getSourceCode(), elem, "Spread elements are not supported in Java arrays");
            }
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, elem.getExpr(), elementType, type.genericTypeInfo());
            CodeGeneratorUtils.storeArrayElement(code, elementType);
        }
    }

    /**
     * Infer the common type of all elements that have a type of their own, which excludes literals.
     */
    private GenericTypeInfo.ElementType inferContextType(Swc4jAstArrayLit arrayLit) throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        List<Swc4jAstExprOrSpread> elems = arrayLit.getElems().stream().flatMap(Optional::stream).toList();
        if (elems.stream().noneMatch(elem -> elem.getSpread().isEmpty() && LiteralUtils.isContextual(elem.getExpr()))) {
            return null;
        }
        GenericTypeInfo.ElementType contextType = null;
        for (Swc4jAstExprOrSpread elem : elems) {
            GenericTypeInfo.ElementType type = LiteralUtils.isContextual(elem.getExpr())
                    ? null : typeResolver.inferElementType(elem.getExpr());
            if (type != null && elem.getSpread().isPresent()) {
                type = IterationUtils.getSpreadType(compiler, type);
            }
            if (type != null && type.type() != null) {
                contextType = typeResolver.getCommonType(contextType, type);
            }
        }
        return contextType == null || ArithmeticUtils.isUnknown(compiler, contextType) ? null : contextType;
    }

    /**
     * Infer the type of the elements of a literal. The type of integers is not known, because the list can get fractions
     * later.
     *
     * @param arrayLit the array literal
     * @return the type information or null if the elements have no common type
     */
    public GenericTypeInfo inferTypeInfo(Swc4jAstArrayLit arrayLit) {
        TypeResolver typeResolver = compiler.getTypeResolver();
        GenericTypeInfo.ElementType elementType = null;
        try {
            GenericTypeInfo.ElementType contextType = inferContextType(arrayLit);
            for (Optional<Swc4jAstExprOrSpread> elem : arrayLit.getElems()) {
                if (elem.isEmpty()) {
                    continue;
                }
                boolean isContextual = contextType != null && elem.get().getSpread().isEmpty()
                        && LiteralUtils.isContextual(elem.get().getExpr())
                        && LiteralTypeUtils.isFitting(compiler, elem.get().getExpr(), contextType);
                GenericTypeInfo.ElementType type = isContextual
                        ? contextType : typeResolver.inferElementType(elem.get().getExpr());
                if (elem.get().getSpread().isPresent()) {
                    type = IterationUtils.getSpreadType(compiler, type);
                }
                if (type.type() == null) {
                    continue;
                }
                if (ConstantJavaType.ABBR_VOID.equals(type.type()) || ArithmeticUtils.isUnknown(compiler, type)
                        || elementType != null && isCharacter(type) != isCharacter(elementType)) {
                    return null;
                }
                elementType = typeResolver.getCommonType(elementType, type);
            }
        } catch (Swc4jByteCodeCompilerException | PendingTypeException e) {
            // The error is reported when the element is generated
            return null;
        }
        return toElementTypeInfo(compiler, elementType);
    }
}
