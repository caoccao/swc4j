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

import com.caoccao.swc4j.ast.stmt.Swc4jAstForOfStmt;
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
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArrayStaticApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.IterationUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LoopUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generator for for-of loops.
 * <p>
 * For-of loops iterate over the VALUES of an iterable (array, string, set, map).
 * This is different from for-in which iterates over KEYS/INDICES.
 * <p>
 * Bytecode pattern for arrays (List):
 * <pre>
 *   aload arr                              // Load array
 *   invokeinterface List.iterator()        // Get iterator
 *   astore iterator                        // Store iterator
 *   TEST_LABEL:                            // Loop entry point
 *   aload iterator
 *   invokeinterface Iterator.hasNext()
 *   ifeq END_LABEL                         // Exit if no more elements
 *   aload iterator
 *   invokeinterface Iterator.next()
 *   astore value                           // Store value variable (actual element!)
 *   [body statements]
 *   goto TEST_LABEL                        // Jump back to test
 *   END_LABEL:                             // Break target
 * </pre>
 * <p>
 * Bytecode pattern for strings (String):
 * <pre>
 *   aload str                              // Load string
 *   invokevirtual String.length()          // Get length
 *   istore length                          // Store length
 *   iconst_0                               // i = 0
 *   istore counter                         // Store counter
 *   TEST_LABEL:                            // Loop entry point
 *   iload counter
 *   iload length
 *   if_icmpge END_LABEL                    // Exit if i >= length
 *   aload str
 *   iload counter
 *   invokevirtual String.charAt(I)C        // Get char at index
 *   invokestatic String.valueOf(C)         // Convert char to String
 *   astore value                           // Store character as String
 *   [body statements]
 *   iinc counter, 1                        // i++
 *   goto TEST_LABEL                        // Jump back to test
 *   END_LABEL:                             // Break target
 * </pre>
 * <p>
 * Bytecode pattern for maps (LinkedHashMap) with destructuring [key, value]:
 * <pre>
 *   aload map                              // Load map
 *   invokeinterface Map.entrySet()         // Get entry set
 *   invokeinterface Set.iterator()         // Get iterator
 *   astore iterator                        // Store iterator
 *   TEST_LABEL:                            // Loop entry point
 *   aload iterator
 *   invokeinterface Iterator.hasNext()
 *   ifeq END_LABEL                         // Exit if no more entries
 *   aload iterator
 *   invokeinterface Iterator.next()
 *   checkcast Map$Entry                    // Cast to Entry
 *   astore entry                           // Store entry
 *   aload entry
 *   invokeinterface Map$Entry.getKey()
 *   astore key                             // Store key variable
 *   aload entry
 *   invokeinterface Map$Entry.getValue()
 *   astore value                           // Store value variable
 *   [body statements]
 *   goto TEST_LABEL                        // Jump back to test
 *   END_LABEL:                             // Break target
 * </pre>
 */
public final class ForOfStatementProcessor extends BaseAstProcessor<Swc4jAstForOfStmt> {
    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ForOfStatementProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForOfStmt forOfStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        List<String> labelNames = compiler.getMemory().getCompilationContext().popPendingLabelNames();
        GenericTypeInfo.ElementType elementType = IterationUtils.getElementType(compiler, forOfStmt);
        String type = compiler.getExpressionProcessor().generateValue(code, classWriter, forOfStmt.getRight(), null);
        IterationUtils.IterationType iterationType = IterationUtils.getIterationType(compiler, type);
        if (iterationType == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), forOfStmt.getRight(),
                    "For-of loops require List, Set, Map, String, or Array type, but got: "
                            + TypeConversionUtils.descriptorToTypeName(type));
        }
        switch (iterationType) {
            case ERASED -> {
                // The value is checked at runtime
                code.invokestatic(classWriter.getConstantPool().addMethodRef(
                        ArrayStaticApiUtils.class.getName().replace('.', '/'),
                        "toIterable", "(Ljava/lang/Object;)Ljava/lang/Iterable;"));
                generateIteratorIteration(
                        code, classWriter, forOfStmt, labelNames, returnTypeInfo, iterationType, elementType);
            }
            case ITERABLE, MAP -> generateIteratorIteration(
                    code, classWriter, forOfStmt, labelNames, returnTypeInfo, iterationType, elementType);
            case STRING -> generateStringIteration(
                    code, classWriter, forOfStmt, labelNames, returnTypeInfo, elementType);
            case ARRAY -> generateArrayIteration(
                    code, classWriter, forOfStmt, labelNames, returnTypeInfo, type, elementType);
        }
    }

    private void generateArrayIteration(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForOfStmt forOfStmt,
            List<String> labelNames,
            ReturnTypeInfo returnTypeInfo,
            String arrayType,
            GenericTypeInfo.ElementType elementType) throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        int arraySlot = localVariableTable.allocateTemporary(arrayType);
        code.astore(arraySlot);
        int counterSlot = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        code.iconst(0);
        code.istore(counterSlot);
        List<Integer> endBranches = new ArrayList<>();
        localVariableTable.enterScope();
        LoopUtils.generateLoop(
                compiler, code, classWriter, labelNames, forOfStmt.getBody(), null, returnTypeInfo,
                () -> {
                    code.iload(counterSlot);
                    code.aload(arraySlot);
                    code.arraylength();
                    endBranches.add(code.getCurrentOffset());
                    code.if_icmpge(0);
                    code.aload(arraySlot);
                    code.iload(counterSlot);
                    CodeGeneratorUtils.loadArrayElement(code, elementType.type());
                    LoopUtils.storeIterationValue(compiler, code, classWriter, forOfStmt.getLeft(), elementType);
                },
                () -> code.iinc(counterSlot, 1));
        localVariableTable.exitScope();
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    private void generateIteratorIteration(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForOfStmt forOfStmt,
            List<String> labelNames,
            ReturnTypeInfo returnTypeInfo,
            IterationUtils.IterationType iterationType,
            GenericTypeInfo.ElementType elementType) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        boolean isMap = iterationType == IterationUtils.IterationType.MAP;
        if (isMap) {
            code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, "entrySet", ConstantJavaDescriptor.__LJAVA_UTIL_SET), 1);
        }
        int iteratorSlot = IterationUtils.storeIterator(compiler, code, classWriter);
        List<Integer> endBranches = new ArrayList<>();
        localVariableTable.enterScope();
        LoopUtils.generateLoop(
                compiler, code, classWriter, labelNames, forOfStmt.getBody(), null, returnTypeInfo,
                () -> {
                    endBranches.add(IterationUtils.loadNext(code, classWriter, iteratorSlot));
                    if (isMap) {
                        generateMapEntry(code, classWriter, forOfStmt);
                    } else {
                        ValueConversionUtils.convertElement(
                                compiler, code, classWriter, forOfStmt.getLeft(), elementType.type());
                    }
                    LoopUtils.storeIterationValue(compiler, code, classWriter, forOfStmt.getLeft(), elementType);
                },
                null);
        localVariableTable.exitScope();
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Turn the entry of a map on the stack into the pair that a pattern takes apart.
     */
    private void generateMapEntry(CodeBuilder code, ClassWriter classWriter, Swc4jAstForOfStmt forOfStmt)
            throws Swc4jByteCodeCompilerException {
        ValueConversionUtils.convert(compiler, code, classWriter, forOfStmt,
                ConstantJavaType.LJAVA_LANG_OBJECT, ConstantJavaType.LJAVA_UTIL_MAP_ENTRY);
        if (IterationUtils.isPattern(forOfStmt.getLeft())) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS,
                    "ofEntry", "(Ljava/util/Map$Entry;)Ljava/util/List;"));
        }
    }

    /**
     * Iterate the characters of a string, where a surrogate pair is one character.
     */
    private void generateStringIteration(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForOfStmt forOfStmt,
            List<String> labelNames,
            ReturnTypeInfo returnTypeInfo,
            GenericTypeInfo.ElementType elementType) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        int stringSlot = localVariableTable.allocateTemporary(ConstantJavaType.LJAVA_LANG_STRING);
        code.astore(stringSlot);
        int counterSlot = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        code.iconst(0);
        code.istore(counterSlot);
        List<Integer> endBranches = new ArrayList<>();
        localVariableTable.enterScope();
        LoopUtils.generateLoop(
                compiler, code, classWriter, labelNames, forOfStmt.getBody(), null, returnTypeInfo,
                () -> {
                    code.iload(counterSlot);
                    code.aload(stringSlot);
                    code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_LENGTH, ConstantJavaDescriptor.__I));
                    endBranches.add(code.getCurrentOffset());
                    code.if_icmpge(0);
                    code.aload(stringSlot);
                    code.iload(counterSlot);
                    code.invokestatic(cp.addMethodRef(
                            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_STRING_API_UTILS,
                            "characterAt", "(Ljava/lang/String;I)Ljava/lang/String;"));
                    // The next character starts after this one. A continue must not skip that.
                    code.dup();
                    code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING, ConstantJavaMethod.METHOD_LENGTH, ConstantJavaDescriptor.__I));
                    code.iload(counterSlot);
                    code.iadd();
                    code.istore(counterSlot);
                    LoopUtils.storeIterationValue(compiler, code, classWriter, forOfStmt.getLeft(), elementType);
                },
                null);
        localVariableTable.exitScope();
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }
}
