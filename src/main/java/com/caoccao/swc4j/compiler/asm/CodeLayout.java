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

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.BitSet;
import java.util.Deque;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Decides which instructions of a method can be executed, and moves the instructions if some of them
 * cannot be executed or if a branch is too long for its instruction.
 */
final class CodeLayout {
    private final ByteList code;
    private final List<ClassWriter.ExceptionTableEntry> exceptionTable;
    private final InstructionReader instructionReader;
    /**
     * The offsets of the instructions that can be executed. The end of the code is one of the offsets if the
     * execution can run over it.
     */
    private final BitSet reachable;

    CodeLayout(
            ByteList code,
            Map<Integer, Integer> farOffsets,
            List<ClassWriter.ExceptionTableEntry> exceptionTable,
            ClassWriter.ConstantPool constantPool) {
        this.code = code;
        this.exceptionTable = exceptionTable;
        instructionReader = new InstructionReader(code, farOffsets, constantPool);
        reachable = findReachable();
    }

    private static int negateCondition(int opcode) {
        // The conditions come in pairs, which start with an odd opcode except for ifnull and ifnonnull
        return opcode >= 0xC6 ? opcode ^ 1 : ((opcode + 1) ^ 1) - 1;
    }

    private BitSet findReachable() {
        BitSet offsets = new BitSet(code.size() + 1);
        Deque<Integer> queue = new ArrayDeque<>();
        queue.add(0);
        List<ClassWriter.ExceptionTableEntry> unusedHandlers = new ArrayList<>(exceptionTable);
        while (true) {
            if (queue.isEmpty()) {
                // A handler can be executed if one of the instructions that it protects can be executed
                unusedHandlers.removeIf(entry -> {
                    int protectedPc = offsets.nextSetBit(entry.startPc());
                    boolean used = protectedPc >= 0 && protectedPc < entry.endPc();
                    if (used) {
                        queue.add(entry.handlerPc());
                    }
                    return used;
                });
                if (queue.isEmpty()) {
                    return offsets;
                }
            }
            int pc = queue.remove();
            while (!offsets.get(pc)) {
                offsets.set(pc);
                if (pc == code.size()) {
                    break;
                }
                for (int target : instructionReader.getTargets(pc)) {
                    queue.add(target);
                }
                if (!instructionReader.canFallThrough(pc)) {
                    break;
                }
                pc += instructionReader.getSize(pc);
            }
        }
    }

    private int getNewSize(int pc, int newPc, BitSet longBranches) {
        int opcode = code.getUnsigned(pc);
        if (InstructionReader.isSwitch(opcode)) {
            // The padding depends on the offset
            int data = InstructionReader.getSwitchData(pc);
            return instructionReader.getSize(pc) - (data - pc) + InstructionReader.getSwitchData(newPc) - newPc;
        }
        if (longBranches.get(pc)) {
            return opcode == InstructionReader.GOTO ? 5 : 8;
        }
        return instructionReader.getSize(pc);
    }

    /**
     * Check if the execution can run over the end of the code.
     *
     * @return true if a return is missing
     */
    boolean isEndReachable() {
        return reachable.get(code.size());
    }

    /**
     * Move the instructions if this is necessary.
     *
     * @param lineNumbers    the line numbers, or an empty list
     * @param localVariables the names of the local variables, or an empty list
     * @return the code, the exception table and the debug information with their final offsets
     */
    Result layOut(
            List<ClassWriter.LineNumberEntry> lineNumbers, List<ClassWriter.LocalVariableEntry> localVariables) {
        Map<Integer, Integer> newOffsets = new HashMap<>();
        BitSet longBranches = new BitSet();
        boolean changed;
        int size;
        do {
            size = 0;
            for (int pc = reachable.nextSetBit(0); pc >= 0 && pc < code.size(); pc = reachable.nextSetBit(pc + 1)) {
                newOffsets.put(pc, size);
                size += getNewSize(pc, size, longBranches);
            }
            changed = false;
            for (int pc = reachable.nextSetBit(0); pc >= 0 && pc < code.size(); pc = reachable.nextSetBit(pc + 1)) {
                if (InstructionReader.isShortBranch(code.getUnsigned(pc)) && !longBranches.get(pc)) {
                    int offset = newOffsets.get(instructionReader.getTargets(pc)[0]) - newOffsets.get(pc);
                    if (offset != (short) offset) {
                        longBranches.set(pc);
                        changed = true;
                    }
                }
            }
        } while (changed);
        if (size == code.size() && longBranches.isEmpty()) {
            return new Result(
                    code, List.copyOf(exceptionTable), List.copyOf(lineNumbers), List.copyOf(localVariables));
        }
        ByteList newCode = new ByteList(size);
        for (int pc = reachable.nextSetBit(0); pc >= 0 && pc < code.size(); pc = reachable.nextSetBit(pc + 1)) {
            write(newCode, pc, newOffsets, longBranches.get(pc));
        }
        List<ClassWriter.ExceptionTableEntry> newExceptionTable = new ArrayList<>();
        for (ClassWriter.ExceptionTableEntry entry : exceptionTable) {
            int newStartPc = toNewOffset(entry.startPc(), newOffsets, size);
            int newEndPc = toNewOffset(entry.endPc(), newOffsets, size);
            if (newStartPc < newEndPc) {
                newExceptionTable.add(new ClassWriter.ExceptionTableEntry(
                        newStartPc, newEndPc, newOffsets.get(entry.handlerPc()), entry.catchType()));
            }
        }
        List<ClassWriter.LineNumberEntry> newLineNumbers = new ArrayList<>();
        for (ClassWriter.LineNumberEntry entry : lineNumbers) {
            int newStartPc = toNewOffset(entry.startPc(), newOffsets, size);
            int lastIndex = newLineNumbers.size() - 1;
            if (lastIndex >= 0 && newLineNumbers.get(lastIndex).startPc() == newStartPc) {
                // The instructions of the line before this one are gone
                newLineNumbers.remove(lastIndex);
            }
            if (newStartPc < size) {
                newLineNumbers.add(new ClassWriter.LineNumberEntry(newStartPc, entry.lineNumber()));
            }
        }
        List<ClassWriter.LocalVariableEntry> newLocalVariables = new ArrayList<>();
        for (ClassWriter.LocalVariableEntry entry : localVariables) {
            int newStartPc = toNewOffset(entry.startPc(), newOffsets, size);
            int newEndPc = toNewOffset(entry.startPc() + entry.length(), newOffsets, size);
            if (newStartPc < newEndPc) {
                newLocalVariables.add(new ClassWriter.LocalVariableEntry(
                        newStartPc, newEndPc - newStartPc, entry.name(), entry.descriptor(), entry.index()));
            }
        }
        return new Result(newCode, newExceptionTable, newLineNumbers, newLocalVariables);
    }

    private int toNewOffset(int pc, Map<Integer, Integer> newOffsets, int newSize) {
        int nextPc = reachable.nextSetBit(pc);
        return nextPc < 0 || nextPc >= code.size() ? newSize : newOffsets.get(nextPc);
    }

    private void write(ByteList newCode, int pc, Map<Integer, Integer> newOffsets, boolean longBranch) {
        int opcode = code.getUnsigned(pc);
        int newPc = newCode.size();
        int[] targets = instructionReader.getTargets(pc);
        if (InstructionReader.isShortBranch(opcode)) {
            int newTarget = newOffsets.get(targets[0]);
            if (!longBranch) {
                newCode.add((byte) opcode);
                newCode.addShort(newTarget - newPc);
                return;
            }
            if (opcode != InstructionReader.GOTO) {
                // The opposite condition jumps over a wide goto
                newCode.add((byte) negateCondition(opcode));
                newCode.addShort(8);
            }
            int gotoPc = newCode.size();
            newCode.add((byte) InstructionReader.GOTO_W);
            newCode.addInt(newTarget - gotoPc);
        } else if (opcode == InstructionReader.GOTO_W) {
            newCode.add((byte) opcode);
            newCode.addInt(newOffsets.get(targets[0]) - newPc);
        } else if (InstructionReader.isSwitch(opcode)) {
            newCode.add((byte) opcode);
            while (newCode.size() % 4 != 0) {
                newCode.add((byte) 0);
            }
            int data = InstructionReader.getSwitchData(pc);
            newCode.addInt(newOffsets.get(targets[0]) - newPc);
            newCode.addInt(code.getInt(data + 4));
            if (opcode == 0xAA) {
                newCode.addInt(code.getInt(data + 8));
            }
            for (int i = 1; i < targets.length; i++) {
                if (opcode == 0xAB) {
                    newCode.addInt(code.getInt(data + 8 * i));
                }
                newCode.addInt(newOffsets.get(targets[i]) - newPc);
            }
        } else {
            for (int i = 0; i < instructionReader.getSize(pc); i++) {
                newCode.add(code.get(pc + i));
            }
        }
    }

    /**
     * The code after the layout.
     *
     * @param code           the bytecode, in which every branch fits its instruction
     * @param exceptionTable the exception handlers
     * @param lineNumbers    the line numbers
     * @param localVariables the names of the local variables
     */
    record Result(
            ByteList code,
            List<ClassWriter.ExceptionTableEntry> exceptionTable,
            List<ClassWriter.LineNumberEntry> lineNumbers,
            List<ClassWriter.LocalVariableEntry> localVariables) {
    }
}
