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

import java.util.Map;
import java.util.function.IntFunction;

/**
 * Reads the instructions of a method: their sizes, where they continue, and what they do to the
 * local variables and to the operand stack.
 */
final class InstructionReader {
    static final int GOTO = 0xA7;
    static final int GOTO_W = 0xC8;
    private static final int[] NO_TARGETS = new int[0];
    private final ByteList code;
    private final ClassWriter.ConstantPool constantPool;
    /**
     * Offsets of branches that do not fit into the two bytes of the instruction, by the position of
     * these two bytes.
     */
    private final Map<Integer, Integer> farOffsets;

    InstructionReader(ByteList code, Map<Integer, Integer> farOffsets, ClassWriter.ConstantPool constantPool) {
        this.code = code;
        this.farOffsets = farOffsets;
        this.constantPool = constantPool;
    }

    private static void checkAssigned(Frame frame, int index) {
        if (frame.getLocal(index) == VerificationType.TOP) {
            throw new UnassignedVariableException(index);
        }
    }

    private static VerificationType getArithmeticType(int opcode) {
        if (opcode >= 0x78) {
            // Shifts and bitwise operations alternate between int and long
            return opcode % 2 == 0 ? VerificationType.INTEGER : VerificationType.LONG;
        }
        return switch (opcode % 4) {
            case 0 -> VerificationType.INTEGER;
            case 1 -> VerificationType.LONG;
            case 2 -> VerificationType.FLOAT;
            default -> VerificationType.DOUBLE;
        };
    }

    private static VerificationType getElementType(VerificationType arrayType, int opcode) {
        String arrayDescriptor = arrayType.getClassName();
        if (arrayDescriptor != null && arrayDescriptor.startsWith(ConstantJavaType.ARRAY_PREFIX)) {
            return VerificationType.fromDescriptor(arrayDescriptor.substring(1));
        }
        return switch (opcode) {
            case 0x2F -> VerificationType.LONG;
            case 0x30 -> VerificationType.FLOAT;
            case 0x31 -> VerificationType.DOUBLE;
            case 0x32 -> arrayType == VerificationType.NULL
                    ? VerificationType.NULL
                    : VerificationType.object(ConstantJavaType.JAVA_LANG_OBJECT);
            default -> VerificationType.INTEGER;
        };
    }

    private static String getPrimitiveArrayDescriptor(int elementTypeCode) {
        return ConstantJavaType.ARRAY_PREFIX + switch (elementTypeCode) {
            case 4 -> ConstantJavaType.ABBR_BOOLEAN;
            case 5 -> ConstantJavaType.ABBR_CHARACTER;
            case 6 -> ConstantJavaType.ABBR_FLOAT;
            case 7 -> ConstantJavaType.ABBR_DOUBLE;
            case 8 -> ConstantJavaType.ABBR_BYTE;
            case 9 -> ConstantJavaType.ABBR_SHORT;
            case 11 -> ConstantJavaType.ABBR_LONG;
            default -> ConstantJavaType.ABBR_INTEGER;
        };
    }

    /**
     * Get the offset of the operands of a switch, which are aligned to four bytes.
     *
     * @param pc the offset of the instruction
     * @return the offset of the default offset
     */
    static int getSwitchData(int pc) {
        return (pc + 4) & ~3;
    }

    static boolean isConditionalBranch(int opcode) {
        return opcode >= 0x99 && opcode <= 0xA6 || opcode == 0xC6 || opcode == 0xC7;
    }

    /**
     * Check if an instruction has a branch offset of two bytes.
     *
     * @param opcode the opcode
     * @return true for goto and for every conditional branch
     */
    static boolean isShortBranch(int opcode) {
        return opcode == GOTO || isConditionalBranch(opcode);
    }

    static boolean isSwitch(int opcode) {
        return opcode == 0xAA || opcode == 0xAB;
    }

    /**
     * Push the value of a local variable.
     *
     * @param localTypes the declared types while the code is generated, or null for the final code, in which each
     *                   variable needs a value before it is used
     */
    private static void load(Frame frame, int typeIndex, int index, IntFunction<String> localTypes) {
        VerificationType type = frame.getLocal(index);
        if (localTypes == null) {
            checkAssigned(frame, index);
        } else if (!type.isUninitialized()) {
            String declaredType = localTypes.apply(index);
            if (declaredType != null) {
                frame.push(VerificationType.fromDescriptor(declaredType));
                return;
            }
        }
        frame.push(switch (typeIndex) {
            case 0 -> VerificationType.INTEGER;
            case 1 -> VerificationType.LONG;
            case 2 -> VerificationType.FLOAT;
            case 3 -> VerificationType.DOUBLE;
            default -> type;
        });
    }

    private static void replaceTop(Frame frame, VerificationType type) {
        frame.pop();
        frame.push(type);
    }

    /**
     * Check if the next instruction can be executed after this one.
     *
     * @param pc the offset of the instruction
     * @return false for goto, a switch, a return and a throw
     */
    boolean canFallThrough(int pc) {
        int opcode = code.getUnsigned(pc);
        return opcode != GOTO && opcode != GOTO_W && !isSwitch(opcode) && !(opcode >= 0xAC && opcode <= 0xB1) && opcode != 0xBF;
    }

    private void duplicate(Frame frame, int opcode) {
        // The operand is one value of category 2 or, for dup2*, two values of category 1
        VerificationType top = frame.pop();
        VerificationType second = opcode >= 0x5C && !top.isCategory2() ? frame.pop() : null;
        // The number of slots to skip below the operand
        int skippedSlots = (opcode - 0x59) % 3;
        VerificationType firstSkipped = skippedSlots > 0 ? frame.pop() : null;
        VerificationType secondSkipped = skippedSlots == 2 && !firstSkipped.isCategory2() ? frame.pop() : null;
        frame.push(second);
        frame.push(top);
        frame.push(secondSkipped);
        frame.push(firstSkipped);
        frame.push(second);
        frame.push(top);
    }

    /**
     * Apply an instruction to a frame.
     *
     * @param pc         the offset of the instruction
     * @param frame      the frame, which is changed
     * @param localTypes the declared types of the local variables, or null to follow the stores only
     */
    void execute(int pc, Frame frame, IntFunction<String> localTypes) {
        int opcode = code.getUnsigned(pc);
        switch (opcode) {
            case 0x01 -> frame.push(VerificationType.NULL);
            case 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x10, 0x11 -> frame.push(VerificationType.INTEGER);
            case 0x09, 0x0A -> frame.push(VerificationType.LONG);
            case 0x0B, 0x0C, 0x0D -> frame.push(VerificationType.FLOAT);
            case 0x0E, 0x0F -> frame.push(VerificationType.DOUBLE);
            case 0x12 -> frame.push(getConstantType(code.getUnsigned(pc + 1)));
            case 0x13, 0x14 -> frame.push(getConstantType(code.getUnsignedShort(pc + 1)));
            case 0x15, 0x16, 0x17, 0x18, 0x19 -> load(frame, opcode - 0x15, code.getUnsigned(pc + 1), localTypes);
            case 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35 -> {
                frame.pop();
                frame.push(getElementType(frame.pop(), opcode));
            }
            case 0x36, 0x37, 0x38, 0x39, 0x3A -> frame.setLocal(code.getUnsigned(pc + 1), frame.pop());
            case 0x4F, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56 -> frame.pop(3);
            case 0x57, 0xC2, 0xC3, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xAF, 0xB0, 0xBF, 0xB3,
                 0x99, 0x9A, 0x9B, 0x9C, 0x9D, 0x9E, 0xC6, 0xC7 -> frame.pop();
            case 0x58 -> {
                if (!frame.pop().isCategory2()) {
                    frame.pop();
                }
            }
            case 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E -> duplicate(frame, opcode);
            case 0x5F -> {
                VerificationType top = frame.pop();
                VerificationType second = frame.pop();
                frame.push(top);
                frame.push(second);
            }
            case 0x74, 0x75, 0x76, 0x77 -> {
                frame.pop();
                frame.push(getArithmeticType(opcode));
            }
            case 0x84 -> {
                if (localTypes == null) {
                    checkAssigned(frame, code.getUnsigned(pc + 1));
                }
            }
            case 0x00, 0xA7, 0xC8, 0xB1 -> {
                // Neither the types of the local variables nor the stack change
            }
            case 0x85, 0x8C, 0x8F -> replaceTop(frame, VerificationType.LONG);
            case 0x86, 0x89, 0x90 -> replaceTop(frame, VerificationType.FLOAT);
            case 0x87, 0x8A, 0x8D -> replaceTop(frame, VerificationType.DOUBLE);
            case 0x88, 0x8B, 0x8E -> replaceTop(frame, VerificationType.INTEGER);
            case 0x91 -> replaceTop(frame, VerificationType.fromDescriptor(ConstantJavaType.ABBR_BYTE));
            case 0x92 -> replaceTop(frame, VerificationType.fromDescriptor(ConstantJavaType.ABBR_CHARACTER));
            case 0x93 -> replaceTop(frame, VerificationType.fromDescriptor(ConstantJavaType.ABBR_SHORT));
            case 0x94, 0x95, 0x96, 0x97, 0x98 -> {
                frame.pop();
                replaceTop(frame, VerificationType.INTEGER);
            }
            case 0x9F, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xB5 -> frame.pop(2);
            case 0xB2 -> frame.push(getFieldType(pc));
            case 0xB4 -> replaceTop(frame, getFieldType(pc));
            case 0xB6, 0xB7, 0xB8, 0xB9 -> invoke(pc, frame, opcode);
            case 0xBB -> frame.push(VerificationType.uninitialized(getClassName(pc), pc));
            case 0xBC -> replaceTop(frame, VerificationType.object(getPrimitiveArrayDescriptor(code.getUnsigned(pc + 1))));
            case 0xBD -> {
                String elementName = getClassName(pc);
                replaceTop(frame, VerificationType.object(elementName.startsWith(ConstantJavaType.ARRAY_PREFIX)
                        ? ConstantJavaType.ARRAY_PREFIX + elementName
                        : ConstantJavaType.ARRAY_PREFIX + "L" + elementName + ";"));
            }
            case 0xBE, 0xC1 -> replaceTop(frame, VerificationType.INTEGER);
            case 0xC0 -> replaceTop(frame, VerificationType.object(getClassName(pc)));
            case 0xC4 -> {
                int wideOpcode = code.getUnsigned(pc + 1);
                int index = code.getUnsignedShort(pc + 2);
                if (wideOpcode >= 0x15 && wideOpcode <= 0x19) {
                    load(frame, wideOpcode - 0x15, index, localTypes);
                } else if (wideOpcode >= 0x36 && wideOpcode <= 0x3A) {
                    frame.setLocal(index, frame.pop());
                } else if (localTypes == null) {
                    checkAssigned(frame, index);
                }
            }
            default -> {
                if (opcode >= 0x1A && opcode <= 0x2D) {
                    load(frame, (opcode - 0x1A) / 4, (opcode - 0x1A) % 4, localTypes);
                } else if (opcode >= 0x3B && opcode <= 0x4E) {
                    frame.setLocal((opcode - 0x3B) % 4, frame.pop());
                } else if (opcode >= 0x60 && opcode <= 0x83) {
                    frame.pop(2);
                    frame.push(getArithmeticType(opcode));
                } else {
                    throw new IllegalStateException("Unsupported opcode 0x" + Integer.toHexString(opcode) + " at " + pc);
                }
            }
        }
    }

    private String getClassName(int pc) {
        return constantPool.getClassName(code.getUnsignedShort(pc + 1));
    }

    private VerificationType getConstantType(int index) {
        return switch (constantPool.getConstantType(index)) {
            case 'I' -> VerificationType.INTEGER;
            case 'F' -> VerificationType.FLOAT;
            case 'J' -> VerificationType.LONG;
            case 'D' -> VerificationType.DOUBLE;
            case 'S' -> VerificationType.object(ConstantJavaType.JAVA_LANG_STRING);
            default -> VerificationType.object(ConstantJavaType.JAVA_LANG_CLASS);
        };
    }

    private VerificationType getFieldType(int pc) {
        return VerificationType.fromDescriptor(constantPool.getFieldDescriptor(code.getUnsignedShort(pc + 1)));
    }

    /**
     * Get the size of an instruction.
     *
     * @param pc the offset of the instruction
     * @return the number of bytes, with the padding of a switch
     */
    int getSize(int pc) {
        int opcode = code.getUnsigned(pc);
        return switch (opcode) {
            case 0x10, 0x12, 0x15, 0x16, 0x17, 0x18, 0x19, 0x36, 0x37, 0x38, 0x39, 0x3A, 0xBC -> 2;
            case 0x11, 0x13, 0x14, 0x84, 0xA7, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xBB, 0xBD, 0xC0, 0xC1 -> 3;
            case 0xC5 -> 4;
            case 0xC8, 0xB9, 0xBA -> 5;
            case 0xC4 -> code.getUnsigned(pc + 1) == 0x84 ? 6 : 4;
            case 0xAA -> {
                int data = getSwitchData(pc);
                yield data + 12 + 4 * (code.getInt(data + 8) - code.getInt(data + 4) + 1) - pc;
            }
            case 0xAB -> {
                int data = getSwitchData(pc);
                yield data + 8 + 8 * code.getInt(data + 4) - pc;
            }
            default -> isConditionalBranch(opcode) ? 3 : 1;
        };
    }

    /**
     * Get the targets of a branch or a switch. The first target of a switch is the default target.
     *
     * @param pc the offset of the instruction
     * @return the offsets of the targets, or an empty array
     */
    int[] getTargets(int pc) {
        int opcode = code.getUnsigned(pc);
        if (isShortBranch(opcode)) {
            Integer farOffset = farOffsets.get(pc + 1);
            return new int[]{pc + (farOffset == null ? code.getShort(pc + 1) : farOffset)};
        }
        switch (opcode) {
            case GOTO_W -> {
                return new int[]{pc + code.getInt(pc + 1)};
            }
            case 0xAA -> {
                int data = getSwitchData(pc);
                int count = code.getInt(data + 8) - code.getInt(data + 4) + 1;
                int[] targets = new int[count + 1];
                targets[0] = pc + code.getInt(data);
                for (int i = 0; i < count; i++) {
                    targets[i + 1] = pc + code.getInt(data + 12 + 4 * i);
                }
                return targets;
            }
            case 0xAB -> {
                int data = getSwitchData(pc);
                int count = code.getInt(data + 4);
                int[] targets = new int[count + 1];
                targets[0] = pc + code.getInt(data);
                for (int i = 0; i < count; i++) {
                    targets[i + 1] = pc + code.getInt(data + 12 + 8 * i);
                }
                return targets;
            }
            default -> {
                return NO_TARGETS;
            }
        }
    }

    private void invoke(int pc, Frame frame, int opcode) {
        int methodIndex = code.getUnsignedShort(pc + 1);
        String descriptor = constantPool.getMethodDescriptor(methodIndex);
        frame.pop(ScoreUtils.parseParameterDescriptors(descriptor).size());
        if (opcode != 0xB8) {
            VerificationType receiverType = frame.pop();
            if (receiverType.isUninitialized()
                    && ConstantJavaMethod.METHOD_INIT.equals(constantPool.getMethodName(methodIndex))) {
                frame.initialize(receiverType);
            }
        }
        frame.push(VerificationType.fromDescriptor(descriptor.substring(descriptor.indexOf(')') + 1)));
    }
}
