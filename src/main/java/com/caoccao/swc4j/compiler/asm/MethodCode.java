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

package com.caoccao.swc4j.compiler.asm;

import java.util.List;

/**
 * The final code of a method with everything that depends on the offsets of its instructions.
 *
 * @param code           the bytecode
 * @param maxStack       the number of slots of the operand stack
 * @param maxLocals      the number of slots of the local variables
 * @param stackMapTable  the stack map frames
 * @param exceptionTable the exception handlers
 * @param lineNumbers    the line numbers
 * @param localVariables the names of the local variables and the instructions where they are valid
 */
public record MethodCode(
        byte[] code,
        int maxStack,
        int maxLocals,
        List<ClassWriter.StackMapEntry> stackMapTable,
        List<ClassWriter.ExceptionTableEntry> exceptionTable,
        List<ClassWriter.LineNumberEntry> lineNumbers,
        List<ClassWriter.LocalVariableEntry> localVariables) {
}
