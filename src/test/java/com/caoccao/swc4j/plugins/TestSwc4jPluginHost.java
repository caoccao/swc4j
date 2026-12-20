/*
 * Copyright (c) 2024-2026. caoccao.com Sam Cao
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

package com.caoccao.swc4j.plugins;

import com.caoccao.swc4j.BaseTestSuite;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstBigInt;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstJsxText;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.miscs.Swc4jAstTplElement;
import com.caoccao.swc4j.ast.program.Swc4jAstScript;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitor;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitorResponse;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jParseMode;
import com.caoccao.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.options.Swc4jParseOptions;
import com.caoccao.swc4j.options.Swc4jTransformOptions;
import com.caoccao.swc4j.options.Swc4jTranspileOptions;
import com.caoccao.swc4j.outputs.Swc4jParseOutput;
import com.caoccao.swc4j.outputs.Swc4jTransformOutput;
import com.caoccao.swc4j.outputs.Swc4jTranspileOutput;
import com.caoccao.swc4j.span.Swc4jSpan;
import com.caoccao.swc4j.utils.SimpleList;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.Test;

import java.util.concurrent.atomic.AtomicReference;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.fail;


public class TestSwc4jPluginHost extends BaseTestSuite {
    // Decode the original line and UTF-16 column deltas from source map segments.
    protected void assertLocations(String map) {
        String mappings = map.split("\"mappings\":\"")[1].split("\"")[0];
        int line = 0;
        int column = 0;
        boolean foundCall = false;
        String alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        String[] segments = mappings.split("[;,]");
        for (int i = 0; i < segments.length; i++) {
            String segment = segments[i];
            int field = 0;
            int value = 0;
            int shift = 0;
            for (char c : segment.toCharArray()) {
                int digit = alphabet.indexOf(c);
                value |= (digit & 31) << shift;
                shift += 5;
                if (digit < 32) {
                    int delta = (value >>> 1) * ((value & 1) == 0 ? 1 : -1);
                    if (field == 2) {
                        line += delta;
                    } else if (field == 3) {
                        column += delta;
                    }
                    ++field;
                    shift = value = 0;
                }
            }
            if (i == 0) {
                assertThat(column).isEqualTo(1);
            }
            if (line == 1 && column == 0) {
                foundCall = true;
            }
        }
        assertThat(foundCall).as(map).isTrue();
        assertThat(line).isEqualTo(1);
        assertThat(column).as(map).isEqualTo(2); // x in y(x)
    }

    @Test
    public void testParseModuleCount() {
        String code = "import a from 'a';";
        SimpleList.of(jsProgramParseOptions, jsModuleParseOptions).forEach(options -> {
            try {
                Swc4jPluginCounter pluginCounter = new Swc4jPluginCounter();
                Swc4jParseOutput output = swc4j.parse(code, options
                        .setPluginHost(new Swc4jPluginHost().add(pluginCounter)));
                assertThat(output).isNotNull();
                assertThat(pluginCounter.getModuleCount()).isEqualTo(1);
                assertThat(pluginCounter.getScriptCount()).isEqualTo(0);
                assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
            } catch (Swc4jCoreException e) {
                fail(e);
            }
        });
    }

    @Test
    public void testParseScriptCount() {
        String code = "1 + 1";
        SimpleList.of(jsProgramParseOptions, jsScriptParseOptions).forEach(options -> {
            try {
                Swc4jPluginCounter pluginCounter = new Swc4jPluginCounter();
                Swc4jParseOutput output = swc4j.parse(code, options
                        .setPluginHost(new Swc4jPluginHost().add(pluginCounter)));
                assertThat(output).isNotNull();
                assertThat(pluginCounter.getModuleCount()).isEqualTo(0);
                assertThat(pluginCounter.getScriptCount()).isEqualTo(1);
                assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Script);
            } catch (Swc4jCoreException e) {
                fail(e);
            }
        });
    }

    @Test
    public void testParseSpansWithByteOrderMark() throws Swc4jCoreException {
        // The plugin receives the spans of the text without the byte order mark, as the output does.
        String code = "\uFEFFx();";
        for (Swc4jParseMode parseMode : Swc4jParseMode.values()) {
            for (boolean modified : new boolean[]{false, true}) {
                AtomicReference<Swc4jSpan> pluginSpan = new AtomicReference<>();
                Swc4jParseOptions options = new Swc4jParseOptions()
                        .setMediaType(Swc4jMediaType.JavaScript)
                        .setParseMode(parseMode)
                        .setCaptureAst(true)
                        .setPluginHost(program -> {
                            pluginSpan.set(program.getSpan());
                            return modified;
                        });
                Swc4jParseOutput output = swc4j.parse(code, options);
                assertThat(pluginSpan.get().getStart()).as(parseMode.name()).isEqualTo(0);
                assertThat(pluginSpan.get().getEnd()).as(parseMode.name()).isEqualTo(4);
                assertThat(output.getProgram().getSpan().getStart()).as(parseMode.name()).isEqualTo(0);
                assertThat(output.getProgram().getSpan().getEnd()).as(parseMode.name()).isEqualTo(4);
            }
        }
    }

    @Test
    public void testParseWithException() {
        String code = "1 + 1";
        try {
            Swc4jAstVisitor visitor = new Swc4jAstVisitor() {
                @Override
                public Swc4jAstVisitorResponse visitScript(Swc4jAstScript node) {
                    throw new RuntimeException("Test");
                }
            };
            swc4j.parse(code, jsScriptParseOptions
                    .setPluginHost(new Swc4jPluginHost().add(new Swc4jPluginVisitors(SimpleList.of(visitor)))));
            fail("Failed to throw exception.");
        } catch (Swc4jCoreException e) {
            assertThat(e.getMessage()).isEqualTo("Couldn't call boolean process() because Java exception was thrown");
            assertThat(e.getCause()).isInstanceOf(RuntimeException.class);
            assertThat(e.getCause().getMessage()).isEqualTo("Test");
        }
    }

    @Test
    public void testPluginJsxTextUnits() throws Swc4jCoreException {
        String code = "<C>&#xD800;a&#xDC00;&#x1F600;&#xFFFD;</C>";
        String expected = "\ud800a\udc00\ud83d\ude00\ufffd";
        var options = new Swc4jParseOptions().setMediaType(Swc4jMediaType.Jsx).setCaptureAst(true).setPluginHost(program -> {
            assertThat(program.find(Swc4jAstJsxText.class).get(0).getValue()).isEqualTo(expected);
            return true;
        });
        var result = swc4j.parse(code, options);
        assertThat(result.getProgram().find(Swc4jAstJsxText.class).get(0).getValue()).isEqualTo(expected);
    }

    @Test
    public void testPluginLocations() throws Swc4jCoreException {
        ISwc4jPluginHost plugin = program -> {
            program.find(Swc4jAstBigInt.class).get(0).setRaw("3n");
            return true;
        };
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.JavaScript).setMinify(false).setKeepComments(true).setSourceMap(Swc4jSourceMapOption.Separate).setPluginHost(plugin);
        var transpile = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript).setKeepComments(true).setSourceMap(Swc4jSourceMapOption.Separate).setPluginHost(plugin);
        for (String newline : new String[]{"\n", "\r", "\r\n", "\u2028", "\u2029"}) {
            String code = "\uFEFF\uFEFFconst x = ['😀', 1n]; // keep" + newline + "y(x);";
            var js = swc4j.transform(code, transform);
            var ts = swc4j.transpile(code, transpile);
            assertThat(js.getCode()).contains("3n", "// keep", "y(x)");
            assertThat(ts.getCode()).contains("3n", "// keep", "y(x)");
            for (String map : new String[]{js.getSourceMap(), ts.getSourceMap()}) {
                assertThat(map).contains("\uFEFFconst x", "// keep");
                assertLocations(map);
            }
        }
        Assertions.assertThatThrownBy(() -> swc4j.transpile("let a=1n; \n export = a; export = 2;", transpile))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining(":2:14");
    }

    @Test
    public void testPluginStringUnits() throws Swc4jCoreException {
        String literal = "\\ud800a\\udfff\\ud83d\\ude00\\ufffd\\0";
        String code = "['" + literal + "', `" + literal + "`, 0n];";
        String expected = "\ud800a\udfff\ud83d\ude00\ufffd\0";
        ISwc4jPluginHost plugin = program -> {
            assertThat(program.find(Swc4jAstStr.class).get(0).getValue()).isEqualTo(expected);
            assertThat(program.find(Swc4jAstTplElement.class).get(0).getCooked()).contains(expected);
            program.find(Swc4jAstBigInt.class).get(0).setRaw("2n");
            return true;
        };
        var options = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.JavaScript).setSourceMap(Swc4jSourceMapOption.None);
        String output = swc4j.transform(code, options.setPluginHost(plugin)).getCode();
        assertThat(output).contains("2n");
        var parsed = swc4j.parse(output, new Swc4jParseOptions().setCaptureAst(true)).getProgram();
        assertThat(parsed.find(Swc4jAstStr.class).get(0).getValue()).isEqualTo(expected);
        assertThat(parsed.find(Swc4jAstTplElement.class).get(0).getCooked()).contains(expected);
    }

    @Test
    public void testTransformBigIntsWithPlugin() throws Swc4jCoreException {
        // A plugin that changes nothing keeps the value of every BigInt, in every radix.
        String code = "0xFFn; 0b101n; 0o77n; 1_000n; 0XAn;";
        Swc4jTransformOptions options = new Swc4jTransformOptions()
                .setMediaType(Swc4jMediaType.JavaScript)
                .setSourceMap(Swc4jSourceMapOption.None);
        String expected = swc4j.transform(code, options).getCode();
        assertThat(expected).contains("255n").contains("5n").contains("63n").contains("1000n").contains("10n");
        assertThat(swc4j.transform(code, options.setPluginHost(program -> true)).getCode()).isEqualTo(expected);
    }

    @Test
    public void testTransformModuleCount() {
        String code = "import a from 'a'; a + 1;";
        String expectedCode = "import a from\"a\";a+1;";
        SimpleList.of(jsProgramTransformOptions, jsModuleTransformOptions).forEach(options -> {
            try {
                Swc4jPluginCounter pluginCounter = new Swc4jPluginCounter();
                Swc4jTransformOutput output = swc4j.transform(code, options
                        .setInlineSources(false)
                        .setSourceMap(Swc4jSourceMapOption.None)
                        .setPluginHost(new Swc4jPluginHost().add(pluginCounter)));
                assertThat(output).isNotNull();
                assertThat(output.getCode()).isEqualTo(expectedCode);
                assertThat(pluginCounter.getModuleCount()).isEqualTo(1);
                assertThat(pluginCounter.getScriptCount()).isEqualTo(0);
                assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
            } catch (Swc4jCoreException e) {
                fail(e);
            }
        });
    }

    @Test
    public void testTransformScriptCount() {
        String code = "a + 1;";
        String expectedCode = "a+1;";
        SimpleList.of(jsProgramTransformOptions, jsScriptTransformOptions).forEach(options -> {
            try {
                Swc4jPluginCounter pluginCounter = new Swc4jPluginCounter();
                Swc4jTransformOutput output = swc4j.transform(code, options
                        .setInlineSources(false)
                        .setSourceMap(Swc4jSourceMapOption.None)
                        .setPluginHost(new Swc4jPluginHost().add(pluginCounter)));
                assertThat(output).isNotNull();
                assertThat(output.getCode()).isEqualTo(expectedCode);
                assertThat(pluginCounter.getModuleCount()).isEqualTo(0);
                assertThat(pluginCounter.getScriptCount()).isEqualTo(1);
                assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Script);
            } catch (Swc4jCoreException e) {
                fail(e);
            }
        });
    }

    @Test
    public void testTransformWithException() {
        String code = "1 + 1";
        try {
            Swc4jAstVisitor visitor = new Swc4jAstVisitor() {
                @Override
                public Swc4jAstVisitorResponse visitScript(Swc4jAstScript node) {
                    throw new RuntimeException("Test");
                }
            };
            swc4j.transform(code, jsScriptTransformOptions
                    .setPluginHost(new Swc4jPluginHost().add(new Swc4jPluginVisitors(SimpleList.of(visitor)))));
            fail("Failed to throw exception.");
        } catch (Swc4jCoreException e) {
            assertThat(e.getMessage()).isEqualTo("Couldn't call boolean process() because Java exception was thrown");
            assertThat(e.getCause()).isInstanceOf(RuntimeException.class);
            assertThat(e.getCause().getMessage()).isEqualTo("Test");
        }
    }

    @Test
    public void testTranspileModuleCount() {
        String code = "import a from 'a'; a + 1;";
        String expectedCode = "import a from 'a';\na + 1;\n";
        SimpleList.of(jsProgramTranspileOptions, jsModuleTranspileOptions).forEach(options -> {
            try {
                Swc4jPluginCounter pluginCounter = new Swc4jPluginCounter();
                Swc4jTranspileOutput output = swc4j.transpile(code, options
                        .setInlineSources(false)
                        .setSourceMap(Swc4jSourceMapOption.None)
                        .setPluginHost(new Swc4jPluginHost().add(pluginCounter)));
                assertThat(output).isNotNull();
                assertThat(output.getCode()).isEqualTo(expectedCode);
                assertThat(pluginCounter.getModuleCount()).isEqualTo(1);
                assertThat(pluginCounter.getScriptCount()).isEqualTo(0);
                assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Module);
            } catch (Swc4jCoreException e) {
                fail(e);
            }
        });
    }

    @Test
    public void testTranspileScriptCount() {
        String code = "a + 1;";
        String expectedCode = "a + 1;\n";
        SimpleList.of(jsProgramTranspileOptions, jsScriptTranspileOptions).forEach(options -> {
            try {
                Swc4jPluginCounter pluginCounter = new Swc4jPluginCounter();
                Swc4jTranspileOutput output = swc4j.transpile(code, options
                        .setInlineSources(false)
                        .setSourceMap(Swc4jSourceMapOption.None)
                        .setPluginHost(new Swc4jPluginHost().add(pluginCounter)));
                assertThat(output).isNotNull();
                assertThat(output.getCode()).isEqualTo(expectedCode);
                assertThat(pluginCounter.getModuleCount()).isEqualTo(0);
                assertThat(pluginCounter.getScriptCount()).isEqualTo(1);
                assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Script);
            } catch (Swc4jCoreException e) {
                fail(e);
            }
        });
    }

    @Test
    public void testTranspileWithException() {
        String code = "1 + 1";
        try {
            Swc4jAstVisitor visitor = new Swc4jAstVisitor() {
                @Override
                public Swc4jAstVisitorResponse visitScript(Swc4jAstScript node) {
                    throw new RuntimeException("Test");
                }
            };
            swc4j.transpile(code, jsScriptTranspileOptions
                    .setPluginHost(new Swc4jPluginHost().add(new Swc4jPluginVisitors(SimpleList.of(visitor)))));
            fail("Failed to throw exception.");
        } catch (Swc4jCoreException e) {
            assertThat(e.getMessage()).isEqualTo("Couldn't call boolean process() because Java exception was thrown");
            assertThat(e.getCause()).isInstanceOf(RuntimeException.class);
            assertThat(e.getCause().getMessage()).isEqualTo("Test");
        }
    }
}
