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
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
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

    /**
     * Generate bytecode for a for-in statement. The loop reads the names of the members that the object has when the loop
     * starts, so the body can add members. It skips the members that the body deletes.
     *
     * @param code           the code builder
     * @param classWriter    the class writer
     * @param forInStmt      the for-in statement AST node
     * @param returnTypeInfo return type information for the enclosing method
     * @throws Swc4jByteCodeCompilerException if code generation fails
     */
    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstForInStmt forInStmt,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        // The labels belong to this loop and not to a loop in the header
        List<String> labelNames = compiler.getMemory().getCompilationContext().popPendingLabelNames();
        String type = compiler.getTypeResolver().inferTypeFromExpr(forInStmt.getRight());
        if (type != null && (ConstantJavaType.ABBR_VOID.equals(type)
                || TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(type)))) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), forInStmt.getRight(),
                    "For-in loops require an object, but got: " + TypeConversionUtils.descriptorToTypeName(type));
        }
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, forInStmt.getRight(), ConstantJavaType.LJAVA_LANG_OBJECT);
        code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils",
                "getVisitedKeys", "(Ljava/lang/Object;)Ljava/lang/Iterable;"));
        LocalVariableTable localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        int iteratorSlot = IterationUtils.storeIterator(compiler, code, classWriter);
        List<Integer> endBranches = new ArrayList<>();
        localVariableTable.enterScope();
        LoopUtils.generateLoop(
                compiler, code, classWriter, labelNames, forInStmt.getBody(), null, returnTypeInfo,
                () -> {
                    endBranches.add(IterationUtils.loadNext(code, classWriter, iteratorSlot));
                    code.checkcast(cp.addClass(ConstantJavaType.JAVA_LANG_STRING));
                    LoopUtils.storeIterationValue(compiler, code, classWriter, forInStmt.getLeft(), KEY_TYPE);
                },
                null);
        localVariableTable.exitScope();
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

}
