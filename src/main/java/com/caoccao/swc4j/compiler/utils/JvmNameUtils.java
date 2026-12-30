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
     * The start of the name of the field that holds the getter of an object literal.
     */
    public static final String GETTER_PREFIX = "get ";
    /**
     * The start of the name of the field that holds the setter of an object literal.
     */
    public static final String SETTER_PREFIX = "set ";
    /**
     * The characters that a class file does not allow in the name of a method or a field, and the backslash.
     */
    private static final String FORBIDDEN_CHARACTERS = "/.;[<>\\";
    private static final String REPLACEMENT_CHARACTERS = "|,?{^_-";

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
     * Get the name of an accessor if another member has its usual name.
     *
     * @param name     the name of the property
     * @param isGetter true for the method that reads the property
     * @return the name in the class file
     */
    public static String getDistinctAccessorName(String name, boolean isGetter) {
        return (isGetter ? "get$" : "set$") + encode(name);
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
     * Get the name of the method that sets a property, e.g. {@code setName} for {@code name}.
     *
     * @param name the name of the property
     * @return the name in the class file
     */
    public static String getSetterName(String name) {
        return "set" + encode(StringUtils.capitalize(name));
    }
}
