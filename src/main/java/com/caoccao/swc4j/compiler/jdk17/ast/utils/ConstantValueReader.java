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

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.math.BigDecimal;

/**
 * Reads the ConstantValue attribute of a Java field. Calling Field.get would initialize the class and
 * turn values computed at runtime into constants of the compiled program.
 */
final class ConstantValueReader {
    private ConstantValueReader() {
    }

    /**
     * Get the literal value of a static final field without executing the declaring class.
     *
     * @param field the field
     * @return the literal value, or null if no compile-time constant is available
     */
    static Object read(Field field) {
        Class<?> type = field.getType();
        if (!Modifier.isStatic(field.getModifiers()) || !Modifier.isFinal(field.getModifiers())
                || !type.isPrimitive() && type != String.class) {
            return null;
        }
        Class<?> owner = field.getDeclaringClass();
        InputStream stream = owner.getResourceAsStream("/" + owner.getName().replace('.', '/') + ".class");
        if (stream == null) {
            return null;
        }
        try (DataInputStream input = new DataInputStream(stream)) {
            if (input.readInt() != 0xCAFEBABE) {
                return null;
            }
            input.skipNBytes(4); // minor and major versions
            Object[] pool = readPool(input);
            input.skipNBytes(6); // access flags, this class and superclass
            input.skipNBytes(2L * input.readUnsignedShort()); // interfaces
            int fields = input.readUnsignedShort();
            for (int i = 0; i < fields; i++) {
                input.readUnsignedShort();
                boolean matches = field.getName().equals(pool[input.readUnsignedShort()]);
                input.readUnsignedShort();
                int attributes = input.readUnsignedShort();
                for (int j = 0; j < attributes; j++) {
                    Object name = pool[input.readUnsignedShort()];
                    long length = Integer.toUnsignedLong(input.readInt());
                    if (matches && "ConstantValue".equals(name) && length == 2) {
                        Object value = pool[input.readUnsignedShort()];
                        if (type == String.class) {
                            return pool[(int) value];
                        }
                        if (type == boolean.class) {
                            return (int) value != 0;
                        }
                        if (type == char.class) {
                            return Character.toString((char) (int) value);
                        }
                        return new BigDecimal(value.toString()).stripTrailingZeros();
                    }
                    input.skipNBytes(length);
                }
            }
        } catch (IOException | NumberFormatException ignored) {
            // The class file is unavailable or the value is a non-finite number.
        }
        return null;
    }

    /** Read literal entries and skip the other constant pool entries according to JVMS 4.4. */
    private static Object[] readPool(DataInputStream input) throws IOException {
        Object[] pool = new Object[input.readUnsignedShort()];
        for (int i = 1; i < pool.length; i++) {
            int tag = input.readUnsignedByte();
            switch (tag) {
                case 1 -> pool[i] = input.readUTF();
                case 3 -> pool[i] = input.readInt();
                case 4 -> pool[i] = input.readFloat();
                case 5 -> pool[i++] = input.readLong();
                case 6 -> pool[i++] = input.readDouble();
                case 8 -> pool[i] = input.readUnsignedShort();
                case 7, 16, 19, 20 -> input.skipNBytes(2);
                case 9, 10, 11, 12, 17, 18 -> input.skipNBytes(4);
                case 15 -> input.skipNBytes(3);
                default -> throw new IOException("Unknown constant pool tag " + tag);
            }
        }
        return pool;
    }
}
