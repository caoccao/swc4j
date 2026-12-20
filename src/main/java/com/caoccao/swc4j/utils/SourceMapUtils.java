/*
 * Copyright (c) 2025-2026. caoccao.com Sam Cao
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

package com.caoccao.swc4j.utils;

import java.util.*;
import java.util.stream.IntStream;

/**
 * The type Source map utils.
 */
public final class SourceMapUtils {
    private static final String BASE64_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    private static final int[] BASE64_DECODE_TABLE = new int[123];
    private static final String MAPPINGS = "mappings";
    private static final String NAMES = "names";
    private static final String SOURCES = "sources";
    private static final String SOURCES_CONTENT = "sourcesContent";
    private static final Set<String> SUPPORTED_VERSION_SET = SimpleSet.of("3");
    private static final String VERSION = "version";
    private static final int VLQ_SHIFT = 5;
    private static final int VLQ_CONTINUATION_BIT = 1 << VLQ_SHIFT;
    private static final int VLQ_VALUE_MASK = VLQ_CONTINUATION_BIT - 1;

    static {
        Arrays.fill(BASE64_DECODE_TABLE, -1);
        IntStream.range(0, BASE64_CHARS.length()).forEach(i -> BASE64_DECODE_TABLE[BASE64_CHARS.charAt(i)] = i);
    }

    private final String mappings;
    private final List<String> names;
    private final List<List<SourceNode>> nodesInLines;
    private final List<String> sourceContents;
    private final List<String> sourceFilePaths;
    private SourceNode lastMapping = SourceNode.of();
    private int lastNameIndex;
    private int segmentOffset;

    /**
     * Instantiates a new Source map utils.
     *
     * @param sourceFilePaths the source file paths
     * @param sourceContents  the source contents
     * @param names           the names
     * @param mappings        the mappings
     */
    public SourceMapUtils(
            List<String> sourceFilePaths,
            List<String> sourceContents,
            List<String> names,
            String mappings) {
        this.mappings = Objects.requireNonNull(mappings);
        this.names = SimpleList.immutableCopyOf(Objects.requireNonNull(names));
        nodesInLines = new ArrayList<>();
        segmentOffset = 0;
        this.sourceContents = SimpleList.immutableCopyOf(Objects.requireNonNull(sourceContents));
        this.sourceFilePaths = SimpleList.immutableCopyOf(Objects.requireNonNull(sourceFilePaths));
    }

    /**
     * Of source map utils.
     *
     * @param sourceMapString the source map string
     * @return the source map utils
     */
    public static SourceMapUtils of(String sourceMapString) {
        SimpleJsonUtils.JsonNode jsonNode = SimpleJsonUtils.parse(sourceMapString);
        if (!jsonNode.isObject()) {
            throw new IllegalArgumentException(
                    "Invalid JSON string: " + sourceMapString);
        }
        SimpleJsonUtils.JsonObjectNode jsonObjectNode = jsonNode.asObject();
        SimpleJsonUtils.JsonNode versionJsonNode = jsonObjectNode.getNodeMap().get(VERSION);
        if (versionJsonNode == null) {
            throw new IllegalArgumentException(
                    "Invalid JSON string: version is not found");
        }
        if (!versionJsonNode.isNumber()) {
            throw new IllegalArgumentException("Invalid JSON string: version is not a number");
        }
        if (!SUPPORTED_VERSION_SET.contains(versionJsonNode.asNumber().getValue())) {
            throw new IllegalArgumentException(
                    "Invalid JSON string: version " + versionJsonNode.asNumber().getValue() + " is not found");
        }
        SimpleJsonUtils.JsonNode sourcesJsonNode = jsonObjectNode.getNodeMap().get(SOURCES);
        if (sourcesJsonNode == null) {
            throw new IllegalArgumentException(
                    "Invalid JSON string: sources is not found");
        }
        if (!sourcesJsonNode.isArray()) {
            throw new IllegalArgumentException("Invalid JSON string: sources is not an array");
        }
        List<String> sources = sourcesJsonNode.asArray().getNodes().stream()
                .map(node -> node.isText() ? node.asText().getValue() : null)
                .toList();
        SimpleJsonUtils.JsonNode sourcesContentJsonNode = jsonObjectNode.getNodeMap().get(SOURCES_CONTENT);
        List<String> sourcesContent;
        if (sourcesContentJsonNode == null) {
            sourcesContent = Collections.nCopies(sources.size(), null);
        } else {
            if (!sourcesContentJsonNode.isArray()) {
                throw new IllegalArgumentException("Invalid JSON string: sourcesContent is not an array");
            }
            sourcesContent = sourcesContentJsonNode.asArray().getNodes().stream().map(node -> {
                if (node.isNull()) {
                    return (String) null;
                }
                if (!node.isText()) {
                    throw new IllegalArgumentException("Invalid JSON string: expected text or null in sourcesContent");
                }
                return node.asText().getValue();
            }).toList();
        }
        SimpleJsonUtils.JsonNode namesJsonNode = jsonObjectNode.getNodeMap().get(NAMES);
        if (namesJsonNode == null) {
            throw new IllegalArgumentException(
                    "Invalid JSON string: names is not found");
        }
        if (!namesJsonNode.isArray()) {
            throw new IllegalArgumentException("Invalid JSON string: names is not an array");
        }
        List<String> names = namesJsonNode.asArray().getNodes().stream()
                .map(node -> node.isText() ? node.asText().getValue() : null)
                .toList();
        SimpleJsonUtils.JsonNode mappingsJsonNode = jsonObjectNode.getNodeMap().get(MAPPINGS);
        if (mappingsJsonNode == null) {
            throw new IllegalArgumentException(
                    "Invalid JSON string: mappings is not found");
        }
        if (!mappingsJsonNode.isText()) {
            throw new IllegalArgumentException("Invalid JSON string: mappings is not a text");
        }
        String mappings = mappingsJsonNode.asText().getValue();
        return new SourceMapUtils(sources, sourcesContent, names, mappings);
    }

    private static int addDelta(int base, int delta, int line, int segment) {
        long value = (long) base + delta;
        if (value < 0 || value > Integer.MAX_VALUE) {
            throw invalidMapping(line, segment, "Position or index out of range");
        }
        return (int) value;
    }

    private static int decodeFields(String encoded, int[] fields, int line, int segment) {
        int count = 0;
        long value = 0;
        int shift = 0;
        for (int i = 0; i < encoded.length(); ++i) {
            char c = encoded.charAt(i);
            if (c >= BASE64_DECODE_TABLE.length || BASE64_DECODE_TABLE[c] < 0) {
                throw invalidMapping(line, segment, "Invalid Base64 character");
            }
            int digit = BASE64_DECODE_TABLE[c];
            value |= (long) (digit & VLQ_VALUE_MASK) << shift;
            if (value > 0xFFFF_FFFFL) {
                throw invalidMapping(line, segment, "VLQ exceeds 32 bits");
            }
            if ((digit & VLQ_CONTINUATION_BIT) != 0) {
                shift += VLQ_SHIFT;
                if (shift >= Integer.SIZE) {
                    throw invalidMapping(line, segment, "VLQ exceeds 32 bits");
                }
            } else {
                if (count == fields.length) {
                    throw invalidMapping(line, segment, "Too many fields");
                }
                int magnitude = (int) (value >>> 1);
                // The sign bit alone represents the minimum signed 32-bit value.
                fields[count++] = value == 1 ? Integer.MIN_VALUE : (value & 1) == 0 ? magnitude : -magnitude;
                value = 0;
                shift = 0;
            }
        }
        if (shift != 0) {
            throw invalidMapping(line, segment, "Unterminated VLQ");
        }
        if (count != 1 && count != 4 && count != 5) {
            throw invalidMapping(line, segment, "Expected one, four or five fields");
        }
        return count;
    }

    private static IllegalArgumentException invalidMapping(int line, int segment, String message) {
        return new IllegalArgumentException("Invalid source map at generated line " + line + ", segment " + segment + ". " + message);
    }

    private void decodeLine(String lineString) {
        // Only the generated column resets at a line break. Commit deltas
        // after a complete line so failed lazy lookups can be retried safely.
        int line = nodesInLines.size();
        int column = 0;
        int nameIndex = lastNameIndex;
        SourceNode previous = lastMapping;
        List<SourceNode> nodes = new ArrayList<>();
        int[] fields = new int[5];
        int segment = 0;
        boolean sorted = true;
        for (String encoded : lineString.split(",")) {
            ++segment;
            if (encoded.isEmpty()) {
                continue;
            }
            int count = decodeFields(encoded, fields, line, segment);
            sorted &= fields[0] >= 0;
            column = addDelta(column, fields[0], line, segment);
            SourcePosition generated = SourcePosition.of(line, column);
            if (count == 1) {
                // An unmapped range ends the preceding mapping but contributes no source deltas.
                nodes.add(SourceNode.of(SourcePosition.of(), generated, -1));
                continue;
            }
            int source = addDelta(previous.sourceFileIndex, fields[1], line, segment);
            if (source >= sourceFilePaths.size()) {
                throw invalidMapping(line, segment, "Source index out of bounds");
            }
            int originalLine = addDelta(previous.originalPosition.line, fields[2], line, segment);
            int originalColumn = addDelta(previous.originalPosition.column, fields[3], line, segment);
            if (count == 5) {
                nameIndex = addDelta(nameIndex, fields[4], line, segment);
                if (nameIndex >= names.size()) {
                    throw invalidMapping(line, segment, "Name index out of bounds");
                }
            }
            previous = SourceNode.of(SourcePosition.of(originalLine, originalColumn), generated, source, count == 5 ? nameIndex : -1);
            nodes.add(previous);
        }
        if (!sorted) {
            nodes.sort(Comparator.comparingInt(node -> node.generatedPosition.column));
        }
        lastMapping = previous;
        lastNameIndex = nameIndex;
        nodesInLines.add(nodes);
    }

    /**
     * Gets mappings.
     *
     * @return the mappings
     */
    public String getMappings() {
        return mappings;
    }

    /**
     * Gets names.
     *
     * @return the names
     */
    public List<String> getNames() {
        return names;
    }


    /**
     * Gets node by 0-based position.
     *
     * @param position the 0-based position
     * @return the node or null if not found
     */
    public SourceNode getNode(SourcePosition position) {
        return getNode(position.line, position.column);
    }

    /**
     * Gets node by 0-based line and 0-based column.
     *
     * @param line   the 0-based line
     * @param column the 0-based column
     * @return the node or null if not found
     */
    public SourceNode getNode(int line, int column) {
        SourceNode node = null;
        if (line >= 0 && column >= 0) {
            while (line >= nodesInLines.size()) {
                if (isParsed()) {
                    break;
                }
                parseNextSegment();
            }
            if (line < nodesInLines.size()) {
                List<SourceNode> nodes = nodesInLines.get(line);
                if (!nodes.isEmpty()) {
                    SourceNode lastNode = nodes.get(0);
                    final int length = nodes.size();
                    for (int i = 1; i < length; ++i) {
                        SourceNode currentNode = nodes.get(i);
                        if (column < currentNode.generatedPosition.column) {
                            break;
                        }
                        lastNode = currentNode;
                    }
                    if (lastNode.sourceFileIndex >= 0 && column >= lastNode.generatedPosition.column) {
                        node = SourceNode.of(lastNode);
                        node.generatedPosition.column = column;
                        node.originalPosition.column += column - lastNode.generatedPosition.column;
                    }
                }
            }
        }
        return node;
    }

    /**
     * Gets source contents. A null entry indicates that the map omitted that source text.
     *
     * @return the source contents
     */
    public List<String> getSourceContents() {
        return sourceContents;
    }

    /**
     * Gets source file paths.
     *
     * @return the source file paths
     */
    public List<String> getSourceFilePaths() {
        return sourceFilePaths;
    }

    private boolean isParsed() {
        return mappings.isEmpty() || segmentOffset >= mappings.length();
    }

    private void parseNextSegment() {
        final int length = mappings.length();
        if (segmentOffset >= length) {
            return;
        }
        int startOffset = segmentOffset;
        int endOffset = mappings.indexOf(";", startOffset);
        if (endOffset == -1) {
            // We reach the end of the string.
            endOffset = length;
        }
        decodeLine(mappings.substring(startOffset, endOffset));
        segmentOffset = endOffset + 1;
    }

    /**
     * The type Source node.
     */
    public static class SourceNode {
        /**
         * The Generated position.
         */
        public SourcePosition generatedPosition;
        /**
         * The Original position.
         */
        public SourcePosition originalPosition;
        /**
         * The Source file index.
         */
// Zero-based index into the source code array.
        public int sourceFileIndex;
        /**
         * The Name index.
         */
// Zero-based index into the names array, -1 if not set.
        public int nameIndex;

        private SourceNode(
                SourcePosition originalPosition,
                SourcePosition generatedPosition,
                int sourceFileIndex,
                int nameIndex) {
            this.generatedPosition = SourcePosition.of(generatedPosition);
            this.originalPosition = SourcePosition.of(originalPosition);
            this.sourceFileIndex = sourceFileIndex;
            this.nameIndex = nameIndex;
        }

        /**
         * Of source node.
         *
         * @return the source node
         */
        public static SourceNode of() {
            return of(SourcePosition.of(), SourcePosition.of(), 0, -1);
        }

        /**
         * Of source node.
         *
         * @param node the node
         * @return the source node
         */
        public static SourceNode of(SourceNode node) {
            return of(node.originalPosition, node.generatedPosition, node.sourceFileIndex, node.nameIndex);
        }

        /**
         * Of source node.
         *
         * @param originalPosition  the original position
         * @param generatedPosition the generated position
         * @return the source node
         */
        public static SourceNode of(SourcePosition originalPosition, SourcePosition generatedPosition) {
            return new SourceNode(originalPosition, generatedPosition, 0, -1);
        }

        /**
         * Of source node.
         *
         * @param originalPosition  the original position
         * @param generatedPosition the generated position
         * @param sourceFileIndex   the source file index
         * @return the source node
         */
        public static SourceNode of(
                SourcePosition originalPosition,
                SourcePosition generatedPosition,
                int sourceFileIndex) {
            return new SourceNode(originalPosition, generatedPosition, sourceFileIndex, -1);
        }

        /**
         * Of source node.
         *
         * @param originalPosition  the original position
         * @param generatedPosition the generated position
         * @param sourceFileIndex   the source file index
         * @param nameIndex         the name index
         * @return the source node
         */
        public static SourceNode of(
                SourcePosition originalPosition,
                SourcePosition generatedPosition,
                int sourceFileIndex,
                int nameIndex) {
            return new SourceNode(originalPosition, generatedPosition, sourceFileIndex, nameIndex);
        }

        @Override
        public boolean equals(Object o) {
            if (o == null || getClass() != o.getClass()) return false;
            SourceNode that = (SourceNode) o;
            return sourceFileIndex == that.sourceFileIndex
                    && nameIndex == that.nameIndex
                    && Objects.equals(generatedPosition, that.generatedPosition)
                    && Objects.equals(originalPosition, that.originalPosition);
        }

        @Override
        public int hashCode() {
            return Objects.hash(generatedPosition, originalPosition, sourceFileIndex, nameIndex);
        }

        @Override
        public String toString() {
            return "SourceNode{" +
                    "generatedPosition=" + generatedPosition +
                    ", originalPosition=" + originalPosition +
                    ", sourceFileIndex=" + sourceFileIndex +
                    ", nameIndex=" + nameIndex +
                    '}';
        }
    }

    /**
     * The type Source position.
     */
    public static class SourcePosition {
        /**
         * The Column.
         */
// Zero-based
        public int column;
        /**
         * The Line.
         */
// Zero-based
        public int line;

        private SourcePosition(int line, int column) {
            this.column = column;
            this.line = line;
        }

        /**
         * Of source position.
         *
         * @return the source position
         */
        public static SourcePosition of() {
            return of(0, 0);
        }

        /**
         * Of source position.
         *
         * @param line   the line
         * @param column the column
         * @return the source position
         */
        public static SourcePosition of(int line, int column) {
            return new SourcePosition(line, column);
        }

        /**
         * Of source position.
         *
         * @param position the position
         * @return the source position
         */
        public static SourcePosition of(SourcePosition position) {
            return new SourcePosition(position.line, position.column);
        }

        @Override
        public boolean equals(Object o) {
            if (o == null || getClass() != o.getClass()) return false;
            SourcePosition that = (SourcePosition) o;
            return column == that.column && line == that.line;
        }

        @Override
        public int hashCode() {
            return Objects.hash(column, line);
        }

        @Override
        public String toString() {
            return "SourcePosition{" +
                    "column=" + column +
                    ", line=" + line +
                    '}';
        }
    }
}
