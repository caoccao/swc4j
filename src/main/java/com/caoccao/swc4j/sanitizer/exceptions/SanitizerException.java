/*
 * Copyright (c) 2023-2025. caoccao.com Sam Cao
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

package com.caoccao.swc4j.sanitizer.exceptions;

import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.span.Swc4jSpan;
import com.caoccao.swc4j.utils.SimpleMap;
import com.caoccao.swc4j.utils.StringUtils;

import java.util.Map;
import java.util.Objects;

/**
 * The type Sanitizer exception.
 *
 * @since 0.7.0
 */
public final class SanitizerException extends Exception {
    private static final int MAX_SOURCE_LENGTH = 80;
    /**
     * The sanitizer error type.
     */
    private final SanitizerError error;
    /**
     * The error parameters.
     */
    private final Map<String, Object> parameters;
    /**
     * The original code string, including any leading byte order mark.
     */
    private String codeString;
    /**
     * The AST node that caused the error.
     */
    private ISwc4jAst node;

    private SanitizerException(SanitizerError error) {
        this(error, SimpleMap.of());
    }

    private SanitizerException(SanitizerError error, Map<String, Object> parameters) {
        super(Objects.requireNonNull(error).getMessage(Objects.requireNonNull(parameters)));
        codeString = null;
        node = null;
        this.error = error;
        this.parameters = parameters;
    }

    private SanitizerException(SanitizerError error, Map<String, Object> parameters, Throwable cause) {
        super(Objects.requireNonNull(error).getMessage(Objects.requireNonNull(parameters)), cause);
        codeString = null;
        node = null;
        this.error = error;
        this.parameters = parameters;
    }

    /**
     * Empty code string sanitizer exception.
     *
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException emptyCodeString() {
        return new SanitizerException(SanitizerError.EmptyCodeString);
    }

    /**
     * Function not found sanitizer exception.
     *
     * @param name the name
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException functionNotFound(String name) {
        return new SanitizerException(
                SanitizerError.FunctionNotFound,
                SimpleMap.of("name", name));
    }

    /**
     * Identifier not allowed sanitizer exception.
     *
     * @param identifier the identifier
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException identifierNotAllowed(String identifier) {
        return new SanitizerException(
                SanitizerError.IdentifierNotAllowed,
                SimpleMap.of("identifier", identifier));
    }

    /**
     * Invalid node sanitizer exception.
     *
     * @param nodeName     the node name
     * @param expectedNode the expected node
     * @param actualNode   the actual node
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException invalidNode(String nodeName, String expectedNode, String actualNode) {
        return new SanitizerException(
                SanitizerError.InvalidNode,
                SimpleMap.of("nodeName", nodeName,
                        "actualNode", actualNode,
                        "expectedNode", expectedNode));
    }

    /**
     * Keyword not allowed sanitizer exception.
     *
     * @param keyword the keyword
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException keywordNotAllowed(String keyword) {
        return new SanitizerException(
                SanitizerError.KeywordNotAllowed,
                SimpleMap.of("keyword", keyword));
    }

    /**
     * Node count mismatch sanitizer exception.
     *
     * @param expectedCount the expected count
     * @param actualCount   the actual count
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException nodeCountMismatch(int expectedCount, int actualCount) {
        return new SanitizerException(
                SanitizerError.NodeCountMismatch,
                SimpleMap.of("actualCount", actualCount, "expectedCount", expectedCount));
    }

    /**
     * Node count too large sanitizer exception.
     *
     * @param maxCount    the max count
     * @param actualCount the actual count
     * @return the sanitizer exception
     */
    public static SanitizerException nodeCountTooLarge(int maxCount, int actualCount) {
        return new SanitizerException(
                SanitizerError.NodeCountTooLarge,
                SimpleMap.of("actualCount", actualCount, "maxCount", maxCount));
    }

    /**
     * Node count too small sanitizer exception.
     *
     * @param minCount    the min count
     * @param actualCount the actual count
     * @return the sanitizer exception
     */
    public static SanitizerException nodeCountTooSmall(int minCount, int actualCount) {
        return new SanitizerException(
                SanitizerError.NodeCountTooSmall,
                SimpleMap.of("actualCount", actualCount, "minCount", minCount));
    }

    /**
     * Parsing error sanitizer exception.
     *
     * @param e the e
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException parsingError(Swc4jCoreException e) {
        return new SanitizerException(
                SanitizerError.ParsingError,
                SimpleMap.of("message", e.getMessage()),
                e);
    }

    /**
     * Unknown error sanitizer exception.
     *
     * @param message the message
     * @param t       the t
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException unknownError(String message, Throwable t) {
        return new SanitizerException(
                SanitizerError.UnknownError,
                SimpleMap.of("message", message));
    }

    /**
     * Visitor not found sanitizer exception.
     *
     * @param visitorClassName the visitor class name
     * @param cause            the cause
     * @return the sanitizer exception
     * @since 0.7.0
     */
    public static SanitizerException visitorNotFound(String visitorClassName, Throwable cause) {
        return new SanitizerException(
                SanitizerError.VisitorNotFound,
                SimpleMap.of("name", visitorClassName),
                cause);
    }

    /**
     * Gets code string.
     *
     * @return the code string
     * @since 0.7.0
     */
    public String getCodeString() {
        return codeString;
    }

    /**
     * Gets detailed message.
     *
     * @return the detailed message
     * @since 0.7.0
     */
    public String getDetailedMessage() {
        String detailedMessage = getMessage();
        if (node != null) {
            Swc4jSpan span = node.getSpan();
            int start = span.getStart();
            int end = span.getEnd();
            if (StringUtils.isNotEmpty(codeString)) {
                // The parser skips one leading byte order mark when computing spans.
                int offset = codeString.startsWith("\uFEFF") ? 1 : 0;
                if (start >= 0 && start <= end && end <= codeString.length() - offset) {
                    int length = Math.min(end - start, MAX_SOURCE_LENGTH);
                    int limit = offset + start + length;
                    if (length > 0 && limit < offset + end && Character.isSurrogatePair(codeString.charAt(limit - 1), codeString.charAt(limit))) {
                        limit--;
                    }
                    String source = codeString.substring(offset + start, limit);
                    detailedMessage += "\nSource: " + source.replace("\r", "\\r").replace("\n", "\\n").replace("\u2028", "\\u2028").replace("\u2029", "\\u2029");
                }
            }
            detailedMessage = detailedMessage
                    + "\nLine: " + span.getLine()
                    + "\nColumn: " + span.getColumn()
                    + "\nStart: " + start
                    + "\nEnd: " + end;
        }
        return detailedMessage;
    }

    /**
     * Gets error.
     *
     * @return the error
     * @since 0.7.0
     */
    public SanitizerError getError() {
        return error;
    }

    /**
     * Gets node.
     *
     * @return the node
     * @since 0.7.0
     */
    public ISwc4jAst getNode() {
        return node;
    }

    /**
     * Gets parameters.
     *
     * @return the parameters
     * @since 0.7.0
     */
    public Map<String, Object> getParameters() {
        return parameters;
    }

    /**
     * Sets code string.
     *
     * @param codeString the code string
     * @return the self
     * @since 0.7.0
     */
    public SanitizerException setCodeString(String codeString) {
        this.codeString = codeString;
        return this;
    }

    /**
     * Sets node.
     *
     * @param node the node
     * @return the self
     * @since 0.7.0
     */
    public SanitizerException setNode(ISwc4jAst node) {
        this.node = node;
        return this;
    }
}
