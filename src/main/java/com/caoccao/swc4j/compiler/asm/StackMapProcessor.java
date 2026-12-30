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

import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * Computes the stack map frames and the maximum stack size of a method by following its instructions
 * until the types at every branch target are settled.
 */
final class StackMapProcessor {
    private final ClassHierarchy classHierarchy;
    private final ByteList code;
    private final ClassWriter.ConstantPool constantPool;
    private final List<ClassWriter.ExceptionTableEntry> exceptionTable;
    /**
     * The frames at the branch targets and the exception handlers.
     */
    private final Map<Integer, Frame> frames = new TreeMap<>();
    private final InstructionReader instructionReader;
    private final Deque<Integer> queue = new ArrayDeque<>();
    private int maxLocals;
    private int maxStack;

    /**
     * Create a processor and compute the frames.
     *
     * @param code           the bytecode, in which every instruction can be executed
     * @param initialFrame   the frame at the first instruction
     * @param exceptionTable the exception handlers
     * @param constantPool   the constant pool
     * @param classHierarchy the class hierarchy
     */
    StackMapProcessor(
            ByteList code,
            Frame initialFrame,
            List<ClassWriter.ExceptionTableEntry> exceptionTable,
            ClassWriter.ConstantPool constantPool,
            ClassHierarchy classHierarchy) {
        this.code = code;
        this.exceptionTable = exceptionTable;
        this.constantPool = constantPool;
        this.classHierarchy = classHierarchy;
        instructionReader = new InstructionReader(code, Map.of(), constantPool);
        TreeSet<Integer> targets = new TreeSet<>();
        for (int pc = 0; pc < code.size(); pc += instructionReader.getSize(pc)) {
            for (int target : instructionReader.getTargets(pc)) {
                targets.add(target);
            }
        }
        for (ClassWriter.ExceptionTableEntry entry : exceptionTable) {
            targets.add(entry.handlerPc());
        }
        if (targets.contains(0)) {
            // A loop at the start jumps back to the first instruction, so its frame is merged with the initial one
            enter(0, initialFrame);
        } else {
            follow(0, initialFrame, targets);
        }
        while (!queue.isEmpty()) {
            int pc = queue.remove();
            follow(pc, frames.get(pc).copy(), targets);
        }
    }

    /**
     * Create the frame at the start of a method.
     *
     * @param isStatic   true if the method has no receiver
     * @param className  the internal name of the class
     * @param methodName the name of the method
     * @param descriptor the descriptor of the method
     * @return the frame
     */
    static Frame createInitialFrame(boolean isStatic, String className, String methodName, String descriptor) {
        Frame frame = new Frame();
        frame.setFinal();
        if (!isStatic) {
            frame.addLocal(ConstantJavaMethod.METHOD_INIT.equals(methodName)
                    ? VerificationType.uninitializedThis(className)
                    : VerificationType.object(className));
        }
        for (String parameterDescriptor : ScoreUtils.parseParameterDescriptors(descriptor)) {
            frame.addLocal(VerificationType.fromDescriptor(parameterDescriptor));
        }
        return frame;
    }

    private static List<VerificationType> toStackMapTypes(List<VerificationType> locals) {
        List<VerificationType> types = new ArrayList<>();
        for (int i = 0; i < locals.size(); i++) {
            types.add(locals.get(i));
            if (locals.get(i).isCategory2()) {
                // The second slot is implied
                i++;
            }
        }
        while (!types.isEmpty() && types.get(types.size() - 1) == VerificationType.TOP) {
            types.remove(types.size() - 1);
        }
        return types;
    }

    private void enter(int pc, Frame frame) {
        Frame existingFrame = frames.get(pc);
        if (existingFrame == null) {
            frames.put(pc, frame.copy());
            queue.add(pc);
        } else if (merge(pc, existingFrame, frame)) {
            queue.add(pc);
        }
    }

    private void follow(int pc, Frame frame, TreeSet<Integer> targets) {
        while (true) {
            maxLocals = Math.max(maxLocals, frame.getLocals().size());
            maxStack = Math.max(maxStack, frame.getStackSlots());
            for (ClassWriter.ExceptionTableEntry entry : exceptionTable) {
                if (pc >= entry.startPc() && pc < entry.endPc()) {
                    // An exception keeps the local variables and replaces the stack
                    Frame handlerFrame = frame.copy();
                    handlerFrame.getStack().clear();
                    handlerFrame.push(VerificationType.object(entry.catchType() == 0
                            ? ConstantJavaType.JAVA_LANG_THROWABLE
                            : constantPool.getClassName(entry.catchType())));
                    enter(entry.handlerPc(), handlerFrame);
                }
            }
            instructionReader.execute(pc, frame, null);
            maxLocals = Math.max(maxLocals, frame.getLocals().size());
            maxStack = Math.max(maxStack, frame.getStackSlots());
            for (int target : instructionReader.getTargets(pc)) {
                enter(target, frame);
            }
            if (!instructionReader.canFallThrough(pc)) {
                return;
            }
            pc += instructionReader.getSize(pc);
            if (targets.contains(pc)) {
                enter(pc, frame);
                return;
            }
        }
    }

    int getMaxLocals() {
        return maxLocals;
    }

    int getMaxStack() {
        return maxStack;
    }

    /**
     * Get the stack map table.
     *
     * @return one frame for each branch target and exception handler
     */
    List<ClassWriter.StackMapEntry> getStackMapTable() {
        List<ClassWriter.StackMapEntry> entries = new ArrayList<>();
        int previousOffset = -1;
        for (Map.Entry<Integer, Frame> entry : frames.entrySet()) {
            int offset = entry.getKey();
            entries.add(new ClassWriter.StackMapEntry(
                    offset - previousOffset - 1,
                    toStackMapTypes(entry.getValue().getLocals()),
                    entry.getValue().getStack()));
            previousOffset = offset;
        }
        return entries;
    }

    private boolean merge(int pc, Frame existingFrame, Frame frame) {
        List<VerificationType> stack = existingFrame.getStack();
        if (stack.size() != frame.getStack().size()) {
            throw new IllegalStateException("The operand stack has different heights at " + pc + ": "
                    + stack + " and " + frame.getStack());
        }
        boolean changed = false;
        for (int i = 0; i < stack.size(); i++) {
            VerificationType type = merge(stack.get(i), frame.getStack().get(i));
            if (type.getTag() == VerificationType.TAG_TOP) {
                throw new IllegalStateException("The operand stack has different types at " + pc + ": "
                        + stack + " and " + frame.getStack());
            }
            changed |= !type.equals(stack.set(i, type));
        }
        List<VerificationType> locals = existingFrame.getLocals();
        for (int i = 0; i < locals.size(); i++) {
            VerificationType type = merge(locals.get(i), frame.getLocal(i));
            changed |= !type.equals(locals.set(i, type));
        }
        return changed;
    }

    private VerificationType merge(VerificationType type1, VerificationType type2) {
        if (type1.equals(type2)) {
            return type1;
        }
        if (!type1.isReference() || !type2.isReference()) {
            return VerificationType.TOP;
        }
        if (type1.getTag() == VerificationType.TAG_NULL) {
            return type2;
        }
        if (type2.getTag() == VerificationType.TAG_NULL) {
            return type1;
        }
        return VerificationType.object(mergeClasses(type1.getClassName(), type2.getClassName()));
    }

    private String mergeClasses(String className1, String className2) {
        boolean isArray1 = className1.startsWith(ConstantJavaType.ARRAY_PREFIX);
        boolean isArray2 = className2.startsWith(ConstantJavaType.ARRAY_PREFIX);
        if (!isArray1 && !isArray2) {
            return classHierarchy.getCommonSuperClass(className1, className2);
        }
        if (isArray1 && isArray2) {
            VerificationType elementType1 = VerificationType.fromDescriptor(className1.substring(1));
            VerificationType elementType2 = VerificationType.fromDescriptor(className2.substring(1));
            if (elementType1.isReference() && elementType2.isReference()) {
                String elementClassName = mergeClasses(elementType1.getClassName(), elementType2.getClassName());
                return ConstantJavaType.ARRAY_PREFIX + VerificationType.object(elementClassName).toDescriptor();
            }
        }
        return ConstantJavaType.JAVA_LANG_OBJECT;
    }
}
