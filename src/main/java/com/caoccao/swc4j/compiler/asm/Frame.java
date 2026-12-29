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

import java.util.ArrayList;
import java.util.List;

/**
 * The local variables and the operand stack at one instruction.
 * <p>
 * A long or a double is one entry of the stack, but two entries of the local variables, of which the
 * second one is unusable.
 */
final class Frame {
    private final List<VerificationType> locals;
    private final List<VerificationType> stack;
    /**
     * True for the final code, in which all instructions can be reached and have their operands.
     */
    private boolean isFinal;

    Frame() {
        this(new ArrayList<>(), new ArrayList<>());
    }

    private Frame(List<VerificationType> locals, List<VerificationType> stack) {
        this.locals = locals;
        this.stack = stack;
    }

    void addLocal(VerificationType type) {
        locals.add(type);
        if (type.isCategory2()) {
            locals.add(VerificationType.TOP);
        }
    }

    Frame copy() {
        Frame frame = new Frame(new ArrayList<>(locals), new ArrayList<>(stack));
        frame.isFinal = isFinal;
        return frame;
    }

    VerificationType getLocal(int index) {
        return index < locals.size() ? locals.get(index) : VerificationType.TOP;
    }

    List<VerificationType> getLocals() {
        return locals;
    }

    List<VerificationType> getStack() {
        return stack;
    }

    int getStackSlots() {
        int slots = 0;
        for (VerificationType type : stack) {
            slots += type.isCategory2() ? 2 : 1;
        }
        return slots;
    }

    /**
     * Turn every reference to an uninitialized object into a reference to the initialized object.
     *
     * @param uninitializedType the type of the uninitialized object
     */
    void initialize(VerificationType uninitializedType) {
        VerificationType initializedType = VerificationType.object(uninitializedType.getClassName());
        locals.replaceAll(type -> type.equals(uninitializedType) ? initializedType : type);
        stack.replaceAll(type -> type.equals(uninitializedType) ? initializedType : type);
    }

    /**
     * Get the value at the top of the stack.
     *
     * @param depth 0 for the top, 1 for the value below it
     * @return the type, or TOP if the stack is not that deep
     */
    VerificationType peek(int depth) {
        int index = stack.size() - 1 - depth;
        return index >= 0 ? stack.get(index) : VerificationType.TOP;
    }

    VerificationType pop() {
        if (stack.isEmpty()) {
            if (isFinal) {
                throw new IllegalStateException("An instruction needs a value, but the operand stack is empty");
            }
            return VerificationType.TOP;
        }
        return stack.remove(stack.size() - 1);
    }

    void pop(int count) {
        for (int i = 0; i < count; i++) {
            pop();
        }
    }

    void push(VerificationType type) {
        if (type != null) {
            stack.add(type);
        }
    }

    void setFinal() {
        isFinal = true;
    }

    void setLocal(int index, VerificationType type) {
        int lastIndex = type.isCategory2() ? index + 1 : index;
        while (locals.size() <= lastIndex) {
            locals.add(VerificationType.TOP);
        }
        if (index > 0 && locals.get(index - 1).isCategory2()) {
            // The second half of a long or a double is overwritten, so its first half is unusable, too
            locals.set(index - 1, VerificationType.TOP);
        }
        locals.set(index, type);
        if (type.isCategory2()) {
            locals.set(index + 1, VerificationType.TOP);
        }
    }
}
