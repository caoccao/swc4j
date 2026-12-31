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

package com.caoccao.swc4j.compiler.utils;

import com.caoccao.swc4j.utils.StringUtils;

/**
 * Converts the names of members to names that a class file can contain.
 */
public final class JvmNameUtils {
    /**
     * The characters that a class file does not allow in the name of a method or a field, and the backslash.
     */
    private static final String FORBIDDEN_CHARACTERS = "/.;[<>\\";
    private static final String REPLACEMENT_CHARACTERS = "|,?{^_-";
    /**
     * The start of the names of the methods that the runtime of the compiler calls. No member of the program has such a
     * name in the class file.
     */
    private static final String SUPPORT_PREFIX = "swc4j$";

    private JvmNameUtils() {
    }

    /**
     * Get the name in the source code from a name in a class file.
     *
     * @param name the encoded name
     * @return the name
     */
    public static String decode(String name) {
        if ("\\=".equals(name)) {
            return "";
        }
        if (name.startsWith("\\" + SUPPORT_PREFIX)) {
            return decode(name.substring(1));
        }
        StringBuilder decodedName = new StringBuilder(name.length());
        for (int i = 0; i < name.length(); i++) {
            int index = name.charAt(i) != '\\' || i + 1 == name.length()
                    ? -1 : REPLACEMENT_CHARACTERS.indexOf(name.charAt(i + 1));
            decodedName.append(index < 0 ? name.charAt(i) : FORBIDDEN_CHARACTERS.charAt(index));
            i += index < 0 ? 0 : 1;
        }
        return decodedName.toString();
    }

    /**
     * Encode the name of a method or a field. A class file does not allow {@code . ; [ / < >} there. A backslash
     * and another character replace them, so different names stay different.
     *
     * @param name the name in the source code
     * @return the name in the class file, which is the same for all identifiers
     */
    public static String encode(String name) {
        if (name.isEmpty()) {
            return "\\=";
        }
        StringBuilder encodedName = new StringBuilder(name.length());
        if (name.startsWith(SUPPORT_PREFIX)) {
            encodedName.append('\\');
        }
        for (int i = 0; i < name.length(); i++) {
            int index = FORBIDDEN_CHARACTERS.indexOf(name.charAt(i));
            if (index < 0) {
                encodedName.append(name.charAt(i));
            } else {
                encodedName.append('\\').append(REPLACEMENT_CHARACTERS.charAt(index));
            }
        }
        return encodedName.toString();
    }

    /**
     * Get the name of the field of an object literal that holds the function of an accessor.
     *
     * @param name     the name of the property
     * @param isGetter true for the getter
     * @return the name in the class file
     */
    public static String getAccessorFieldName(String name, boolean isGetter) {
        return getAccessorFieldPrefix(isGetter) + encode(name);
    }

    /**
     * Get the start of the names of the fields that hold the functions of accessors.
     *
     * @param isGetter true for the getters
     * @return the start of the names in the class file
     */
    public static String getAccessorFieldPrefix(boolean isGetter) {
        return getInternalName(isGetter ? "get " : "set ");
    }

    /**
     * Get the name of an accessor if another member has its usual name.
     *
     * @param name     the name of the property
     * @param isGetter true for the method that reads the property
     * @param count    the number of the characters that make the name different
     * @return the name in the class file
     */
    public static String getDistinctAccessorName(String name, boolean isGetter, int count) {
        return (isGetter ? "get" : "set") + "$".repeat(count) + encode(name);
    }

    /**
     * Get the name of the method that reads a property, e.g. {@code getName} for {@code name}.
     *
     * @param name      the name of the property
     * @param isBoolean true if the property is a boolean, which is read by a method {@code isName}
     * @return the name in the class file
     */
    public static String getGetterName(String name, boolean isBoolean) {
        if (isBoolean && (name.startsWith("is") || name.startsWith("has") || name.startsWith("can"))) {
            return encode(name);
        }
        return (isBoolean ? "is" : "get") + encode(StringUtils.capitalize(name));
    }

    /**
     * Get the name of a member that the compiler adds and that only the compiler uses. No member of the program and no
     * identifier of Java has such a name.
     *
     * @param name the name
     * @return the name in the class file
     */
    public static String getInternalName(String name) {
        return "\\" + name;
    }

    /** Reserved storage for an optional instance property sharing a name with a static field. */
    public static String getOptionalFieldName(String name) {
        return getInternalName("optional ") + (name.isEmpty() ? "" : encode(name));
    }

    /**
     * Get the name of the method that sets a property, e.g. {@code setName} for {@code name}.
     *
     * @param name the name of the property
     * @return the name in the class file
     */
    public static String getSetterName(String name) {
        return "set" + encode(StringUtils.capitalize(name));
    }
}
