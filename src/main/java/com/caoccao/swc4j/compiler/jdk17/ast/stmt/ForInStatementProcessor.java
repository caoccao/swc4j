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

package com.caoccao.swc4j.compiler.jdk17.ast.stmt;

import com.caoccao.swc4j.ast.stmt.Swc4jAstForInStmt;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LoopUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generator for for-in loops.
 * <p>
 * For-in loops iterate over the keys of an object (Map), indices of an array (List),
 * or indices of a string (String). Type checking is performed at compile-time using
 * the type hierarchy registered in ScopedJavaTypeRegistry.
 * <p>
 * Bytecode pattern for objects (Map):
 * <pre>
 *   aload obj                              // Load object
 *   invokeinterface Map.keySet()           // Get key set
 *   invokeinterface Set.iterator()         // Get iterator
 *   astore iterator                        // Store iterator
 *   TEST_LABEL:                            // Loop entry point
 *   aload iterator
 *   invokeinterface Iterator.hasNext()
 *   ifeq END_LABEL                         // Exit if no more elements
 *   aload iterator
 *   invokeinterface Iterator.next()
 *   invokestatic String.valueOf()          // Convert key to string
 *   astore key                             // Store key variable
 *   [body statements]
 *   goto TEST_LABEL                        // Jump back to test
 *   END_LABEL:                             // Break target
 * </pre>
 * <p>
 * Bytecode pattern for arrays (List):
 * <pre>
 *   aload arr                              // Load array
 *   invokeinterface List.size()            // Get size
 *   istore size                            // Store size
 *   iconst_0                               // i = 0
 *   istore counter                         // Store counter
 *   TEST_LABEL:                            // Loop entry point
 *   iload counter
 *   iload size
 *   if_icmpge END_LABEL                    // Exit if i >= size
 *   iload counter
 *   invokestatic String.valueOf(I)         // Convert index to string
 *   astore key                             // Store key variable
 *   [body statements]
 *   iinc counter, 1                        // i++
 *   goto TEST_LABEL                        // Jump back to test
 *   END_LABEL:                             // Break target
 * </pre>
 */
public final class ForInStatementProcessor extends BaseAstProcessor<Swc4jAstForInStmt> {
    private static final GenericTypeInfo.ElementType KEY_TYPE =
            new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null);

    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ForInStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForInStmt forInStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        List<String> labelNames = compiler.getMemory().getCompilationContext().popPendingLabelNames();
        // Determine iteration strategy based on compile-time type
        String type = compiler.getExpressionProcessor().generateValue(code, classWriter, forInStmt.getRight(), null);
        IterationUtils.IterationType iterationType = IterationUtils.getIterationType(compiler, type);
        // A for-in loop reads the keys, which only lists, maps and strings have
        if (iterationType != IterationUtils.IterationType.MAP && iterationType != IterationUtils.IterationType.STRING
                && !ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), forInStmt.getRight(),
                    "For-in loops require List, Map, or String type, but got: " + TypeConversionUtils.descriptorToTypeName(type));
        }
        if (iterationType == IterationUtils.IterationType.MAP) {
            generateKeyIteration(code, classWriter, forInStmt, labelNames, returnTypeInfo);
        } else {
            generateIndexIteration(code, classWriter, forInStmt, labelNames, returnTypeInfo, iterationType);
        }
    }

    /**
     * Iterate the indices of a list or a string. The keys of a for-in loop are strings.
     */
    private void generateIndexIteration(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForInStmt forInStmt,
            List<String> labelNames,
            ReturnTypeInfo returnTypeInfo,
            IterationUtils.IterationType iterationType) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        if (iterationType == IterationUtils.IterationType.STRING) {
            code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_LENGTH, ConstantJavaDescriptor.__I));
        } else {
            code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_LIST, ConstantJavaMethod.METHOD_SIZE, ConstantJavaDescriptor.__I), 1);
        }
        int sizeSlot = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        code.istore(sizeSlot);
        int counterSlot = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        code.iconst(0);
        code.istore(counterSlot);
        List<Integer> endBranches = new ArrayList<>();
        localVariableTable.enterScope();
        LoopUtils.generateLoop(
                compiler, code, classWriter, labelNames, forInStmt.getBody(), returnTypeInfo,
                () -> {
                    code.iload(counterSlot);
                    code.iload(sizeSlot);
                    endBranches.add(code.getCurrentOffset());
                    code.if_icmpge(0);
                    code.iload(counterSlot);
                    code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_VALUE_OF, ConstantJavaDescriptor.I__LJAVA_LANG_STRING));
                    LoopUtils.storeIterationValue(compiler, code, classWriter, forInStmt.getLeft(), KEY_TYPE);
                },
                () -> code.iinc(counterSlot, 1));
        localVariableTable.exitScope();
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateKeyIteration(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForInStmt forInStmt,
            List<String> labelNames,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, "keySet", ConstantJavaDescriptor.__LJAVA_UTIL_SET), 1);
        int iteratorSlot = IterationUtils.storeIterator(compiler, code, classWriter);
        List<Integer> endBranches = new ArrayList<>();
        localVariableTable.enterScope();
        LoopUtils.generateLoop(
                compiler, code, classWriter, labelNames, forInStmt.getBody(), returnTypeInfo,
                () -> {
                    endBranches.add(IterationUtils.loadNext(code, classWriter, iteratorSlot));
                    code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_VALUE_OF, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_STRING));
                    LoopUtils.storeIterationValue(compiler, code, classWriter, forInStmt.getLeft(), KEY_TYPE);
                },
                null);
        localVariableTable.exitScope();
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }
}
