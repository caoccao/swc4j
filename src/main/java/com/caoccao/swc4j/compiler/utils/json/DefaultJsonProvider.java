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

package com.caoccao.swc4j.compiler.utils.json;

import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArrayStaticApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.EnumValue;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.FunctionApiUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ObjectApiUtils;

import java.lang.reflect.Array;
import java.math.BigDecimal;
import java.math.BigInteger;
import java.util.*;
import java.util.function.BiFunction;

/**
 * Default hand-rolled JSON provider implementation.
 * Serializes and parses JSON without external library dependencies.
 */
public final class DefaultJsonProvider implements JsonProvider {
    /**
     * Singleton instance.
     */
    public static final DefaultJsonProvider INSTANCE = new DefaultJsonProvider();

    private static final int MAX_DEPTH = 512;
    private static final String METHOD_TO_JSON = "toJSON";

    private DefaultJsonProvider() {
    }

    private static char expect(String json, int[] pos, char expected) {
        if (pos[0] >= json.length() || json.charAt(pos[0]) != expected) {
            throw new RuntimeException("Expected '" + expected + "' at position " + pos[0]);
        }
        pos[0]++;
        return expected;
    }

    private static void expectLiteral(String json, int[] pos, String literal) {
        for (int i = 0; i < literal.length(); i++) {
            if (pos[0] >= json.length() || json.charAt(pos[0]) != literal.charAt(i)) {
                throw new RuntimeException("Unexpected token at position " + pos[0]);
            }
            pos[0]++;
        }
    }

    private static ArrayList<Object> parseArray(String json, int[] pos, int depth) {
        if (depth > MAX_DEPTH) {
            throw new RuntimeException("Maximum nesting depth exceeded");
        }
        expect(json, pos, '[');
        skipWhitespace(json, pos);
        ArrayList<Object> list = new ArrayList<>();
        if (pos[0] < json.length() && json.charAt(pos[0]) == ']') {
            pos[0]++;
            return list;
        }
        while (true) {
            Object value = parseValue(json, pos, depth + 1);
            list.add(value);
            skipWhitespace(json, pos);
            if (pos[0] >= json.length()) {
                throw new RuntimeException("Unexpected end of JSON input");
            }
            char c = json.charAt(pos[0]);
            if (c == ']') {
                pos[0]++;
                return list;
            }
            if (c != ',') {
                throw new RuntimeException("Expected ',' or ']' at position " + pos[0]);
            }
            pos[0]++;
            skipWhitespace(json, pos);
            if (pos[0] < json.length() && json.charAt(pos[0]) == ']') {
                throw new RuntimeException("Trailing comma in array at position " + pos[0]);
            }
        }
    }

    private static Number parseNumber(String json, int[] pos) {
        int start = pos[0];
        boolean hasDecimal = false;
        boolean hasExponent = false;

        if (pos[0] < json.length() && json.charAt(pos[0]) == '-') {
            pos[0]++;
        }
        if (pos[0] >= json.length()) {
            throw new RuntimeException("Unexpected end of JSON input");
        }
        if (json.charAt(pos[0]) == '0') {
            pos[0]++;
            if (pos[0] < json.length()) {
                char next = json.charAt(pos[0]);
                if (next >= '0' && next <= '9') {
                    throw new RuntimeException("Leading zeros not allowed at position " + start);
                }
            }
        } else if (json.charAt(pos[0]) >= '1' && json.charAt(pos[0]) <= '9') {
            pos[0]++;
            while (pos[0] < json.length() && json.charAt(pos[0]) >= '0' && json.charAt(pos[0]) <= '9') {
                pos[0]++;
            }
        } else {
            throw new RuntimeException("Invalid number at position " + start);
        }

        if (pos[0] < json.length() && json.charAt(pos[0]) == '.') {
            hasDecimal = true;
            pos[0]++;
            if (pos[0] >= json.length() || json.charAt(pos[0]) < '0' || json.charAt(pos[0]) > '9') {
                throw new RuntimeException("Invalid number: missing fractional digits at position " + pos[0]);
            }
            while (pos[0] < json.length() && json.charAt(pos[0]) >= '0' && json.charAt(pos[0]) <= '9') {
                pos[0]++;
            }
        }

        if (pos[0] < json.length() && (json.charAt(pos[0]) == 'e' || json.charAt(pos[0]) == 'E')) {
            hasExponent = true;
            pos[0]++;
            if (pos[0] < json.length() && (json.charAt(pos[0]) == '+' || json.charAt(pos[0]) == '-')) {
                pos[0]++;
            }
            if (pos[0] >= json.length() || json.charAt(pos[0]) < '0' || json.charAt(pos[0]) > '9') {
                throw new RuntimeException("Invalid number: missing exponent digits at position " + pos[0]);
            }
            while (pos[0] < json.length() && json.charAt(pos[0]) >= '0' && json.charAt(pos[0]) <= '9') {
                pos[0]++;
            }
        }

        String numStr = json.substring(start, pos[0]);

        if (hasDecimal || hasExponent) {
            return Double.parseDouble(numStr);
        }

        // Handle -0 special case: must return Double(-0.0)
        if ("-0".equals(numStr)) {
            return -0.0;
        }

        try {
            int intVal = Integer.parseInt(numStr);
            return intVal;
        } catch (NumberFormatException e) {
            // falls through
        }
        try {
            long longVal = Long.parseLong(numStr);
            return longVal;
        } catch (NumberFormatException e) {
            // falls through
        }
        return Double.parseDouble(numStr);
    }

    private static LinkedHashMap<String, Object> parseObject(String json, int[] pos, int depth) {
        if (depth > MAX_DEPTH) {
            throw new RuntimeException("Maximum nesting depth exceeded");
        }
        expect(json, pos, '{');
        skipWhitespace(json, pos);
        LinkedHashMap<String, Object> map = new LinkedHashMap<>();
        if (pos[0] < json.length() && json.charAt(pos[0]) == '}') {
            pos[0]++;
            return map;
        }
        while (true) {
            skipWhitespace(json, pos);
            if (pos[0] >= json.length()) {
                throw new RuntimeException("Unexpected end of JSON input");
            }
            if (json.charAt(pos[0]) != '"') {
                throw new RuntimeException("Expected '\"' for object key at position " + pos[0]);
            }
            String key = parseString(json, pos);
            skipWhitespace(json, pos);
            expect(json, pos, ':');
            Object value = parseValue(json, pos, depth + 1);
            map.put(key, value);
            skipWhitespace(json, pos);
            if (pos[0] >= json.length()) {
                throw new RuntimeException("Unexpected end of JSON input");
            }
            char c = json.charAt(pos[0]);
            if (c == '}') {
                pos[0]++;
                return map;
            }
            if (c != ',') {
                throw new RuntimeException("Expected ',' or '}' at position " + pos[0]);
            }
            pos[0]++;
            skipWhitespace(json, pos);
            if (pos[0] < json.length() && json.charAt(pos[0]) == '}') {
                throw new RuntimeException("Trailing comma in object at position " + pos[0]);
            }
        }
    }

    private static String parseString(String json, int[] pos) {
        expect(json, pos, '"');
        StringBuilder sb = new StringBuilder();
        while (pos[0] < json.length()) {
            char c = json.charAt(pos[0]);
            if (c == '"') {
                pos[0]++;
                return sb.toString();
            }
            if (c < 0x20) {
                throw new RuntimeException("Unescaped control character at position " + pos[0]);
            }
            if (c == '\\') {
                pos[0]++;
                if (pos[0] >= json.length()) {
                    throw new RuntimeException("Unexpected end of JSON input");
                }
                char escaped = json.charAt(pos[0]);
                switch (escaped) {
                    case '"' -> sb.append('"');
                    case '\\' -> sb.append('\\');
                    case '/' -> sb.append('/');
                    case 'b' -> sb.append('\b');
                    case 'f' -> sb.append('\f');
                    case 'n' -> sb.append('\n');
                    case 'r' -> sb.append('\r');
                    case 't' -> sb.append('\t');
                    case 'u' -> {
                        pos[0]++;
                        if (pos[0] + 4 > json.length()) {
                            throw new RuntimeException("Incomplete unicode escape at position " + pos[0]);
                        }
                        String hex = json.substring(pos[0], pos[0] + 4);
                        try {
                            sb.append((char) Integer.parseInt(hex, 16));
                        } catch (NumberFormatException e) {
                            throw new RuntimeException("Invalid unicode escape at position " + pos[0]);
                        }
                        pos[0] += 3; // +1 will happen below
                    }
                    default ->
                            throw new RuntimeException("Invalid escape sequence '\\" + escaped + "' at position " + (pos[0] - 1));
                }
            } else {
                sb.append(c);
            }
            pos[0]++;
        }
        throw new RuntimeException("Unterminated string at position " + pos[0]);
    }

    private static Object parseValue(String json, int[] pos, int depth) {
        if (depth > MAX_DEPTH) {
            throw new RuntimeException("Maximum nesting depth exceeded");
        }
        skipWhitespace(json, pos);
        if (pos[0] >= json.length()) {
            throw new RuntimeException("Unexpected end of JSON input");
        }
        char c = json.charAt(pos[0]);
        return switch (c) {
            case '{' -> parseObject(json, pos, depth);
            case '[' -> parseArray(json, pos, depth);
            case '"' -> parseString(json, pos);
            case 't' -> {
                expectLiteral(json, pos, "true");
                yield Boolean.TRUE;
            }
            case 'f' -> {
                expectLiteral(json, pos, "false");
                yield Boolean.FALSE;
            }
            case 'n' -> {
                expectLiteral(json, pos, "null");
                yield null;
            }
            default -> {
                if (c == '-' || (c >= '0' && c <= '9')) {
                    yield parseNumber(json, pos);
                }
                throw new RuntimeException("Unexpected character '" + c + "' at position " + pos[0]);
            }
        };
    }

    private static String resolveIndent(Object space) {
        if (space == null) {
            return null;
        }
        if (space instanceof Number number && !(space instanceof BigInteger)) {
            int count = Math.max(0, Math.min(10, (int) number.doubleValue()));
            if (count == 0) {
                return null;
            }
            return " ".repeat(count);
        }
        if (space instanceof String str) {
            if (str.isEmpty()) {
                return null;
            }
            return str.length() > 10 ? str.substring(0, 10) : str;
        }
        return null;
    }

    /**
     * Get the names of the only members that the text contains. A number is the name that it has as a key.
     */
    private static Set<String> resolveNames(Object replacer) {
        Object nameList = replacer != null && replacer.getClass().isArray()
                ? ArrayStaticApiUtils.ofArray(replacer) : replacer;
        if (!(nameList instanceof List<?> list)) {
            return null;
        }
        Set<String> names = new LinkedHashSet<>();
        for (Object item : list) {
            if (item instanceof String || item instanceof Number && !(item instanceof BigInteger) || item instanceof Character
                    || item instanceof EnumValue) {
                names.add(ObjectApiUtils.toText(item));
            }
        }
        return names;
    }

    private static void skipWhitespace(String json, int[] pos) {
        while (pos[0] < json.length()) {
            char c = json.charAt(pos[0]);
            if (c != ' ' && c != '\t' && c != '\r' && c != '\n') {
                break;
            }
            pos[0]++;
        }
    }

    private static void writeString(StringBuilder sb, String str) {
        sb.append('"');
        for (int i = 0; i < str.length(); i++) {
            char c = str.charAt(i);
            switch (c) {
                case '"' -> sb.append("\\\"");
                case '\\' -> sb.append("\\\\");
                case '\n' -> sb.append("\\n");
                case '\r' -> sb.append("\\r");
                case '\t' -> sb.append("\\t");
                case '\b' -> sb.append("\\b");
                case '\f' -> sb.append("\\f");
                default -> {
                    boolean isPair = Character.isHighSurrogate(c) && i + 1 < str.length()
                            && Character.isLowSurrogate(str.charAt(i + 1));
                    if (isPair) {
                        sb.append(c).append(str.charAt(++i));
                    } else if (c < 0x20 || Character.isSurrogate(c)) {
                        // A surrogate that is not part of a pair cannot be encoded
                        sb.append("\\u");
                        sb.append(String.format("%04x", (int) c));
                    } else {
                        sb.append(c);
                    }
                }
            }
        }
        sb.append('"');
    }

    @Override
    public Object parse(String json) {
        if (json == null || json.isEmpty()) {
            throw new RuntimeException("Unexpected end of JSON input");
        }
        int[] pos = {0};
        Object result = parseValue(json, pos, 0);
        skipWhitespace(json, pos);
        if (pos[0] < json.length()) {
            throw new RuntimeException("Unexpected token at position " + pos[0]);
        }
        return result;
    }

    @Override
    public String stringify(Object value) {
        return stringify(value, null, null);
    }

    @SuppressWarnings("unchecked")
    @Override
    public String stringify(Object value, Object replacer, Object space) {
        replacer = ObjectApiUtils.unwrap(replacer);
        Writer writer = new Writer(resolveIndent(ObjectApiUtils.toValue(space)),
                replacer instanceof BiFunction<?, ?, ?> ? (BiFunction<String, Object, Object>) replacer : null,
                replacer instanceof BiFunction<?, ?, ?> ? null : resolveNames(replacer));
        Object result = writer.transform("", value);
        if (result == JsonUtils.UNDEFINED || FunctionApiUtils.isFunction(result)) {
            return "undefined";
        }
        writer.writeValue(result, "", 0);
        return writer.text.toString();
    }

    /**
     * Writes a value. Each member is read, transformed and written before the next one is read, because reading it can run
     * code of the program.
     */
    private static final class Writer {
        private final Set<Object> activeObjects = Collections.newSetFromMap(new IdentityHashMap<>());
        private final String indent;
        private final Set<String> names;
        private final BiFunction<String, Object, Object> replacer;
        private final StringBuilder text = new StringBuilder();

        /**
         * Instantiates a new writer.
         *
         * @param indent   the indentation of a level or null
         * @param replacer the function that replaces the values or null
         * @param names    the names of the only members that the text contains or null
         */
        private Writer(String indent, BiFunction<String, Object, Object> replacer, Set<String> names) {
            this.indent = indent;
            this.names = names;
            this.replacer = replacer;
        }

        /**
         * Get the names of the members of an object with the keys that the object uses for them.
         */
        private static Map<String, Object> getKeys(Object object) {
            Map<String, Object> keys = new LinkedHashMap<>();
            ObjectApiUtils.getKeys(object).forEach(name -> keys.put(name, name));
            if (object instanceof Map<?, ?> map) {
                map.keySet().forEach(key -> keys.put(ObjectApiUtils.toText(key), key));
            }
            return keys;
        }

        private static boolean isPrimitive(Object value) {
            return value == null || value instanceof String || value instanceof Number || value instanceof Boolean
                    || value instanceof Character;
        }

        private void enter(Object object, int depth) {
            if (depth > MAX_DEPTH) {
                throw new RuntimeException("Maximum nesting depth exceeded");
            }
            if (!activeObjects.add(object)) {
                throw new RuntimeException("Converting circular structure to JSON");
            }
        }

        /**
         * Get the value that the text contains for a member. The method toJSON() of the value goes first, and the replacer
         * gets its result.
         */
        private Object transform(String key, Object value) {
            Object result = ObjectApiUtils.unwrap(value);
            result = result instanceof EnumValue enumValue ? enumValue.getEnumValue() : result;
            if (!isPrimitive(result) && !result.getClass().isArray()
                    && !FunctionApiUtils.isFunction(result)) {
                Object method = result instanceof Collection<?> ? ObjectApiUtils.getCollectionMethod(result, METHOD_TO_JSON)
                        : ObjectApiUtils.getMember(result, METHOD_TO_JSON);
                if (FunctionApiUtils.isFunction(method)) {
                    result = FunctionApiUtils.call(method, new Object[]{key});
                }
            }
            result = replacer == null ? result : replacer.apply(key, result);
            result = ObjectApiUtils.unwrap(result);
            return result instanceof EnumValue enumValue ? enumValue.getEnumValue() : result;
        }

        private void writeArray(Object array, String currentIndent, int depth) {
            // The elements of other collections have no index
            Object list = array instanceof Collection<?> collection && !(array instanceof List<?>)
                    ? new ArrayList<>(collection) : array;
            int length = list instanceof List<?> elements ? elements.size() : Array.getLength(list);
            if (length == 0) {
                text.append("[]");
                return;
            }
            enter(array, depth);
            String childIndent = indent == null ? null : currentIndent + indent;
            text.append('[');
            for (int i = 0; i < length; i++) {
                text.append(i == 0 ? "" : ",");
                writeLineBreak(childIndent);
                Object value = transform(String.valueOf(i), ObjectApiUtils.getMember(list, i));
                writeValue(value == JsonUtils.UNDEFINED ? null : value, childIndent, depth + 1);
            }
            writeLineBreak(indent == null ? null : currentIndent);
            text.append(']');
            activeObjects.remove(array);
        }

        private void writeLineBreak(String lineIndent) {
            if (lineIndent != null) {
                text.append('\n').append(lineIndent);
            }
        }

        private void writeObject(Object object, String currentIndent, int depth) {
            enter(object, depth);
            String childIndent = indent == null ? null : currentIndent + indent;
            Map<String, Object> keys = getKeys(object);
            boolean isEmpty = true;
            text.append('{');
            for (String name : names == null ? keys.keySet() : names) {
                Object key = keys.getOrDefault(name, name);
                // A getter or a replacer can delete a member. A list of names can also contain an accessor.
                boolean present = names == null ? ObjectApiUtils.hasOwnMember(object, key) : ObjectApiUtils.hasMember(key, object);
                Object value = present ? transform(name, ObjectApiUtils.getMember(object, key))
                        : replacer == null ? JsonUtils.UNDEFINED : transform(name, null);
                if (!present && value == null) {
                    continue;
                }
                if (value == JsonUtils.UNDEFINED || FunctionApiUtils.isFunction(value)) {
                    continue;
                }
                text.append(isEmpty ? "" : ",");
                writeLineBreak(childIndent);
                writeString(text, name);
                text.append(indent == null ? ":" : ": ");
                writeValue(value, childIndent, depth + 1);
                isEmpty = false;
            }
            if (!isEmpty) {
                writeLineBreak(indent == null ? null : currentIndent);
            }
            text.append('}');
            activeObjects.remove(object);
        }

        private void writeValue(Object value, String currentIndent, int depth) {
            if (value instanceof String || value instanceof Character) {
                writeString(text, value.toString());
            } else if (value instanceof Number number) {
                text.append(Double.isFinite(number.doubleValue()) || number instanceof BigInteger
                        || number instanceof BigDecimal ? ObjectApiUtils.toText(number) : "null");
            } else if (isPrimitive(value)) {
                text.append(value);
            } else if (FunctionApiUtils.isFunction(value)) {
                text.append("null");
            } else if (value instanceof Collection<?> || value.getClass().isArray()) {
                writeArray(value, currentIndent, depth);
            } else {
                writeObject(value, currentIndent, depth);
            }
        }
    }
}
