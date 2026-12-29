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
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;
import java.util.Optional;

/**
 * Processor for array literal expressions.
 * <p>
 * Handles JavaScript array literals like [1, 2, 3] and compiles them to ArrayList instances.
 */
public final class ArrayLiteralProcessor extends BaseAstProcessor<Swc4jAstArrayLit> {
    /**
     * Constructs a new ArrayLiteralProcessor.
     *
     * @param compiler the bytecode compiler instance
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
        List<Swc4jAstExprOrSpread> elems = arrayLit.getElems().stream().flatMap(Optional::stream).toList();
        String targetType = returnTypeInfo == null ? null : TypeConversionUtils.getReturnDescriptor(returnTypeInfo);
        if (TypeConversionUtils.isArrayDescriptor(targetType)) {
            for (Swc4jAstExprOrSpread elem : elems) {
                if (elem.getSpread().isPresent()) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), elem,
                            "Spread elements are not supported in Java arrays");
                }
            }
            CodeGeneratorUtils.generateVarargsArray(
                    compiler, code, classWriter, CallUtils.getExprs(elems), 0, TypeConversionUtils.getArrayElementType(targetType));
            return;
        }
        var cp = classWriter.getConstantPool();
        code.newInstance(cp.addClass(ConstantJavaType.JAVA_UTIL_ARRAYLIST));
        code.dup();
        code.invokespecial(cp.addMethodRef(
                ConstantJavaType.JAVA_UTIL_ARRAYLIST, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        for (Swc4jAstExprOrSpread elem : elems) {
            code.dup();
            if (elem.getSpread().isPresent()) {
                String type = compiler.getExpressionProcessor().generateValue(code, classWriter, elem.getExpr(), null);
                if (!ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_COLLECTION)) {
                    code.invokestatic(cp.addMethodRef(
                            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_STATIC_API_UTILS,
                            ConstantJavaMethod.METHOD_FROM,
                            ConstantJavaDescriptor.DESCRIPTOR_LJAVA_LANG_OBJECT__LJAVA_UTIL_ARRAYLIST));
                }
                code.invokevirtual(cp.addMethodRef(
                        ConstantJavaType.JAVA_UTIL_ARRAYLIST, "addAll", "(Ljava/util/Collection;)Z"));
            } else {
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, elem.getExpr(), ConstantJavaType.LJAVA_LANG_OBJECT);
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_ARRAYLIST,
                        ConstantJavaMethod.METHOD_ADD, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__Z));
            }
            code.pop();
        }
    }
}
