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

import java.util.Arrays;

/**
 * A growing array of bytes.
 */
final class ByteList {
    private byte[] bytes;
    private int size;

    ByteList(int capacity) {
        bytes = new byte[capacity];
    }

    ByteList(byte[] bytes) {
        this.bytes = bytes;
        size = bytes.length;
    }

    void add(byte value) {
        if (size == bytes.length) {
            bytes = Arrays.copyOf(bytes, Math.max(64, size * 2));
        }
        bytes[size++] = value;
    }

    void addInt(int value) {
        addShort(value >> 16);
        addShort(value);
    }

    void addShort(int value) {
        add((byte) (value >> 8));
        add((byte) value);
    }

    byte get(int index) {
        if (index >= size) {
            throw new IndexOutOfBoundsException("Index " + index + " out of bounds for length " + size);
        }
        return bytes[index];
    }

    int getInt(int index) {
        return getShort(index) << 16 | getUnsignedShort(index + 2);
    }

    int getShort(int index) {
        return (short) getUnsignedShort(index);
    }

    int getUnsigned(int index) {
        return get(index) & 0xFF;
    }

    int getUnsignedShort(int index) {
        return getUnsigned(index) << 8 | getUnsigned(index + 1);
    }

    boolean isEmpty() {
        return size == 0;
    }

    void set(int index, byte value) {
        if (index >= size) {
            throw new IndexOutOfBoundsException("Index " + index + " out of bounds for length " + size);
        }
        bytes[index] = value;
    }

    int size() {
        return size;
    }

    byte[] toByteArray() {
        return Arrays.copyOf(bytes, size);
    }
}
