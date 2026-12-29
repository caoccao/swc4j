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

import java.util.*;

/**
 * Translates regular expressions of JavaScript to regular expressions of {@link java.util.regex.Pattern}.
 * <p>
 * Both have the same basic syntax, but some constructs mean something else in Java or do not exist there, e.g.
 * {@code $} also matches before a line break at the end, and {@code [} in a class starts another class. Constructs
 * that only Java has, such as {@code (?>x)}, are not changed.
 */
public final class RegexPatternUtils {
    private static final String ANY_CHARACTER = "[\\s\\S]";
    private static final String LINE_TERMINATORS = "\\n\\r\\u2028\\u2029";
    private static final String NO_CHARACTER = "(?!)";
    private static final Map<String, String> UNICODE_CATEGORIES = new HashMap<>();
    /**
     * The white space and the line terminators of ECMAScript.
     */
    private static final String WHITE_SPACE = "\\t\\n\\x0B\\f\\r \\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000\\ufeff";

    static {
        String[] categories = {
                "Letter", "L", "Cased_Letter", "LC", "Uppercase_Letter", "Lu", "Lowercase_Letter", "Ll",
                "Titlecase_Letter", "Lt", "Modifier_Letter", "Lm", "Other_Letter", "Lo", "Mark", "M",
                "Combining_Mark", "M", "Nonspacing_Mark", "Mn", "Spacing_Mark", "Mc", "Enclosing_Mark", "Me",
                "Number", "N", "Decimal_Number", "Nd", "digit", "Nd", "Letter_Number", "Nl", "Other_Number", "No",
                "Punctuation", "P", "punct", "P", "Connector_Punctuation", "Pc", "Dash_Punctuation", "Pd",
                "Open_Punctuation", "Ps", "Close_Punctuation", "Pe", "Initial_Punctuation", "Pi",
                "Final_Punctuation", "Pf", "Other_Punctuation", "Po", "Symbol", "S", "Math_Symbol", "Sm",
                "Currency_Symbol", "Sc", "Modifier_Symbol", "Sk", "Other_Symbol", "So", "Separator", "Z",
                "Space_Separator", "Zs", "Line_Separator", "Zl", "Paragraph_Separator", "Zp", "Other", "C",
                "Control", "Cc", "cntrl", "Cc", "Format", "Cf", "Surrogate", "Cs", "Private_Use", "Co",
                "Unassigned", "Cn"
        };
        for (int i = 0; i < categories.length; i += 2) {
            UNICODE_CATEGORIES.put(categories[i], categories[i + 1]);
        }
    }

    private final Deque<Group> currentGroups = new ArrayDeque<>();
    private final boolean dotAll;
    private final Map<Integer, Group> groupsByStart = new HashMap<>();
    private final Map<String, String> javaGroupNames = new LinkedHashMap<>();
    private final boolean multiline;
    private final List<Group> numberedGroups = new ArrayList<>();
    private final StringBuilder output = new StringBuilder();
    private final String source;
    private final boolean unicode;
    private int position;

    private RegexPatternUtils(String source, String flags) {
        this.source = source;
        dotAll = flags.indexOf('s') >= 0;
        multiline = flags.indexOf('m') >= 0;
        unicode = flags.indexOf('u') >= 0 || flags.indexOf('v') >= 0;
        findGroups();
    }

    private static boolean isCharacterSet(String item) {
        return item.startsWith("[") || item.equals(WHITE_SPACE) || item.matches("(?s)\\\\[dDwWpP].*");
    }

    private static boolean isJavaGroupName(String name) {
        return name.matches("[a-zA-Z][a-zA-Z0-9]*");
    }

    private static String toHexEscape(int character) {
        return String.format("\\x{%X}", character);
    }

    /**
     * Translate a regular expression.
     *
     * @param source the expression between the slashes
     * @param flags  the flags of JavaScript
     * @return the expression for {@link java.util.regex.Pattern}
     * @throws IllegalArgumentException if Java cannot express a construct
     */
    public static String toJavaPattern(String source, String flags) {
        RegexPatternUtils regexPatternUtils = new RegexPatternUtils(source, flags);
        regexPatternUtils.translate();
        return regexPatternUtils.output.toString();
    }

    /**
     * Find the groups with their parents and quantifiers, because a back reference needs to know if its group takes
     * part in the match.
     */
    private void findGroups() {
        Group root = new Group(null, 0, 0);
        Deque<Group> groups = new ArrayDeque<>();
        groups.push(root);
        boolean inClass = false;
        for (int i = 0; i < source.length(); i++) {
            char character = source.charAt(i);
            if (character == '\\') {
                i++;
            } else if (inClass) {
                inClass = character != ']';
            } else if (character == '[') {
                // A bracket directly after the start does not end the class in Java, but it does in JavaScript
                inClass = true;
            } else if (character == '|') {
                groups.peek().alternatives.add(i);
            } else if (character == '(') {
                boolean isNamed = source.startsWith("(?<", i) && i + 3 < source.length()
                        && source.charAt(i + 3) != '=' && source.charAt(i + 3) != '!';
                boolean isCapturing = isNamed || !source.startsWith("(?", i);
                Group group = new Group(groups.peek(), i, isCapturing ? numberedGroups.size() + 1 : 0);
                group.isNegative = source.startsWith("(?!", i) || source.startsWith("(?<!", i);
                groupsByStart.put(i, group);
                groups.push(group);
                if (isCapturing) {
                    numberedGroups.add(group);
                }
                if (isNamed) {
                    int end = source.indexOf('>', i);
                    if (end > 0) {
                        group.name = source.substring(i + 3, end);
                        javaGroupNames.put(group.name, group.name);
                    }
                }
            } else if (character == ')' && groups.size() > 1) {
                Group group = groups.pop();
                group.end = i;
                char next = i + 1 < source.length() ? source.charAt(i + 1) : 0;
                group.isOptional = next == '?' || next == '*' || source.startsWith("{0", i + 1);
                group.isSingleOptional = next == '?';
            }
        }
        for (Map.Entry<String, String> entry : javaGroupNames.entrySet()) {
            if (!isJavaGroupName(entry.getKey())) {
                // Java allows letters and digits only
                StringBuilder javaName = new StringBuilder("g");
                entry.getKey().codePoints().forEach(codePoint -> javaName.append(
                        codePoint < 128 && Character.isLetterOrDigit(codePoint)
                                ? Character.toString(codePoint) : "Z" + Integer.toHexString(codePoint)));
                entry.setValue(javaName.toString());
            }
        }
    }

    private boolean isQuantifier(int index) {
        return source.substring(index).matches("(?s)\\{\\d+(,\\d*)?}.*");
    }

    private boolean isReferenced(Group group) {
        for (int i = group.end + 1; i < source.length() - 1; i++) {
            if (source.charAt(i) == '\\') {
                String rest = source.substring(i + 1);
                if (rest.matches("(?s)" + group.number + "(\\D.*)?")
                        || group.name != null && rest.startsWith("k<" + group.name + ">")) {
                    return true;
                }
                i++;
            }
        }
        return false;
    }

    /**
     * Read an escape sequence that stands for one character. The position is behind the backslash.
     *
     * @return the character in the syntax of Java, or null if it is no such sequence
     */
    private String readCharacterEscape(boolean inClass) {
        char character = source.charAt(position++);
        switch (character) {
            case 't', 'n', 'r', 'f' -> {
                return "\\" + character;
            }
            case 'v' -> {
                return "\\x0B";
            }
            case 'c' -> {
                if (position < source.length() && Character.toString(source.charAt(position)).matches("[a-zA-Z]")) {
                    return toHexEscape(source.charAt(position++) % 32);
                }
                return "\\\\c";
            }
            case 'x' -> {
                if (source.substring(position).matches("(?s)[0-9a-fA-F]{2}.*")) {
                    position += 2;
                    return "\\x" + source.substring(position - 2, position);
                }
                return "x";
            }
            case 'u' -> {
                if (source.substring(position).matches("(?s)[0-9a-fA-F]{4}.*")) {
                    position += 4;
                    return "\\u" + source.substring(position - 4, position);
                }
                if (unicode && source.substring(position).matches("(?s)\\{[0-9a-fA-F]+}.*")) {
                    int end = source.indexOf('}', position);
                    String digits = source.substring(position + 1, end);
                    position = end + 1;
                    return "\\x{" + digits + "}";
                }
                return "u";
            }
            default -> {
                if (character >= '0' && character <= '7') {
                    // The number of a character. A back reference is translated before.
                    int value = character - '0';
                    for (int i = 0; i < 2 && position < source.length() && source.charAt(position) >= '0'
                            && source.charAt(position) <= '7' && value * 8 + source.charAt(position) - '0' <= 255; i++) {
                        value = value * 8 + source.charAt(position++) - '0';
                    }
                    return toHexEscape(value);
                }
                if (character == '8' || character == '9') {
                    return String.valueOf(character);
                }
                if (inClass && character == 'b') {
                    return "\\x08";
                }
                // An escaped letter without a meaning is the letter itself, but Java gives some of them a meaning
                return Character.isLetter(character) ? String.valueOf(character) : "\\" + character;
            }
        }
    }

    /**
     * Read the property of \p{...} or \P{...}. The position is behind the letter p.
     */
    private String readProperty(char escape) {
        int end = source.startsWith("{", position) ? source.indexOf('}', position) : -1;
        if (end < 0) {
            return String.valueOf(escape);
        }
        String property = source.substring(position + 1, end);
        position = end + 1;
        if ("Any".equals(property)) {
            return escape == 'p' ? ANY_CHARACTER : NO_CHARACTER;
        }
        int equalSign = property.indexOf('=');
        if (equalSign > 0) {
            String name = property.substring(0, equalSign);
            String value = property.substring(equalSign + 1);
            property = name.equals("General_Category") || name.equals("gc")
                    ? UNICODE_CATEGORIES.getOrDefault(value, value) : "Is" + value;
        } else if (UNICODE_CATEGORIES.containsKey(property)) {
            property = UNICODE_CATEGORIES.get(property);
        } else if (property.length() > 2 && !property.startsWith("Is") && !property.startsWith("In")
                && !property.startsWith("java") && !property.equals("ASCII")) {
            property = "Is" + property;
        }
        return "\\" + escape + "{" + property + "}";
    }

    private void translate() {
        currentGroups.push(new Group(null, 0, 0));
        while (position < source.length()) {
            char character = source.charAt(position++);
            switch (character) {
                case '\\' -> translateEscape();
                case '[' -> translateClass();
                case '(' -> translateGroupStart();
                case ')' -> translateGroupEnd();
                case '^' -> output.append(multiline ? "(?<![^" + LINE_TERMINATORS + "])" : "^");
                case '$' -> output.append(multiline ? "(?![^" + LINE_TERMINATORS + "])" : "\\z");
                case '.' -> output.append(dotAll ? "." : "[^" + LINE_TERMINATORS + "]");
                case '{' -> output.append(isQuantifier(position - 1) ? "{" : "\\{");
                case '}' -> {
                    int start = source.lastIndexOf('{', position - 1);
                    boolean isQuantifierEnd = start >= 0 && isQuantifier(start)
                            && source.indexOf('}', start) == position - 1;
                    output.append(isQuantifierEnd ? "}" : "\\}");
                }
                case ']' -> output.append("\\]");
                default -> output.append(character);
            }
        }
    }

    /**
     * Translate a back reference. A reference to a group that does not take part in the match matches the empty
     * string in JavaScript and nothing in Java.
     */
    private void translateBackReference(Group group, String reference) {
        if (group.contains(position)) {
            // The group is not complete yet
            output.append("(?:)");
            return;
        }
        for (Group current = group; !current.contains(position); current = current.parent) {
            Group parent = current.parent;
            int start = current.start;
            boolean isOtherAlternative = parent.contains(position)
                    ? parent.alternatives.stream().anyMatch(alternative -> alternative > start && alternative < position)
                    : !parent.alternatives.isEmpty();
            boolean isReplaceable = current == group && current.isSingleOptional;
            if (current.isNegative || isOtherAlternative || current.isOptional && !isReplaceable) {
                throw new IllegalArgumentException("The back reference " + reference
                        + " refers to a group that does not take part in every match, which Java cannot express");
            }
        }
        // A digit behind the reference must not become a part of it
        boolean isDigitNext = position < source.length() && Character.isDigit(source.charAt(position));
        output.append(isDigitNext ? "(?:" + reference + ")" : reference);
    }

    /**
     * Translate a character class. The position is behind the bracket.
     */
    private void translateClass() {
        boolean isNegated = source.startsWith("^", position);
        if (isNegated) {
            position++;
        }
        StringBuilder items = new StringBuilder();
        boolean hasNestedClass = false;
        while (position < source.length() && source.charAt(position) != ']') {
            String item = translateClassItem();
            hasNestedClass |= item.startsWith("[");
            items.append(item);
            if (source.startsWith("-", position) && position + 1 < source.length()
                    && source.charAt(position + 1) != ']') {
                position++;
                String end = translateClassItem();
                hasNestedClass |= end.startsWith("[");
                // A hyphen next to a set of characters is the character itself
                items.append(isCharacterSet(item) || isCharacterSet(end) ? "\\-" : "-").append(end);
            }
        }
        position++;
        if (items.isEmpty()) {
            output.append(isNegated ? ANY_CHARACTER : NO_CHARACTER);
        } else if (isNegated && hasNestedClass) {
            output.append("(?:(?![").append(items).append("])").append(ANY_CHARACTER).append(')');
        } else {
            output.append(isNegated ? "[^" : "[").append(items).append(']');
        }
    }

    private String translateClassItem() {
        char character = source.charAt(position++);
        if (character == '\\' && position < source.length()) {
            char escape = source.charAt(position);
            switch (escape) {
                case 'd', 'D', 'w', 'W' -> {
                    position++;
                    return "\\" + escape;
                }
                case 's' -> {
                    position++;
                    return WHITE_SPACE;
                }
                case 'S' -> {
                    position++;
                    return "[^" + WHITE_SPACE + "]";
                }
                case 'p', 'P' -> {
                    position++;
                    return readProperty(escape);
                }
                default -> {
                    return readCharacterEscape(true);
                }
            }
        }
        // Java has nested classes and intersections
        return character == '[' || character == '&' && source.startsWith("&", position)
                ? "\\" + character : String.valueOf(character);
    }

    /**
     * Translate an escape sequence outside of a class. The position is behind the backslash.
     */
    private void translateEscape() {
        if (position == source.length()) {
            output.append('\\');
            return;
        }
        char escape = source.charAt(position);
        switch (escape) {
            case 'd', 'D', 'w', 'W' -> {
                position++;
                output.append('\\').append(escape);
            }
            case 's' -> {
                position++;
                output.append('[').append(WHITE_SPACE).append(']');
            }
            case 'S' -> {
                position++;
                output.append("[^").append(WHITE_SPACE).append(']');
            }
            case 'b' -> {
                // Java includes letters and digits of other languages, depending on its version
                position++;
                output.append("(?:(?<=\\w)(?!\\w)|(?<!\\w)(?=\\w))");
            }
            case 'B' -> {
                position++;
                output.append("(?:(?<=\\w)(?=\\w)|(?<!\\w)(?!\\w))");
            }
            case 'p', 'P' -> {
                position++;
                output.append(readProperty(escape));
            }
            case 'k' -> {
                int end = source.startsWith("k<", position) ? source.indexOf('>', position) : -1;
                String name = end < 0 ? null : source.substring(position + 2, end);
                position++;
                if (name == null || !javaGroupNames.containsKey(name)) {
                    output.append('k');
                } else {
                    position = end + 1;
                    Group group = numberedGroups.stream().filter(
                            numberedGroup -> name.equals(numberedGroup.name)).findFirst().orElseThrow();
                    translateBackReference(group, "\\k<" + javaGroupNames.get(name) + ">");
                }
            }
            default -> {
                int end = position;
                while (end < source.length() && Character.isDigit(source.charAt(end))) {
                    end++;
                }
                String digits = escape == '0' ? "" : source.substring(position, Math.min(end, position + 4));
                int number = digits.isEmpty() ? 0 : Integer.parseInt(digits);
                if (number > 0 && number <= numberedGroups.size()) {
                    position += digits.length();
                    translateBackReference(numberedGroups.get(number - 1), "\\" + number);
                } else {
                    output.append(readCharacterEscape(false));
                }
            }
        }
    }

    private void translateGroupEnd() {
        Group group = currentGroups.size() > 1 ? currentGroups.pop() : null;
        if (group != null && group.isReplaced) {
            // The alternative without content replaces the quantifier
            boolean isLazy = source.startsWith("??", position);
            position += isLazy ? 2 : 1;
            output.append(isLazy ? ")" : "|)");
        } else {
            output.append(')');
        }
    }

    private void translateGroupStart() {
        Group group = groupsByStart.get(position - 1);
        currentGroups.push(group);
        output.append('(');
        if (group.name != null) {
            output.append("?<").append(javaGroupNames.get(group.name)).append('>');
            position = source.indexOf('>', position) + 1;
        } else if (source.startsWith("?", position)) {
            // The start of the other kinds of groups contains characters that have another meaning elsewhere
            int end = position + 1;
            if (source.startsWith("<", end)) {
                end++;
            }
            end = Math.min(end + 1, source.length());
            output.append(source, position, end);
            position = end;
        }
        group.isReplaced = group.number > 0 && group.isSingleOptional && isReferenced(group);
        if (group.isReplaced && source.startsWith("??", group.end + 1)) {
            output.append('|');
        }
    }

    private static final class Group {
        private final List<Integer> alternatives = new ArrayList<>();
        private final int number;
        private final Group parent;
        private final int start;
        private int end = -1;
        private boolean isNegative;
        private boolean isOptional;
        private boolean isReplaced;
        private boolean isSingleOptional;
        private String name;

        private Group(Group parent, int start, int number) {
            this.parent = parent;
            this.start = start;
            this.number = number;
        }

        private boolean contains(int position) {
            return parent == null || start < position && (end < 0 || position <= end);
        }
    }
}
