/*
 * Copyright (c) 2025-2027. caoccao.com Sam Cao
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

import com.caoccao.swc4j.BaseTestSuite;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jParseMode;
import com.caoccao.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.options.Swc4jJsxRuntimeOption;
import com.caoccao.swc4j.options.Swc4jTransformOptions;
import com.caoccao.swc4j.options.Swc4jTranspileOptions;
import com.caoccao.swc4j.outputs.Swc4jTransformOutput;
import org.junit.jupiter.api.Test;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;


public class TestSourceMapUtils extends BaseTestSuite {
    @Test
    public void testCheckedImportLocations() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setVarDeclImports(true).setSourceMap(Swc4jSourceMapOption.Separate);
        for (String declaration : List.of("import missing from 'm';", "import { missing as m } from 'm';", "export { missing as m } from 'm';")) {
            var output = swc4j.transpile("const a = 1;\n" + declaration + "\nrun();", options);
            String[] lines = output.getCode().split("\n");
            var map = SourceMapUtils.of(output.getSourceMap());
            var start = map.getNode(0, 0).originalPosition;
            assertThat(start.line).isEqualTo(1);
            assertThat(start.column).isZero();
            int checks = 0;
            for (int line = 0; line < lines.length; ++line) {
                int load = lines[line].indexOf("await import(");
                if (load >= 0) {
                    var position = map.getNode(line, load).originalPosition;
                    assertThat(position.line).isEqualTo(1);
                    assertThat(position.column).isZero();
                    var literal = map.getNode(line, load + "await import(".length()).originalPosition;
                    assertThat(literal.line).isEqualTo(1);
                    assertThat(literal.column).isEqualTo(declaration.indexOf("'m'"));
                    ++checks;
                }
                for (String site : List.of("throw", "new SyntaxError")) {
                    int column = lines[line].indexOf(site);
                    if (column >= 0) {
                        var node = map.getNode(line, column);
                        assertThat(node).as(lines[line]).isNotNull();
                        assertThat(node.originalPosition.line).isEqualTo(1);
                        assertThat(node.originalPosition.column).isEqualTo(declaration.indexOf("missing"));
                        ++checks;
                    }
                }
            }
            assertThat(checks).isEqualTo(3);
        }
    }

    @Test
    public void testClassicFactoryLocations() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setJsx(Swc4jJsxRuntimeOption.Classic())
                .setKeepComments(true).setMediaType(Swc4jMediaType.Tsx).setSourceMap(Swc4jSourceMapOption.Separate);
        for (String factory : List.of("h", "UI.h")) {
            String source = "/** @jsx " + factory + " */\nconst a=<C/>;\nconst b=<B/>;\nconst c=<>Hi</>;\n" + factory + "(C);";
            var output = swc4j.transpile(source, options);
            var map = SourceMapUtils.of(output.getSourceMap());
            String[] lines = output.getCode().split("\n");
            int calls = 0;
            for (int line = 0; line < lines.length; ++line) {
                int column = lines[line].indexOf(factory + "(");
                if (column >= 0) {
                    var position = map.getNode(line, column).originalPosition;
                    assertThat(position.line).isEqualTo(++calls);
                    assertThat(position.column).isEqualTo(calls == 4 ? 0 : 8);
                }
            }
            assertThat(calls).isEqualTo(4);
        }
    }

    @Test
    public void testColumnInterpolationOverflow() {
        var map = new SourceMapUtils(List.of("a"), List.of(), List.of(), "AAA+/////D");
        assertThat(map.getNode(0, 0).originalPosition.column).isEqualTo(Integer.MAX_VALUE);
        assertThatThrownBy(() -> map.getNode(0, 1)).isInstanceOf(IllegalArgumentException.class);
        assertThat(map.getNode(0, 0).originalPosition.column).isEqualTo(Integer.MAX_VALUE);
        var small = new SourceMapUtils(List.of("a"), List.of(), List.of(), "AAAC");
        assertThat(small.getNode(0, Integer.MAX_VALUE - 1).originalPosition.column).isEqualTo(Integer.MAX_VALUE);
        assertThatThrownBy(() -> small.getNode(0, Integer.MAX_VALUE)).isInstanceOf(IllegalArgumentException.class);
    }

    @Test
    public void testCommonJsLocations() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript).setSourceMap(Swc4jSourceMapOption.Separate);
        for (boolean variableImports : new boolean[]{true, false}) {
            options.setVarDeclImports(variableImports);
            for (String semi : List.of("", ";")) {
                var output = swc4j.transpile("const a = 1;\nimport 'm'" + semi + "\nexport = a;", options);
                var map = SourceMapUtils.of(output.getSourceMap());
                // The source has nothing for the directive in the first line.
                assertThat(output.getCode()).startsWith("\"use strict\";\n");
                for (int line : new int[]{1, 3}) {
                    var position = map.getNode(line, 0).originalPosition;
                    assertThat(position.line).isEqualTo(line == 1 ? 1 : 2);
                    assertThat(position.column).isZero();
                }
                assertThat(map.getNode(1, "require(".length()).originalPosition.column).isEqualTo(7);
                assertThat(map.getNode(3, "module.exports = ".length()).originalPosition.column).isEqualTo(9);
            }
            for (String name : List.of("foo", "__proto__")) {
                String alias = "export import " + name + " = require('m');";
                var output = swc4j.transpile(alias, options);
                var map = SourceMapUtils.of(output.getSourceMap());
                var lines = output.getCode().split("\n");
                assertThat(map.getNode(1, lines[1].indexOf("require")).originalPosition.column).isEqualTo(alias.indexOf("require"));
                for (int line : new int[]{1, 2}) {
                    var position = map.getNode(line, 0).originalPosition;
                    assertThat(position.line).isZero();
                    assertThat(position.column).isZero();
                }
                if (name.equals("__proto__")) {
                    assertThat(map.getNode(2, lines[2].indexOf('"')).originalPosition.column).isEqualTo(alias.indexOf(name));
                    assertThat(lines[3]).isEqualTo("  __proto__: null,");
                    assertThat(map.getNode(4, lines[4].indexOf(name)).originalPosition.column).isEqualTo(alias.indexOf(name));
                }
            }
        }
    }

    @Test
    public void testDeepExtension() {
        String nested = "[".repeat(5000) + "0" + "]".repeat(5000);
        String json = "{\"version\":3,\"sources\":[],\"mappings\":\"\",\"extension\":" + nested + "}";
        assertThat(SourceMapUtils.of(json).getNode(0, 0)).isNull();
        assertThatThrownBy(() -> SourceMapUtils.of(json.substring(0, json.length() - 2))).isInstanceOf(IllegalArgumentException.class);
    }

    @Test
    public void testEmptyMaps() throws Swc4jCoreException {
        for (var mediaType : List.of(Swc4jMediaType.TypeScript, Swc4jMediaType.Dts)) {
            var options = new Swc4jTranspileOptions().setMediaType(mediaType).setSourceMap(Swc4jSourceMapOption.Separate);
            var map = SourceMapUtils.of(swc4j.transpile("interface T {}", options).getSourceMap());
            assertThat(map.getSourceFilePaths()).isEmpty();
            assertThat(map.getSourceContents()).isEmpty();
            assertThat(map.getNode(0, 0)).isNull();
        }
        var empty = SourceMapUtils.of("""
                {"version":3,"sources":[],"sourcesContent":[],"names":[],"mappings":"A;AAAA"}
                """);
        assertThat(empty.getNode(0, 0)).isNull();
        assertThatThrownBy(() -> empty.getNode(1, 0)).isInstanceOf(IllegalArgumentException.class);
    }

    @Test
    public void testEmptySegments() {
        // Test that empty segments (between commas) are properly skipped
        String sourceMapJson = """
                {
                  "version": 3,
                  "sources": ["test.js"],
                  "sourcesContent": ["content"],
                  "names": [],
                  "mappings": "AAAA,,CACA"
                }
                """;
        SourceMapUtils sourceMapUtils = SourceMapUtils.of(sourceMapJson);
        SourceMapUtils.SourceNode node = sourceMapUtils.getNode(0, 0);
        assertThat(node).isNotNull();
    }

    @Test
    public void testFiveFieldSegmentsWithNameIndex() {
        // A zero delta denotes the first name.
        String sourceMapJson = """
                {
                  "version": 3,
                  "sources": ["test.js"],
                  "sourcesContent": ["original"],
                  "names": ["myName"],
                  "mappings": "AAAAA"
                }
                """;
        SourceMapUtils sourceMapUtils = SourceMapUtils.of(sourceMapJson);
        SourceMapUtils.SourceNode node = sourceMapUtils.getNode(0, 0);

        assertThat(node).isNotNull();
        assertThat(node.sourceFileIndex).isEqualTo(0);
        assertThat(node.nameIndex).isEqualTo(0);
        assertThat(node.originalPosition.line).isEqualTo(0);
        assertThat(node.originalPosition.column).isEqualTo(0);
    }

    @Test
    public void testGeneratedLinesWithoutMappings() {
        var map = SourceMapUtils.of("""
                {"version":3,"sources":["a.tsx"],"sourcesContent":["a"],"names":[],"mappings":";AACE;;;AACA"}
                """);
        assertThat(map.getNode(0, 0)).isNull();
        assertThat(map.getNode(1, 0).originalPosition.line).isEqualTo(1);
        assertThat(map.getNode(3, 0)).isNull();
        var last = map.getNode(4, 0);
        assertThat(last.originalPosition.line).isEqualTo(2);
        assertThat(last.originalPosition.column).isEqualTo(2);
    }

    @Test
    public void testIntroductoryMap() {
        var map = SourceMapUtils.of("""
                {
                  "version": 3,
                  "sources": ["original.ts", "utils.ts"],
                  "sourcesContent": ["const x = 1;", "export function fn() {}"],
                  "names": ["myVar", "myFunc"],
                  "mappings": "AAAA,SAAS,GAAG;ECAZ,OAAO"
                }
                """);
        var node = map.getNode(1, 2);
        assertThat(map.getSourceFilePaths().get(node.sourceFileIndex)).isEqualTo("utils.ts");
        assertThat(node.originalPosition.line).isZero();
        assertThat(node.originalPosition.column).isZero();
        assertThat(map.getSourceContents().get(node.sourceFileIndex)).isEqualTo("export function fn() {}");
    }

    @Test
    public void testInvalidMappings() {
        for (String encoded : List.of("g", "AAAAg", "AA", "AAA", "AAAAAA", "Ā", "!", "gggggggA", "ggggggE", "D", "ADAA", "AADA", "AAAD", "AAAAD", "AAAAA")) {
            var map = new SourceMapUtils(List.of("a"), List.of("x"), List.of(), "AAAA;AAAA," + encoded);
            assertThat(map.getNode(0, 0)).isNotNull();
            for (int i = 0; i < 2; ++i) {
                assertThatThrownBy(() -> map.getNode(1, 0)).as(encoded).isInstanceOf(IllegalArgumentException.class)
                        .hasMessageContaining("generated line 1, segment 2");
            }
        }
        var overflow = new SourceMapUtils(List.of("a"), List.of("x"), List.of(), "+/////D,C");
        assertThatThrownBy(() -> overflow.getNode(0, 0)).isInstanceOf(IllegalArgumentException.class);
    }

    @Test
    public void testInvalidTableEntries() {
        for (String field : List.of("sources", "sourcesContent", "names")) {
            for (String invalid : List.of("1", "{}", "[]", "false", "true")) {
                String prefix = field.equals("sources") ? "" : "\"sources\":[\"a\",\"b\"],";
                String json = """
                        {"version":3,%s"%s":["ok",%s],"mappings":"AAAA"}
                        """.formatted(prefix, field, invalid);
                assertThatThrownBy(() -> SourceMapUtils.of(json)).isInstanceOf(IllegalArgumentException.class).hasMessageContaining(field + "[1]");
            }
        }
        assertThatThrownBy(() -> SourceMapUtils.of("""
                {"version":3,"sources":[],"names":false,"mappings":""}
                """)).isInstanceOf(IllegalArgumentException.class);
    }

    @Test
    public void testMalformedJson() {
        String base = "{\"version\":3,\"sources\":[\"a\"],\"mappings\":\"AAAA\"";
        for (String end : List.of("}garbage", "}null", "", ",", ",}", ",\"names\":[\"x\",]}", ",\"names\":[", ",\"names\":[\"x\",", ",\"names\":[\"x\" \"y\"]}", ",\"names\":[\"x\ny\"]}", ",\"names\":[\"\\u+123\"]}")) {
            assertThatThrownBy(() -> SourceMapUtils.of(base + end)).as(end).isInstanceOf(IllegalArgumentException.class);
        }
        Map.of("} true", 2, ", ]", 2, ",  ", 3, ", \"x\" 123}", 6, ", \"x\":[1,]}", 9).forEach((suffix, offset) ->
                assertThatThrownBy(() -> SourceMapUtils.of(base + suffix)).as(suffix)
                        .isInstanceOf(IllegalArgumentException.class).hasMessageEndingWith(" at " + (base.length() + offset)));
        assertThat(SourceMapUtils.of(base + "} \t\r\n").getNode(0, 0).sourceFileIndex).isZero();
    }

    @Test
    public void testMinifiedLineLookups() {
        int count = 16384;
        var map = new SourceMapUtils(List.of("a"), List.of(), List.of(), "AAAA" + ",CAAC".repeat(count - 1));
        var random = new Random(7);
        for (int i = 0; i < count; ++i) {
            for (int column : new int[]{i, count - i - 1, random.nextInt(count)}) {
                assertThat(map.getNode(0, column).originalPosition.column).isEqualTo(column);
            }
        }
        var duplicates = new SourceMapUtils(List.of("a"), List.of(), List.of(), "EAAA,AAAC,EAAA,A,CAAC");
        assertThat(duplicates.getNode(0, 1)).isNull();
        assertThat(duplicates.getNode(0, 2).originalPosition.column).isEqualTo(1);
        assertThat(duplicates.getNode(0, 3).originalPosition.column).isEqualTo(2);
        assertThat(duplicates.getNode(0, 4)).isNull();
        assertThat(duplicates.getNode(0, 5).originalPosition.column).isEqualTo(2);
    }

    @Test
    public void testNameDeltas() {
        var map = new SourceMapUtils(List.of("a"), List.of("x"), List.of("foo", "bar"), "AAAAA;;AAAA;AAAAC,CAAA;AAAAD");
        assertThat(map.getNode(0, 0).nameIndex).isZero();
        assertThat(map.getNode(2, 0).nameIndex).isEqualTo(-1);
        assertThat(map.getNode(3, 0).nameIndex).isOne();
        assertThat(map.getNode(3, 1).nameIndex).isEqualTo(-1);
        assertThat(map.getNode(4, 0).nameIndex).isZero();
    }

    @Test
    public void testNameIndexOutOfBounds() {
        // Test that invalid nameIndex throws exception
        // Mappings: "AAAAE" = [0, 0, 0, 0, 2] where field 4 is name index delta
        String sourceMapJson = """
                {
                  "version": 3,
                  "sources": ["test.js"],
                  "sourcesContent": ["content"],
                  "names": ["name1"],
                  "mappings": "AAAAE"
                }
                """;

        assertThatThrownBy(() -> {
            SourceMapUtils sourceMapUtils = SourceMapUtils.of(sourceMapJson);
            sourceMapUtils.getNode(0, 0); // This should trigger parsing and validation
        }).isInstanceOf(IllegalArgumentException.class);
    }

    @Test
    public void testNamespaceLocations() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript).setSourceMap(Swc4jSourceMapOption.Separate);
        for (String declaration : List.of("export const __proto__=42;", "export namespace B {export const x=42;}", "export enum B {x=42}")) {
            var output = swc4j.transpile("namespace A {\n" + declaration + "\n}", options);
            String[] lines = output.getCode().split("\n");
            var map = SourceMapUtils.of(output.getSourceMap());
            // The code that creates the accessors of _exports has no location.
            var sites = declaration.contains("__proto__")
                    ? List.of("__proto__ = ", "42")
                    : List.of("Object.defineProperty", "Object.getOwnPropertyDescriptor", "42");
            int checks = 0;
            for (int line = 0; line < lines.length; ++line) {
                for (String site : sites) {
                    int column = lines[line].indexOf(site);
                    if (column >= 0) {
                        var node = map.getNode(line, column);
                        assertThat(node).as(lines[line]).isNotNull();
                        assertThat(node.originalPosition.line).as(lines[line]).isEqualTo(1);
                        String name = site.equals("42") ? site : declaration.contains("__proto__") ? "__proto__" : "B";
                        assertThat(node.originalPosition.column).as(lines[line]).isEqualTo(declaration.indexOf(name));
                        ++checks;
                    }
                }
            }
            assertThat(checks).isEqualTo(sites.size());
        }
    }

    @Test
    public void testNullPreservationInArrays() {
        // Test that null values in sources, sourcesContent, and names are preserved
        String sourceMapJson = """
                {
                  "version": 3,
                  "sources": ["file1.js", null, "file3.js"],
                  "sourcesContent": ["content1", null, "content3"],
                  "names": ["name1", null, "name3"],
                  "mappings": "AAAA"
                }
                """;
        SourceMapUtils sourceMapUtils = SourceMapUtils.of(sourceMapJson);

        // Verify arrays preserve nulls and maintain correct indices
        assertThat(sourceMapUtils.getSourceFilePaths().size()).isEqualTo(3);
        assertThat(sourceMapUtils.getSourceFilePaths().get(0)).isEqualTo("file1.js");
        assertThat(sourceMapUtils.getSourceFilePaths().get(1)).isNull();
        assertThat(sourceMapUtils.getSourceFilePaths().get(2)).isEqualTo("file3.js");

        assertThat(sourceMapUtils.getSourceContents().size()).isEqualTo(3);
        assertThat(sourceMapUtils.getSourceContents().get(0)).isEqualTo("content1");
        assertThat(sourceMapUtils.getSourceContents().get(1)).isNull();
        assertThat(sourceMapUtils.getSourceContents().get(2)).isEqualTo("content3");

        assertThat(sourceMapUtils.getNames().size()).isEqualTo(3);
        assertThat(sourceMapUtils.getNames().get(0)).isEqualTo("name1");
        assertThat(sourceMapUtils.getNames().get(1)).isNull();
        assertThat(sourceMapUtils.getNames().get(2)).isEqualTo("name3");
    }

    @Test
    public void testOmittedSourceContents() throws Swc4jCoreException {
        String code = "let x=1;";
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.TypeScript).setSourceMap(Swc4jSourceMapOption.Separate);
        var transpile = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript).setSourceMap(Swc4jSourceMapOption.Separate);
        for (boolean direct : new boolean[]{true, false}) {
            SourceMapUtils previous = null;
            for (boolean inline : new boolean[]{true, false}) {
                var map = SourceMapUtils.of(direct
                        ? swc4j.transform(code, transform.setInlineSources(inline)).getSourceMap()
                        : swc4j.transpile(code, transpile.setInlineSources(inline)).getSourceMap());
                assertThat(map.getSourceContents()).containsExactly(inline ? code : null);
                assertThat(map.getNode(0, 0)).isNotNull();
                if (previous != null) {
                    assertThat(map.getMappings()).isEqualTo(previous.getMappings());
                    assertThat(map.getNode(0, 4)).isEqualTo(previous.getNode(0, 4));
                }
                previous = map;
            }
        }
        for (String invalid : List.of("false", "[1]")) {
            assertThatThrownBy(() -> SourceMapUtils.of("""
                    {"version":3,"sources":["a"],"sourcesContent":%s,"names":[],"mappings":"AAAA"}
                    """.formatted(invalid))).isInstanceOf(IllegalArgumentException.class);
        }
    }

    @Test
    public void testOneFieldSegments() {
        // Test that 1-field segments are handled (they update column but don't create mappings)
        // "A" = [0] (1 field), "C" = [1] (1 field)
        String sourceMapJson = """
                {
                  "version": 3,
                  "sources": ["test.js"],
                  "sourcesContent": ["content"],
                  "names": [],
                  "mappings": "A,C,AAAA"
                }
                """;
        SourceMapUtils sourceMapUtils = SourceMapUtils.of(sourceMapJson);

        // The 1-field segments should not create source nodes
        // Only the 4-field segment "AAAA" should create a node
        SourceMapUtils.SourceNode node = sourceMapUtils.getNode(0, 2);
        assertThat(node).isNotNull();
        assertThat(node.sourceFileIndex).isEqualTo(0);
    }

    @Test
    public void testOneFieldUnmappedRanges() {
        var map = new SourceMapUtils(List.of("a"), List.of("abcdef"), List.of(), "AAAA,E,EAAE,E;;AAAA");
        assertThat(map.getNode(0, 0).originalPosition.column).isZero();
        assertThat(map.getNode(0, 2)).isNull();
        assertThat(map.getNode(0, 3)).isNull();
        assertThat(map.getNode(0, 4).originalPosition.column).isEqualTo(2);
        assertThat(map.getNode(0, 8)).isNull();
        assertThat(map.getNode(2, 0).originalPosition.column).isEqualTo(2);
    }

    @Test
    public void testOptionalTables() {
        var map = SourceMapUtils.of("""
                {"version":3,"sources":["a"],"mappings":"AAAA"}
                """);
        assertThat(map.getNames()).isEmpty();
        assertThat(map.getNode(0, 0).nameIndex).isEqualTo(-1);
        var named = SourceMapUtils.of("""
                {"version":3,"sources":["a"],"mappings":"AAAAA"}
                """);
        assertThatThrownBy(() -> named.getNode(0, 0)).isInstanceOf(IllegalArgumentException.class);
        for (String content : List.of("[]", "[\"x\"]", "[\"x\",null]", "[\"x\",null,\"extra\"]")) {
            var partial = SourceMapUtils.of("""
                    {"version":3,"sources":["a","b"],"sourcesContent":%s,"mappings":"ACAA"}
                    """.formatted(content));
            assertThat(partial.getSourceContents()).hasSize(2);
            assertThat(partial.getSourceContents().get(partial.getNode(0, 0).sourceFileIndex)).isNull();
        }
        assertThat(new SourceMapUtils(List.of("a", "b"), List.of("x"), List.of(), "").getSourceContents()).containsExactly("x", null);
    }

    @Test
    public void testParsingMultipleLines() {
        // Test that the parser correctly handles requests for lines beyond initial parse
        // Multiple lines separated by semicolons
        String sourceMapJson = """
                {
                  "version": 3,
                  "sources": ["test.js"],
                  "sourcesContent": ["line1\\nline2\\nline3"],
                  "names": [],
                  "mappings": "AAAA;AACA;AACA"
                }
                """;
        SourceMapUtils sourceMapUtils = SourceMapUtils.of(sourceMapJson);

        // Request line 2 - should parse up to that line
        SourceMapUtils.SourceNode node = sourceMapUtils.getNode(2, 0);
        assertThat(node).isNotNull();
        assertThat(node.generatedPosition.line).isEqualTo(2);
        assertThat(node.originalPosition.line).isEqualTo(2);
    }

    @Test
    public void testPrecompileChildLocations() throws Swc4jCoreException {
        var jsx = Swc4jJsxRuntimeOption.Precompile(Swc4jJsxRuntimeOption.Automatic(), List.of(), List.of());
        var options = new Swc4jTranspileOptions().setJsx(jsx).setMediaType(Swc4jMediaType.Tsx)
                .setSourceMap(Swc4jSourceMapOption.Separate);
        for (String children : List.of("Hello", "\n    line one\n    line two\n  ", "Hello{x}world")) {
            String opening = "  <C msg=\"hello\" key=\"k\">";
            var output = swc4j.transpile("export default (\n" + opening + children + "</C>\n);", options);
            var map = SourceMapUtils.of(output.getSourceMap());
            String[] lines = output.getCode().split("\n");
            int checks = 0;
            for (int line = 0; line < lines.length; ++line) {
                for (String text : List.of("Hello", "line one line two", "world")) {
                    int column = lines[line].indexOf("\"" + text + "\"");
                    if (column >= 0) {
                        var position = map.getNode(line, column).originalPosition;
                        assertThat(position.line).isEqualTo(1);
                        assertThat(position.column).isEqualTo(opening.length() + (text.equals("world") ? children.indexOf(text) : 0));
                        ++checks;
                    }
                }
            }
            assertThat(checks).isEqualTo(children.contains("{x}") ? 2 : 1);
        }
    }

    @Test
    public void testPrecompileHelperLocations() throws Swc4jCoreException {
        var jsx = Swc4jJsxRuntimeOption.Precompile(Swc4jJsxRuntimeOption.Automatic(false, "preact"), List.of("ref", "title"), List.of());
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Tsx).setJsx(jsx).setSourceMap(Swc4jSourceMapOption.Separate);
        var output = swc4j.transpile("export default <div\n  ref={r}\n  title={t}\n>\n  {\"\\ud800\"}\n</div>", options);
        var map = SourceMapUtils.of(output.getSourceMap());
        String[] lines = output.getCode().split("\n");
        int line = lines.length - 1;
        String code = lines[line];
        int[] columns = {code.indexOf("_jsxTemplate"), code.indexOf("_jsxAttr"), code.lastIndexOf("_jsxAttr"), code.indexOf("_jsxEscape")};
        int[] expectedLines = {0, 1, 2, 4};
        int[] expectedColumns = {15, 2, 2, 3};
        for (int i = 0; i < columns.length; ++i) {
            assertThat(columns[i]).as(code).isNotNegative();
            var position = map.getNode(line, columns[i]).originalPosition;
            assertThat(position.line).isEqualTo(expectedLines[i]);
            assertThat(position.column).isEqualTo(expectedColumns[i]);
        }
    }

    @Test
    public void testSourceFileIndexOutOfBounds() {
        // Test that invalid sourceFileIndex throws exception
        // Mappings: "ACAA" = [0, 1, 0, 0] where field 1 is source index delta
        // Starting from sourceFileIndex=0, delta=1 makes it 1, which is out of bounds (only have index 0)
        String sourceMapJson = """
                {
                  "version": 3,
                  "sources": ["test.js"],
                  "sourcesContent": ["content"],
                  "names": [],
                  "mappings": "ACAA"
                }
                """;

        assertThatThrownBy(() -> {
            SourceMapUtils sourceMapUtils = SourceMapUtils.of(sourceMapJson);
            sourceMapUtils.getNode(0, 0); // This should trigger parsing and validation
        }).isInstanceOf(IllegalArgumentException.class);
    }

    @Test
    public void testTransform() throws Swc4jCoreException {
        String code = "function add(a:number, b:number)\n{ return a+b; }";
        String expectedCode = """
                function add(a: number, b: number) {
                  return a + b;
                }
                """;
        Swc4jTransformOutput output = swc4j.transform(code, tsModuleTransformOptions
                .setMinify(false)
                .setSourceMap(Swc4jSourceMapOption.Separate));
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
        assertThat(output.getMediaType()).isEqualTo(Swc4jMediaType.TypeScript);
        assertThat(output.getCode()).isEqualTo(expectedCode);
        assertThat(output.getSourceMap()).isNotNull();
        SourceMapUtils sourceMapUtils = SourceMapUtils.of(output.getSourceMap());
        assertThat(sourceMapUtils).isNotNull();
        assertThat(
                sourceMapUtils.getSourceFilePaths()
        ).isEqualTo(
                SimpleList.of("file:///main.js")
        );
        assertThat(
                sourceMapUtils.getSourceContents()
        ).isEqualTo(
                SimpleList.of("function add(a:number, b:number)\n{ return a+b; }")
        );
        assertThat(sourceMapUtils.getNames()).isEqualTo(SimpleList.of());
        assertThat(
                sourceMapUtils.getMappings()
        ).isEqualTo(
                "AAAA,SAAS,IAAI,GAAE,MAAM,EAAE,GAAE,MAAM;EAC7B,OAAO,IAAE;AAAG"
        );
        SimpleMap.of(0, 0, -1, 0, 0, -1, -1, -1)
                .forEach((line, column) -> assertThat(sourceMapUtils.getNode(line, column)).isNull());
        Map<SourceMapUtils.SourceNode, SourceMapUtils.SourceNode> testCaseMap = new LinkedHashMap<>();
        testCaseMap.put(sourceMapUtils.getNode(SourceMapUtils.SourcePosition.of()), SourceMapUtils.SourceNode.of());
        testCaseMap.put(sourceMapUtils.getNode(SourceMapUtils.SourcePosition.of(0, 1)),
                SourceMapUtils.SourceNode.of(
                        SourceMapUtils.SourcePosition.of(0, 1),
                        SourceMapUtils.SourcePosition.of(0, 1)));
        testCaseMap.put(sourceMapUtils.getNode(0, 31),
                SourceMapUtils.SourceNode.of(
                        SourceMapUtils.SourcePosition.of(0, 29),
                        SourceMapUtils.SourcePosition.of(0, 31)));
        testCaseMap.put(sourceMapUtils.getNode(1, 13),
                SourceMapUtils.SourceNode.of(
                        SourceMapUtils.SourcePosition.of(1, 11),
                        SourceMapUtils.SourcePosition.of(1, 13)));
        testCaseMap.put(sourceMapUtils.getNode(1, 2),
                SourceMapUtils.SourceNode.of(
                        SourceMapUtils.SourcePosition.of(1, 2),
                        SourceMapUtils.SourcePosition.of(1, 2)));
        testCaseMap.forEach((node, expectedNode) -> assertThat(node)
                .as("Expected " + expectedNode + " doesn't match " + node)
                .isEqualTo(expectedNode));
    }

    @Test
    public void testVersionNumbers() {
        String format = "{\"version\":%s,\"sources\":[\"a\"],\"mappings\":\"AAAA\"}";
        for (String version : List.of("3", "3.0", "3e0", "30E-1")) {
            assertThat(SourceMapUtils.of(format.formatted(version)).getNode(0, 0).sourceFileIndex).isZero();
        }
        for (String version : List.of("\"3\"", "2", "3.0000000000000001", "3e1", "null")) {
            assertThatThrownBy(() -> SourceMapUtils.of(format.formatted(version))).isInstanceOf(IllegalArgumentException.class);
        }
    }
}
