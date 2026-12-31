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

import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstForHead;
import com.caoccao.swc4j.ast.pat.Swc4jAstArrayPat;
import com.caoccao.swc4j.ast.stmt.Swc4jAstForOfStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo.ElementType;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Utility class for generating iteration-related bytecode.
 * Shared between ForInStatementProcessor and ForOfStatementProcessor.
 */
public final class IterationUtils {
    private IterationUtils() {
    }

    /**
     * Get the type of the values that a for-of loop reads.
     *
     * @param compiler  the compiler
     * @param forOfStmt the loop
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static ElementType getElementType(ByteCodeCompiler compiler, Swc4jAstForOfStmt forOfStmt)
            throws Swc4jByteCodeCompilerException {
        ElementType iterableType = compiler.getTypeResolver().inferElementType(forOfStmt.getRight());
        // A loop with a single variable gets the entry of the map itself
        if (getIterationType(compiler, iterableType.type()) == IterationType.MAP && !isPattern(forOfStmt.getLeft())) {
            GenericTypeInfo typeInfo = compiler.getMemberResolver().getCollectionTypeInfo(iterableType);
            return new ElementType(ConstantJavaType.LJAVA_UTIL_MAP_ENTRY, typeInfo == null || !typeInfo.isRecord() ? null
                    : GenericTypeInfo.ofClass(List.of(
                    new ElementType(typeInfo.getKeyType(), null), typeInfo.getElementType())));
        }
        ElementType elementType = getSpreadType(compiler, iterableType);
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(elementType.type())
                && AstUtils.stripParentheses(forOfStmt.getRight()) instanceof Swc4jAstArrayLit arrayLit) {
            // Nothing else can change the elements of a literal
            elementType = new ElementType(TypeConversionUtils.getWrapperType(
                    compiler.getTypeResolver().inferArrayElementType(arrayLit)), null);
        }
        return elementType;
    }

    /**
     * Resolve the type descriptor to an iteration type.
     *
     * @param compiler       the compiler
     * @param typeDescriptor the JVM type descriptor
     * @return the corresponding IterationType, or null if the type cannot be iterated
     */
    public static IterationType getIterationType(ByteCodeCompiler compiler, String typeDescriptor) {
        if (typeDescriptor == null) {
            return null;
        }
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(typeDescriptor)) {
            return IterationType.STRING;
        }
        if (TypeConversionUtils.isArrayDescriptor(typeDescriptor)) {
            return IterationType.ARRAY;
        }
        if (!TypeConversionUtils.isObjectDescriptor(typeDescriptor)) {
            return null;
        }
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(typeDescriptor) || isStringEnum(compiler, typeDescriptor)) {
            return IterationType.ERASED;
        }
        return ClassHierarchyUtils.isAssignable(compiler, typeDescriptor, ConstantJavaType.LJAVA_UTIL_MAP)
                ? IterationType.MAP
                : ClassHierarchyUtils.isAssignable(compiler, typeDescriptor, "Ljava/lang/Iterable;")
                ? IterationType.ITERABLE : null;
    }

    /**
     * Get the type of the values that a value contains.
     *
     * @param compiler the compiler
     * @param type     the type of the list, the array, the map or the string
     * @return the type
     */
    public static ElementType getSpreadType(ByteCodeCompiler compiler, ElementType type) {
        IterationType iterationType = getIterationType(compiler, type.type());
        if (iterationType == IterationType.STRING || isStringEnum(compiler, type.type())) {
            return new ElementType(ConstantJavaType.LJAVA_LANG_STRING, null);
        }
        GenericTypeInfo genericTypeInfo = compiler.getMemberResolver().getCollectionTypeInfo(type);
        ElementType elementType = genericTypeInfo == null ? null : genericTypeInfo.getElementType();
        if (iterationType == IterationType.ARRAY) {
            return new ElementType(TypeConversionUtils.getArrayElementType(type.type()),
                    elementType == null ? null : elementType.genericTypeInfo());
        }
        if (iterationType == IterationType.MAP) {
            return new ElementType(ConstantJavaType.LJAVA_UTIL_LIST, elementType == null ? null
                    : GenericTypeInfo.ofTuple(List.of(new ElementType(genericTypeInfo.getKeyType(), null), elementType)));
        }
        return elementType == null || iterationType != IterationType.ITERABLE || !genericTypeInfo.isArray()
                ? ElementType.OBJECT : new ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
    }

    /**
     * Is a type a list or a Java array.
     *
     * @param compiler the compiler
     * @param type     the type descriptor or null
     * @return true : yes, false : no
     */
    public static boolean isList(ByteCodeCompiler compiler, String type) {
        return TypeConversionUtils.isArrayDescriptor(type) || TypeConversionUtils.isObjectDescriptor(type)
                && ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST);
    }

    /**
     * Check if a loop assigns the parts of a value to several variables.
     *
     * @param forHead the head of the loop
     * @return true for an array pattern
     */
    public static boolean isPattern(ISwc4jAstForHead forHead) {
        ISwc4jAst target = forHead instanceof Swc4jAstVarDecl varDecl && !varDecl.getDecls().isEmpty()
                ? varDecl.getDecls().get(0).getName() : forHead;
        return target instanceof Swc4jAstArrayPat;
    }

    /**
     * Is a type an enum whose members are used as strings. The runtime converts them to iterate over the characters.
     */
    static boolean isStringEnum(ByteCodeCompiler compiler, String type) {
        return ConstantJavaType.LJAVA_LANG_STRING.equals(ValueConversionUtils.getEnumValueType(compiler, type));
    }

    /**
     * Push the next element. Leave the loop if there is none.
     *
     * @param code         the code
     * @param classWriter  the class writer
     * @param iteratorSlot the slot that contains the iterator
     * @return the program counter of the branch that leaves the loop
     */
    public static int loadNext(CodeBuilder code, ClassWriter classWriter, int iteratorSlot) {
        var cp = classWriter.getConstantPool();
        code.aload(iteratorSlot);
        code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_ITERATOR, ConstantJavaMethod.METHOD_HAS_NEXT, ConstantJavaDescriptor.__Z), 1);
        int endBranch = code.getCurrentOffset();
        code.ifeq(0);
        code.aload(iteratorSlot);
        code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_ITERATOR, ConstantJavaMethod.METHOD_NEXT, ConstantJavaDescriptor.__LJAVA_LANG_OBJECT), 1);
        return endBranch;
    }

    /**
     * Store the iterator of the iterable on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @return the slot that contains the iterator
     */
    public static int storeIterator(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter) {
        code.invokeinterface(classWriter.getConstantPool().addInterfaceMethodRef(
                ConstantJavaType.JAVA_LANG_ITERABLE, ConstantJavaMethod.METHOD_ITERATOR, ConstantJavaDescriptor.__LJAVA_UTIL_ITERATOR), 1);
        int iteratorSlot = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                .allocateTemporary(ConstantJavaType.LJAVA_UTIL_ITERATOR);
        code.astore(iteratorSlot);
        return iteratorSlot;
    }

    /**
     * How a loop gets the elements of a value.
     */
    public enum IterationType {
        /**
         * A Java array, which is read by index.
         */
        ARRAY,
        /**
         * A value whose type is only known at runtime.
         */
        ERASED,
        /**
         * A list, a set or another class that has an iterator.
         */
        ITERABLE,
        /**
         * A map, whose entries are iterated.
         */
        MAP,
        /**
         * A string, whose characters are iterated by code points.
         */
        STRING
    }
}
