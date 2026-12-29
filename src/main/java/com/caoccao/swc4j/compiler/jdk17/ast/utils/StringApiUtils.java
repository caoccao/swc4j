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

import com.caoccao.swc4j.ast.enums.Swc4jAstBinaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstBinExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.utils.RegexPatternUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.function.IntFunction;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Utility class for String operations matching JavaScript String API semantics.
 * <p>
 * This class provides helper methods for String operations where Java's
 * built-in String methods have different semantics than JavaScript, or
 * where no direct Java equivalent exists.
 */
public final class StringApiUtils {
    /**
     * Private constructor to prevent instantiation.
     */
    private StringApiUtils() {
    }

    /**
     * Append operand to string builder.
     *
     * @param sourceCode   the source code
     * @param code         the code
     * @param classWriter  the class writer
     * @param operand      the operand
     * @param operandType  the operand type
     * @param appendString the append string
     * @param appendInt    the append int
     * @param appendChar   the append char
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void appendOperandToStringBuilder(
            String sourceCode,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr operand,
            String operandType,
            int appendString,
            int appendInt,
            int appendChar) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        switch (operandType) {
            case ConstantJavaType.LJAVA_LANG_STRING -> code.invokevirtual(appendString);
            case ConstantJavaType.ABBR_INTEGER, ConstantJavaType.ABBR_BYTE, ConstantJavaType.ABBR_SHORT ->
                    code.invokevirtual(appendInt); // int, byte, short all use append(int)
            case ConstantJavaType.ABBR_CHARACTER -> code.invokevirtual(appendChar);
            case ConstantJavaType.ABBR_LONG -> {
                // long
                int appendLong = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, ConstantJavaDescriptor.J__LJAVA_LANG_STRINGBUILDER);
                code.invokevirtual(appendLong);
            }
            case ConstantJavaType.ABBR_FLOAT -> {
                // float
                int appendFloat = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, ConstantJavaDescriptor.F__LJAVA_LANG_STRINGBUILDER);
                code.invokevirtual(appendFloat);
            }
            case ConstantJavaType.ABBR_DOUBLE -> {
                // double
                int appendDouble = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, ConstantJavaDescriptor.D__LJAVA_LANG_STRINGBUILDER);
                code.invokevirtual(appendDouble);
            }
            case ConstantJavaType.ABBR_BOOLEAN -> {
                // boolean
                int appendBoolean = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, ConstantJavaDescriptor.Z__LJAVA_LANG_STRINGBUILDER);
                code.invokevirtual(appendBoolean);
            }
            default -> {
                // For any other object type, use append(Object)
                int appendObject = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, "(Ljava/lang/Object;)Ljava/lang/StringBuilder;");
                code.invokevirtual(appendObject);
            }
        }
    }

    /**
     * JavaScript-compatible charAt that returns a String (not char).
     * Returns empty string for out-of-bounds indices instead of throwing exception.
     *
     * @param str   the string
     * @param index the character index
     * @return 1-character string, or empty string if out of bounds
     */
    public static String charAt(String str, int index) {
        if (str == null || index < 0 || index >= str.length()) {
            return "";
        }
        return String.valueOf(str.charAt(index));
    }

    /**
     * JavaScript-compatible charCodeAt that returns Unicode code point.
     * Returns -1 for out-of-bounds indices (JavaScript returns NaN).
     *
     * @param str   the string
     * @param index the character index
     * @return Unicode code point, or -1 if out of bounds
     */
    public static int charCodeAt(String str, int index) {
        if (str == null || index < 0 || index >= str.length()) {
            return -1; // Represent NaN as -1
        }
        return str.charAt(index);
    }

    /**
     * Get the character that starts at an index, as the iteration of a string does.
     *
     * @param str   the string
     * @param index the index
     * @return one code unit, or two for a surrogate pair
     */
    public static String characterAt(String str, int index) {
        return str.substring(index, index + Character.charCount(str.codePointAt(index)));
    }

    /**
     * Gets the character of a string at an index.
     *
     * @param str   the string
     * @param index the index
     * @return the character, or null if there is none at the index
     */
    public static String characterAtOrNull(String str, int index) {
        return index >= 0 && index < str.length() ? String.valueOf(str.charAt(index)) : null;
    }

    /**
     * Collect operands.
     *
     * @param compiler     the compiler
     * @param expr         the expr
     * @param operands     the operands
     * @param operandTypes the operand types
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void collectOperands(
            ByteCodeCompiler compiler,
            ISwc4jAstExpr expr,
            List<ISwc4jAstExpr> operands,
            List<String> operandTypes) throws Swc4jByteCodeCompilerException {
        // If this expression is a binary Add that results in a String, collect its operands
        if (expr instanceof Swc4jAstBinExpr binExpr && binExpr.getOp() == Swc4jAstBinaryOp.Add) {
            String exprType = compiler.getTypeResolver().inferTypeFromExpr(expr);
            if (ConstantJavaType.LJAVA_LANG_STRING.equals(exprType)) {
                // This is a string concatenation - collect operands recursively
                collectOperands(compiler, binExpr.getLeft(), operands, operandTypes);
                collectOperands(compiler, binExpr.getRight(), operands, operandTypes);
                return;
            }
        }
        // Not a string concatenation - add this expression as an operand
        operands.add(expr);
        String operandType = compiler.getTypeResolver().inferTypeFromExpr(expr);
        // If type is null (e.g., for null literal), default to Object
        operandTypes.add(operandType != null ? operandType : ConstantJavaType.LJAVA_LANG_OBJECT);
    }

    private static Pattern compilePattern(String str, String pattern) {
        if (str == null || pattern == null) {
            return null;
        }
        try {
            return Pattern.compile(RegexPatternUtils.toJavaPattern(pattern, ""));
        } catch (IllegalArgumentException | StringIndexOutOfBoundsException e) {
            return null;
        }
    }

    /**
     * Convert the value on the stack to a string.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param type        the type of the value
     */
    public static void convertToString(CodeBuilder code, ClassWriter classWriter, String type) {
        String parameterType = switch (type) {
            case ConstantJavaType.ABBR_BYTE, ConstantJavaType.ABBR_SHORT -> ConstantJavaType.ABBR_INTEGER;
            case ConstantJavaType.ABBR_BOOLEAN, ConstantJavaType.ABBR_CHARACTER, ConstantJavaType.ABBR_INTEGER,
                    ConstantJavaType.ABBR_LONG, ConstantJavaType.ABBR_FLOAT, ConstantJavaType.ABBR_DOUBLE -> type;
            default -> ConstantJavaType.LJAVA_LANG_OBJECT;
        };
        code.invokestatic(classWriter.getConstantPool().addMethodRef(ConstantJavaType.JAVA_LANG_STRING,
                ConstantJavaMethod.METHOD_VALUE_OF, "(" + parameterType + ")" + ConstantJavaType.LJAVA_LANG_STRING));
    }

    /**
     * JavaScript's String.endsWith.
     *
     * @param str    the string
     * @param search the string to search for
     * @param end    the position after the part of the string to search in
     * @return true if the part ends with the search string
     */
    public static boolean endsWith(String str, String search, int end) {
        return str.startsWith(search, toPosition(end, str) - search.length());
    }

    private static String expandReplacement(String str, int index, String search, String replacement) {
        int dollar = replacement.indexOf('$');
        if (dollar < 0) {
            return replacement;
        }
        StringBuilder result = new StringBuilder();
        int start = 0;
        while (dollar >= 0 && dollar + 1 < replacement.length()) {
            String part = switch (replacement.charAt(dollar + 1)) {
                case '$' -> "$";
                case '&' -> search;
                case '`' -> str.substring(0, index);
                case '\'' -> str.substring(index + search.length());
                default -> null;
            };
            if (part == null) {
                dollar = replacement.indexOf('$', dollar + 1);
                continue;
            }
            result.append(replacement, start, dollar).append(part);
            start = dollar + 2;
            dollar = replacement.indexOf('$', start);
        }
        return result.append(replacement, start, replacement.length()).toString();
    }

    /**
     * Generate concat.
     *
     * @param sourceCode  the source code
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param left        the left
     * @param right       the right
     * @param leftType    the left type
     * @param rightType   the right type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateConcat(
            String sourceCode,
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr left,
            ISwc4jAstExpr right,
            String leftType,
            String rightType) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        // Use StringBuilder for string concatenation
        // new StringBuilder
        int stringBuilderClass = cp.addClass(ConstantJavaType.JAVA_LANG_STRINGBUILDER);
        int stringBuilderInit = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V);
        int appendString = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, "(Ljava/lang/String;)Ljava/lang/StringBuilder;");
        int appendInt = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, ConstantJavaDescriptor.I__LJAVA_LANG_STRINGBUILDER);
        int appendChar = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_APPEND, ConstantJavaDescriptor.C__LJAVA_LANG_STRINGBUILDER);
        int toString = cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRINGBUILDER, ConstantJavaMethod.METHOD_TO_STRING, ConstantJavaDescriptor.__LJAVA_LANG_STRING);

        code.newInstance(stringBuilderClass)
                .dup()
                .invokespecial(stringBuilderInit);

        // Flatten the operands - if left is also a string concatenation, collect all operands
        List<ISwc4jAstExpr> operands = new ArrayList<>();
        List<String> operandTypes = new ArrayList<>();

        // Collect operands from left side
        collectOperands(compiler, left, operands, operandTypes);

        // Add right operand
        operands.add(right);
        operandTypes.add(rightType);

        // Append all operands
        for (int i = 0; i < operands.size(); i++) {
            ISwc4jAstExpr operand = operands.get(i);
            compiler.getExpressionProcessor().generateValue(code, classWriter, operand, null);
            appendOperandToStringBuilder(sourceCode, code, classWriter, operand, operandTypes.get(i), appendString, appendInt, appendChar);
        }

        // Call toString()
        code.invokevirtual(toString);
    }

    private static ArrayList<String> getGroups(Matcher matcher) {
        ArrayList<String> groups = new ArrayList<>();
        for (int i = 0; i <= matcher.groupCount(); i++) {
            groups.add(matcher.group(i));
        }
        return groups;
    }

    private static String getPadding(int length, String padString) {
        String unit = padString == null ? " " : padString;
        // There is nothing to pad with if the string is empty
        return length <= 0 || unit.isEmpty() ? "" : unit.repeat(length / unit.length() + 1).substring(0, length);
    }

    /**
     * JavaScript's String.includes.
     *
     * @param str       the string
     * @param search    the string to search for
     * @param fromIndex the position to start at
     * @return true if the string has the search string at the position or after it
     */
    public static boolean includes(String str, String search, int fromIndex) {
        return str.indexOf(search, toPosition(fromIndex, str)) >= 0;
    }

    /**
     * JavaScript's String.indexOf.
     *
     * @param str       the string
     * @param search    the string to search for
     * @param fromIndex the position to start at
     * @return the first index at the position or after it, or -1
     */
    public static int indexOf(String str, String search, int fromIndex) {
        return str.indexOf(search, toPosition(fromIndex, str));
    }

    /**
     * Check if a character is white space or a line terminator of ECMAScript.
     */
    private static boolean isWhiteSpace(char character) {
        return character >= '\t' && character <= '\r' || character == '\uFEFF'
                || character == '\u2028' || character == '\u2029'
                || Character.getType(character) == Character.SPACE_SEPARATOR;
    }

    /**
     * JavaScript's String.lastIndexOf.
     *
     * @param str       the string
     * @param search    the string to search for
     * @param fromIndex the position to start at
     * @return the last index at the position or before it, or -1
     */
    public static int lastIndexOf(String str, String search, int fromIndex) {
        return str.lastIndexOf(search, toPosition(fromIndex, str));
    }

    /**
     * JavaScript's String.match.
     *
     * @param str      the source string
     * @param pattern  the pattern
     * @param isGlobal true if the pattern has the flag g
     * @return the match and its groups, with the flag g all matches without groups, null if there is no match
     */
    public static ArrayList<String> match(String str, Pattern pattern, boolean isGlobal) {
        Matcher matcher = pattern.matcher(str);
        if (!matcher.find()) {
            return null;
        }
        if (!isGlobal) {
            return getGroups(matcher);
        }
        ArrayList<String> result = new ArrayList<>();
        do {
            result.add(matcher.group());
        } while (matcher.find());
        return result;
    }

    /**
     * JavaScript's String.match with a string, which is compiled to a pattern.
     *
     * @param str     the source string
     * @param pattern the regular expression
     * @return the match and its groups, null if there is no match or if the expression is not valid
     */
    public static ArrayList<String> match(String str, String pattern) {
        Pattern compiledPattern = compilePattern(str, pattern);
        return compiledPattern == null ? null : match(str, compiledPattern, false);
    }

    /**
     * JavaScript's String.matchAll.
     *
     * @param str     the source string
     * @param pattern the pattern
     * @return the matches with their groups
     */
    public static ArrayList<ArrayList<String>> matchAll(String str, Pattern pattern) {
        ArrayList<ArrayList<String>> results = new ArrayList<>();
        Matcher matcher = pattern.matcher(str);
        while (matcher.find()) {
            results.add(getGroups(matcher));
        }
        return results;
    }

    /**
     * JavaScript's String.matchAll with a string, which is compiled to a pattern.
     *
     * @param str     the source string
     * @param pattern the regular expression
     * @return the matches with their groups, which are empty if the expression is not valid
     */
    public static ArrayList<ArrayList<String>> matchAll(String str, String pattern) {
        Pattern compiledPattern = compilePattern(str, pattern);
        return compiledPattern == null ? new ArrayList<>() : matchAll(str, compiledPattern);
    }

    /**
     * Pads the end of a string with another string to reach the target length.
     * JavaScript equivalent: str.padEnd(targetLength, padString)
     *
     * @param str          the source string
     * @param targetLength the length of the resulting string
     * @param padString    the string to pad with, null for a space
     * @return the padded string
     */
    public static String padEnd(String str, int targetLength, String padString) {
        return str + getPadding(targetLength - str.length(), padString);
    }

    /**
     * Pads the start of a string with another string to reach the target length.
     * JavaScript equivalent: str.padStart(targetLength, padString)
     *
     * @param str          the source string
     * @param targetLength the length of the resulting string
     * @param padString    the string to pad with, null for a space
     * @return the padded string
     */
    public static String padStart(String str, int targetLength, String padString) {
        return getPadding(targetLength - str.length(), padString) + str;
    }

    /**
     * Replace first occurrence only (JavaScript behavior).
     * Treats search string as literal, not regex.
     *
     * @param str         the string
     * @param search      the search string (literal)
     * @param replacement the replacement string
     * @return string with first occurrence replaced
     */
    public static String replace(String str, String search, String replacement) {
        if (str == null || search == null || replacement == null) {
            return str;
        }

        int index = str.indexOf(search);
        if (index == -1) {
            return str;
        }

        return str.substring(0, index) + expandReplacement(str, index, search, replacement)
                + str.substring(index + search.length());
    }

    /**
     * JavaScript's String.replace with a function.
     *
     * @param str      the source string
     * @param search   the string to replace
     * @param replacer returns the replacement of a match
     * @return the string with the first match replaced
     */
    public static String replace(String str, String search, StringReplacer replacer) {
        int index = str.indexOf(search);
        return index < 0 ? str : str.substring(0, index) + replacer.call(search, index, str)
                + str.substring(index + search.length());
    }

    /**
     * JavaScript's String.replaceAll with a string search value.
     *
     * @param str         the source string
     * @param search      the string to replace
     * @param replacement the replacement, in which $ patterns are expanded
     * @return the string with all matches replaced
     */
    public static String replaceAll(String str, String search, String replacement) {
        return replaceAll(str, search, index -> expandReplacement(str, index, search, replacement));
    }

    /**
     * JavaScript's String.replaceAll with a function.
     *
     * @param str      the source string
     * @param search   the string to replace
     * @param replacer returns the replacement of a match
     * @return the string with all matches replaced
     */
    public static String replaceAll(String str, String search, StringReplacer replacer) {
        return replaceAll(str, search, index -> String.valueOf(replacer.call(search, index, str)));
    }

    private static String replaceAll(String str, String search, IntFunction<String> replacement) {
        StringBuilder result = new StringBuilder();
        int start = 0;
        int index = str.indexOf(search);
        while (index >= 0) {
            result.append(str, start, index).append(replacement.apply(index));
            start = index + search.length();
            // An empty search string matches between all characters
            int nextIndex = Math.max(start, index + 1);
            index = nextIndex > str.length() ? -1 : str.indexOf(search, nextIndex);
        }
        return result.append(str, start, str.length()).toString();
    }

    /**
     * JavaScript's String.search.
     *
     * @param str     the source string
     * @param pattern the pattern
     * @return the index of the first match or -1
     */
    public static int search(String str, Pattern pattern) {
        Matcher matcher = pattern.matcher(str);
        return matcher.find() ? matcher.start() : -1;
    }

    /**
     * JavaScript's String.search with a string, which is compiled to a pattern.
     *
     * @param str     the source string
     * @param pattern the regular expression
     * @return the index of the first match or -1
     */
    public static int search(String str, String pattern) {
        Pattern compiledPattern = compilePattern(str, pattern);
        return compiledPattern == null ? -1 : search(str, compiledPattern);
    }

    /**
     * JavaScript-compatible slice with negative index support.
     *
     * @param str   the string
     * @param start start index (negative counts from end)
     * @return substring from start to end
     */
    public static String slice(String str, int start) {
        if (str == null) {
            return "";
        }
        return slice(str, start, str.length());
    }

    /**
     * JavaScript-compatible slice with negative index support.
     *
     * @param str   the string
     * @param start start index (negative counts from end)
     * @param end   end index (exclusive, negative counts from end)
     * @return substring
     */
    public static String slice(String str, int start, int end) {
        if (str == null) {
            return "";
        }

        int length = str.length();

        // Handle negative indices
        int actualStart = start < 0 ? Math.max(0, length + start) : Math.min(start, length);
        int actualEnd = end < 0 ? Math.max(0, length + end) : Math.min(end, length);

        // If start >= end, return empty string
        if (actualStart >= actualEnd) {
            return "";
        }

        return str.substring(actualStart, actualEnd);
    }

    /**
     * JavaScript's String.split.
     *
     * @param str       the string
     * @param separator the separator, null leaves the string in one part
     * @param limit     the maximum number of parts, a negative one is no limit
     * @return the parts
     */
    public static ArrayList<String> split(String str, String separator, int limit) {
        ArrayList<String> result = new ArrayList<>();
        if (str == null || limit == 0) {
            return result;
        }
        if (separator == null) {
            result.add(str);
        } else if (separator.isEmpty()) {
            for (int i = 0; i < str.length(); i++) {
                result.add(String.valueOf(str.charAt(i)));
            }
        } else {
            result.addAll(Arrays.asList(str.split(Pattern.quote(separator), -1)));
        }
        return limit > 0 && result.size() > limit ? new ArrayList<>(result.subList(0, limit)) : result;
    }

    /**
     * JavaScript's String.startsWith.
     *
     * @param str      the string
     * @param search   the string to search for
     * @param position the position to start at
     * @return true if the string has the search string at the position
     */
    public static boolean startsWith(String str, String search, int position) {
        return str.startsWith(search, toPosition(position, str));
    }

    /**
     * JavaScript-compatible substr that extracts substring from start with given length.
     * Note: This method is deprecated in JavaScript but still widely used.
     * - Negative start counts from end
     * - Negative length is treated as 0
     * - Length beyond string end is clamped
     *
     * @param str    the string
     * @param start  start index (negative counts from end)
     * @param length number of characters to extract
     * @return substring
     */
    public static String substr(String str, int start, int length) {
        if (str == null) {
            return "";
        }

        int strLength = str.length();

        // Handle negative start (count from end)
        int actualStart = start < 0 ? Math.max(0, strLength + start) : start;

        // If start is beyond string length, return empty string
        if (actualStart >= strLength) {
            return "";
        }

        // Negative or zero length returns empty string
        if (length <= 0) {
            return "";
        }

        // Calculate end position, handling potential overflow
        int end;
        if (length >= strLength - actualStart) {
            // Length is large enough to go to end of string (or would overflow)
            end = strLength;
        } else {
            end = actualStart + length;
        }

        return str.substring(actualStart, end);
    }

    /**
     * JavaScript-compatible substring from start to end of string.
     *
     * @param str   the string
     * @param start start index
     * @return substring from start to end
     */
    public static String substring(String str, int start) {
        if (str == null) {
            return "";
        }
        return substring(str, start, str.length());
    }

    /**
     * JavaScript-compatible substring that handles edge cases.
     * - Swaps start and end if start &gt; end
     * - Clamps negative values to 0
     * - Clamps values beyond length to length
     *
     * @param str   the string
     * @param start start index
     * @param end   end index (exclusive)
     * @return substring
     */
    public static String substring(String str, int start, int end) {
        if (str == null) {
            return "";
        }

        int length = str.length();

        // Clamp negative values to 0
        int actualStart = Math.max(0, start);
        int actualEnd = Math.max(0, end);

        // Clamp to length
        actualStart = Math.min(actualStart, length);
        actualEnd = Math.min(actualEnd, length);

        // Swap if start > end (JavaScript behavior)
        if (actualStart > actualEnd) {
            int temp = actualStart;
            actualStart = actualEnd;
            actualEnd = temp;
        }

        return str.substring(actualStart, actualEnd);
    }

    /**
     * Checks if a string contains a match.
     *
     * @param str     the source string
     * @param pattern the pattern
     * @return true if there is a match
     */
    public static boolean test(String str, Pattern pattern) {
        return pattern.matcher(str).find();
    }

    /**
     * Checks if a string contains a match of a string, which is compiled to a pattern.
     *
     * @param str     the source string
     * @param pattern the regular expression
     * @return true if there is a match
     */
    public static boolean test(String str, String pattern) {
        Pattern compiledPattern = compilePattern(str, pattern);
        return compiledPattern != null && test(str, compiledPattern);
    }

    private static int toPosition(int position, String str) {
        return Math.max(0, Math.min(position, str.length()));
    }

    /**
     * Removes the white space at the start and at the end of a string.
     *
     * @param str the source string
     * @return the string without surrounding white space
     */
    public static String trim(String str) {
        return trimEnd(trimStart(str));
    }

    /**
     * Removes the white space at the end of a string.
     *
     * @param str the source string
     * @return the string without white space at its end
     */
    public static String trimEnd(String str) {
        int end = str.length();
        while (end > 0 && isWhiteSpace(str.charAt(end - 1))) {
            end--;
        }
        return str.substring(0, end);
    }

    /**
     * Removes the white space at the start of a string.
     *
     * @param str the source string
     * @return the string without white space at its start
     */
    public static String trimStart(String str) {
        int start = 0;
        while (start < str.length() && isWhiteSpace(str.charAt(start))) {
            start++;
        }
        return str.substring(start);
    }
}
