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
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;

import java.util.Objects;

/**
 * A type of the JVM verifier (JVM specification 4.10.1.2).
 * <p>
 * An object between its {@code new} instruction and the call to its constructor has a type of its
 * own, which is identified by the offset of the {@code new} instruction.
 */
final class VerificationType {
    static final int TAG_DOUBLE = 3;
    static final int TAG_FLOAT = 2;
    static final int TAG_INTEGER = 1;
    static final int TAG_LONG = 4;
    static final int TAG_NULL = 5;
    static final int TAG_OBJECT = 7;
    static final int TAG_TOP = 0;
    static final int TAG_UNINITIALIZED = 8;
    static final int TAG_UNINITIALIZED_THIS = 6;
    static final VerificationType DOUBLE = new VerificationType(TAG_DOUBLE, null, -1, 'D');
    static final VerificationType FLOAT = new VerificationType(TAG_FLOAT, null, -1, 'F');
    static final VerificationType INTEGER = new VerificationType(TAG_INTEGER, null, -1, 'I');
    static final VerificationType LONG = new VerificationType(TAG_LONG, null, -1, 'J');
    static final VerificationType NULL = new VerificationType(TAG_NULL, null, -1, 'N');
    static final VerificationType TOP = new VerificationType(TAG_TOP, null, -1, 'T');
    /**
     * The internal name of the class, or the descriptor of the array.
     */
    private final String className;
    /**
     * The primitive type, which is more precise than the tag: a boolean is an integer to the verifier.
     * It is not a part of the identity of the type.
     */
    private final char kind;
    /**
     * The offset of the new instruction of an uninitialized object.
     */
    private final int offset;
    private final int tag;

    private VerificationType(int tag, String className, int offset, char kind) {
        this.tag = tag;
        this.className = className;
        this.offset = offset;
        this.kind = kind;
    }

    /**
     * Create the type of a value from its descriptor.
     *
     * @param descriptor the descriptor
     * @return the type, or null for void
     */
    static VerificationType fromDescriptor(String descriptor) {
        char first = descriptor.charAt(0);
        return switch (first) {
            case ConstantJavaType.CHAR_BOOLEAN, ConstantJavaType.CHAR_BYTE, ConstantJavaType.CHAR_CHARACTER,
                 ConstantJavaType.CHAR_SHORT -> new VerificationType(TAG_INTEGER, null, -1, first);
            case ConstantJavaType.CHAR_INTEGER -> INTEGER;
            case ConstantJavaType.CHAR_LONG -> LONG;
            case ConstantJavaType.CHAR_FLOAT -> FLOAT;
            case ConstantJavaType.CHAR_DOUBLE -> DOUBLE;
            case ConstantJavaType.CHAR_ARRAY -> object(descriptor);
            case ConstantJavaType.CHAR_REFERENCE -> object(TypeConversionUtils.descriptorToInternalName(descriptor));
            default -> null;
        };
    }

    static VerificationType object(String className) {
        return new VerificationType(TAG_OBJECT, className, -1, 'L');
    }

    static VerificationType uninitialized(String className, int offset) {
        return new VerificationType(TAG_UNINITIALIZED, className, offset, 'U');
    }

    static VerificationType uninitializedThis(String className) {
        return new VerificationType(TAG_UNINITIALIZED_THIS, className, -1, 'U');
    }

    @Override
    public boolean equals(Object o) {
        return this == o || o instanceof VerificationType that
                && tag == that.tag && offset == that.offset && Objects.equals(className, that.className);
    }

    String getClassName() {
        return className;
    }

    int getOffset() {
        return offset;
    }

    int getTag() {
        return tag;
    }

    @Override
    public int hashCode() {
        return Objects.hash(tag, offset, className);
    }

    /**
     * Check if the value takes two slots.
     *
     * @return true for long and double
     */
    boolean isCategory2() {
        return tag == TAG_LONG || tag == TAG_DOUBLE;
    }

    boolean isReference() {
        return tag == TAG_OBJECT || tag == TAG_NULL;
    }

    boolean isUninitialized() {
        return tag == TAG_UNINITIALIZED || tag == TAG_UNINITIALIZED_THIS;
    }

    /**
     * Get the descriptor of the value.
     *
     * @return the descriptor, or null if the type is null or unusable
     */
    String toDescriptor() {
        return switch (tag) {
            case TAG_INTEGER, TAG_LONG, TAG_FLOAT, TAG_DOUBLE -> String.valueOf(kind);
            case TAG_OBJECT, TAG_UNINITIALIZED, TAG_UNINITIALIZED_THIS ->
                    className.startsWith(ConstantJavaType.ARRAY_PREFIX) ? className : "L" + className + ";";
            default -> null;
        };
    }

    @Override
    public String toString() {
        String descriptor = toDescriptor();
        if (descriptor == null) {
            return tag == TAG_NULL ? "null" : "top";
        }
        return isUninitialized() ? "uninitialized " + descriptor : descriptor;
    }
}
