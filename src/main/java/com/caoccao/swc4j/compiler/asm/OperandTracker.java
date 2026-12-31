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

import com.caoccao.swc4j.compiler.constants.ConstantJavaType;

import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.IntFunction;

/**
 * Follows the instructions while they are emitted, so that a generator can ask what is on the operand
 * stack and if the next instruction can be reached.
 * <p>
 * The frame of a forward branch is kept until the branch gets its target.
 */
final class OperandTracker {
    /**
     * The frames of the branches without a target, by the offset of the branch.
     */
    private final Map<Integer, Frame> branchFrames = new HashMap<>();
    private final ByteList code;
    private final InstructionReader instructionReader;
    private final IntFunction<String> localTypes;
    /**
     * The frames of the targets that are not emitted yet, by the offset of the target.
     */
    private final Map<Integer, Frame> targetFrames = new HashMap<>();
    private Frame frame;
    private boolean isConstructor;
    private int position;
    private boolean reachable;

    OperandTracker(
            ByteList code,
            Map<Integer, Integer> farOffsets,
            ClassWriter.ConstantPool constantPool,
            IntFunction<String> localTypes) {
        this.code = code;
        this.localTypes = localTypes;
        instructionReader = new InstructionReader(code, farOffsets, constantPool);
        frame = new Frame();
        reachable = true;
    }

    private static VerificationType merge(VerificationType type1, VerificationType type2) {
        if (type1.equals(type2)) {
            String descriptor = type1.toDescriptor();
            return descriptor == null || descriptor.equals(type2.toDescriptor()) ? type1 : VerificationType.INTEGER;
        }
        if (type1 == VerificationType.NULL && type2.isReference()) {
            return type2;
        }
        if (type2 == VerificationType.NULL && type1.isReference()) {
            return type1;
        }
        return type1.isReference() && type2.isReference()
                ? VerificationType.object(ConstantJavaType.JAVA_LANG_OBJECT)
                : VerificationType.TOP;
    }

    /**
     * Continue with an exception on the stack.
     *
     * @param exceptionDescriptor the descriptor of the exception
     */
    void enterHandler(String exceptionDescriptor) {
        synchronize();
        reachable = true;
        frame.getStack().clear();
        frame.push(VerificationType.fromDescriptor(exceptionDescriptor));
    }

    List<VerificationType> getStack() {
        synchronize();
        return frame.getStack();
    }

    CodeBuilder.ThisState getThisState() {
        synchronize();
        int tag = isConstructor ? frame.getLocal(0).getTag() : VerificationType.TAG_OBJECT;
        return tag == VerificationType.TAG_UNINITIALIZED_THIS ? CodeBuilder.ThisState.UNINITIALIZED
                : tag == VerificationType.TAG_OBJECT ? CodeBuilder.ThisState.INITIALIZED : CodeBuilder.ThisState.UNKNOWN;
    }

    boolean isReachable() {
        synchronize();
        return reachable;
    }

    private void merge(Frame otherFrame) {
        if (!reachable) {
            frame = otherFrame.copy();
            reachable = true;
            return;
        }
        List<VerificationType> stack = frame.getStack();
        for (int i = 0; i < stack.size() && i < otherFrame.getStack().size(); i++) {
            stack.set(i, merge(stack.get(i), otherFrame.getStack().get(i)));
        }
        List<VerificationType> locals = frame.getLocals();
        for (int i = 0; i < locals.size(); i++) {
            locals.set(i, merge(locals.get(i), otherFrame.getLocal(i)));
        }
    }

    /**
     * A branch got a target.
     *
     * @param branchPc the offset of the branch or switch
     * @param targetPc the offset of the target
     */
    void setTarget(int branchPc, int targetPc) {
        synchronize();
        Frame branchFrame = branchFrames.get(branchPc);
        if (branchFrame == null) {
            return; // The branch cannot be reached
        }
        if (targetPc == position) {
            merge(branchFrame);
        } else if (targetPc > position) {
            targetFrames.putIfAbsent(targetPc, branchFrame);
        }
    }

    /**
     * Start a constructor, in which this is not initialized.
     */
    void setUninitializedThis(String className) {
        isConstructor = true;
        frame.setLocal(0, VerificationType.uninitializedThis(className));
    }

    private void synchronize() {
        while (position < code.size()) {
            int pc = position;
            instructionReader.execute(pc, frame, localTypes);
            int opcode = code.getUnsigned(pc);
            boolean isBranch = InstructionReader.isShortBranch(opcode)
                    || opcode == InstructionReader.GOTO_W || InstructionReader.isSwitch(opcode);
            if (isBranch && reachable) {
                branchFrames.put(pc, frame.copy());
                for (int target : instructionReader.getTargets(pc)) {
                    if (target > pc) {
                        targetFrames.putIfAbsent(target, branchFrames.get(pc));
                    }
                }
            }
            position += instructionReader.getSize(pc);
            if (!instructionReader.canFallThrough(pc)) {
                reachable = false;
                // Unreachable code starts with an empty stack
                frame.getStack().clear();
            }
            Frame targetFrame = targetFrames.remove(position);
            if (targetFrame != null) {
                merge(targetFrame);
            }
        }
    }
}
