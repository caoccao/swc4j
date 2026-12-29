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
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArrayStaticApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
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

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrayLit arrayLit,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String targetType = returnTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        GenericTypeInfo genericTypeInfo = returnTypeInfo == null ? null : returnTypeInfo.genericTypeInfo();
        List<Optional<Swc4jAstExprOrSpread>> elems = arrayLit.getElems();
        if (TypeConversionUtils.isArrayDescriptor(targetType)) {
            generateJavaArray(code, classWriter, arrayLit, TypeConversionUtils.getArrayElementType(targetType));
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
                        genericTypeInfo == null || genericTypeInfo.isRecord()
                                ? null : genericTypeInfo.getElementType(i));
            }
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYLIST,
                    ConstantJavaMethod.METHOD_ADD, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z));
            code.pop();
        }
    }

    private void generateJavaArray(
            CodeBuilder code, ClassWriter classWriter, Swc4jAstArrayLit arrayLit, String elementType)
            throws Swc4jByteCodeCompilerException {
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
            compiler.getExpressionProcessor().generateValue(code, classWriter, elem.getExpr(), elementType);
            CodeGeneratorUtils.storeArrayElement(code, elementType);
        }
    }
}
