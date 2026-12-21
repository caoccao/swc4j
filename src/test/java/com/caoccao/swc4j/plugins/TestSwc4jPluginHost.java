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
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.ast.miscs.Swc4jAstTplElement;
import com.caoccao.swc4j.ast.program.Swc4jAstScript;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsLitType;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitor;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitorResponse;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jParseMode;
import com.caoccao.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.options.Swc4jJsxRuntimeOption;
import com.caoccao.swc4j.options.Swc4jParseOptions;
import com.caoccao.swc4j.options.Swc4jTransformOptions;
import com.caoccao.swc4j.options.Swc4jTranspileOptions;
import com.caoccao.swc4j.outputs.Swc4jParseOutput;
import com.caoccao.swc4j.outputs.Swc4jTransformOutput;
import com.caoccao.swc4j.outputs.Swc4jTranspileOutput;
import com.caoccao.swc4j.span.Swc4jSpan;
import com.caoccao.swc4j.utils.SimpleList;
import com.caoccao.swc4j.utils.SourceMapUtils;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.Test;

import java.util.concurrent.atomic.AtomicReference;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.fail;


public class TestSwc4jPluginHost extends BaseTestSuite {
    protected void assertLocations(String code, String map) {
        var decoded = SourceMapUtils.of(map);
        assertThat(decoded.getSourceContents().get(0)).startsWith("\uFEFFconst x");
        assertThat(decoded.getNode(0, 0).originalPosition.column).isEqualTo(1);
        String[] lines = code.split("\n");
        int line = lines.length - 1;
        int column = lines[line].indexOf("y(x)");
        assertThat(column).isNotNegative();
        var call = decoded.getNode(line, column).originalPosition;
        assertThat(call.line).isEqualTo(1);
        assertThat(call.column).isZero();
        var argument = decoded.getNode(line, column + 2).originalPosition;
        assertThat(argument.line).isEqualTo(1);
        assertThat(argument.column).isEqualTo(2);
    }

    @Test
    public void testAsciiJsxNamesAndRawText() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.Tsx).setAsciiOnly(true).setKeepComments(true).setSourceMap(Swc4jSourceMapOption.None);
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.Tsx).setCaptureAst(true);
        for (boolean minify : new boolean[]{true, false}) {
            transform.setMinify(minify);
            var code = swc4j.transform("<div data-中文=\"x\" é=\"é\" a:名={read()} 标记>é</div>", transform).getCode();
            assertThat(code.chars().allMatch(c -> c < 128)).as(code).isTrue();
            assertThat(code).containsOnlyOnce("read()");
            var program = swc4j.parse(code, parse).getProgram();
            assertThat(program.find(Swc4jAstStr.class)).extracting(Swc4jAstStr::getValue).containsExactly("data-中文", "x", "é", "é", "a:名", "标记");
            var raw = swc4j.transform("const result = tag`é`; /* é */", transform).getCode();
            assertThat(raw).contains("`é`", "/* é */");
            assertThat(swc4j.parse(raw, parse).getProgram().find(Swc4jAstTplElement.class).get(0).getRaw()).isEqualTo("é");
        }
    }

    @Test
    public void testAsciiJsxSequenceAttribute() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.Jsx).setAsciiOnly(true).setSourceMap(Swc4jSourceMapOption.None);
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.Jsx).setCaptureAst(true);
        for (boolean minify : new boolean[]{true, false}) {
            for (String last : new String[]{"b", "b()"}) {
                String output = swc4j.transform("<X é={a(), " + last + "}/>", transform.setMinify(minify)).getCode();
                assertThat(output.replace(" ", "")).contains("(a()," + last + ")");
                assertThat(swc4j.parse(output, parse).getProgram()).isNotNull();
            }
        }
    }

    @Test
    public void testAsciiJsxTagAndKeyOrder() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.Tsx).setAsciiOnly(true).setSourceMap(Swc4jSourceMapOption.None);
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.Tsx).setCaptureAst(true);
        for (boolean minify : new boolean[]{true, false}) {
            transform.setMinify(minify);
            for (String tag : new String[]{"<A.é/>", "<svg:é/>", "<é:icon/>", "<A.é.B></A.é.B>", "<é></é>"}) {
                Assertions.assertThatThrownBy(() -> swc4j.transform("const v = " + tag, transform)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("non-ASCII JSX tag name").hasMessageContaining(":1:12");
            }
            Assertions.assertThatThrownBy(() -> swc4j.transform("<div é='hi' key={f('k')} title={f('t')}>{f('c')}</div>", transform)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("evaluation order").hasMessageContaining(":1:6");
            for (String attrs : new String[]{"key={f('k')} é={f('a')}", "é={f('a')} {...props} key={f('k')}", "{...props} é={f('a')} key={f('k')}"}) {
                String output = swc4j.transform("<A.B " + attrs + " title={f('t')}>{f('c')}</A.B>", transform).getCode();
                assertThat(output.chars().allMatch(c -> c < 128)).as(output).isTrue();
                assertThat(swc4j.parse(output, parse).getProgram()).isNotNull();
            }
        }
    }

    @Test
    public void testGeneratedMapLineTerminators() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.JavaScript).setMinify(false).setSourceMap(Swc4jSourceMapOption.Separate);
        var transpile = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.JavaScript).setSourceMap(Swc4jSourceMapOption.Separate);
        for (String newline : new String[]{"\n", "\r", "\r\n", "\u2028", "\u2029"}) {
            String input = "const a = tag`😀x" + newline + "y`;\nfoo(a);";
            var js = swc4j.transform(input, transform);
            var ts = swc4j.transpile(input, transpile);
            for (String map : new String[]{js.getSourceMap(), ts.getSourceMap()}) {
                var decoded = SourceMapUtils.of(map);
                assertThat(decoded.getSourceContents()).containsExactly(input);
                var node = decoded.getNode(2, 0);
                assertThat(node).as(map).isNotNull();
                assertThat(node.originalPosition.line).isEqualTo(2);
                assertThat(node.originalPosition.column).isZero();
            }
            if (newline.equals("\u2028") || newline.equals("\u2029")) {
                assertThat(js.getCode()).contains("tag`😀x" + newline + "y`");
                assertThat(ts.getCode()).contains("tag`😀x" + newline + "y`");
            }
        }
    }

    @Test
    public void testJsxDevelopmentLocations() throws Swc4jCoreException {
        var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Tsx).setJsx(Swc4jJsxRuntimeOption.Automatic(true, "preact")).setSourceMap(Swc4jSourceMapOption.Separate);
        for (String newline : new String[]{"\n", "\r", "\r\n", "\u2028", "\u2029"}) {
            String input = "const a = 1;" + newline + "const x=<div/>;";
            var output = swc4j.transpile(input, options);
            assertThat(output.getCode()).contains("lineNumber: 2", "columnNumber: 9");
            var decoded = SourceMapUtils.of(output.getSourceMap());
            assertThat(decoded.getSourceContents()).containsExactly(input);
            String line = output.getCode().split("\n")[2];
            var node = decoded.getNode(2, line.indexOf("_jsxDEV"));
            assertThat(node.originalPosition.line).isEqualTo(1);
            assertThat(node.originalPosition.column).isEqualTo(8);
        }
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
    public void testParseUnpairedSource() throws Swc4jCoreException {
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.JavaScript).setCaptureAst(true).setCaptureTokens(true);
        for (char unit : new char[]{0xD800, 0xDFFF}) {
            String input = "'😀" + unit + "'; b();";
            Assertions.assertThatThrownBy(() -> swc4j.parse(input, parse)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("UTF-16 offset 3");
            Assertions.assertThatThrownBy(() -> swc4j.transform(input, new Swc4jTransformOptions())).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("UTF-16 offset 3");
            Assertions.assertThatThrownBy(() -> swc4j.transpile(input, new Swc4jTranspileOptions())).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("UTF-16 offset 3");
        }
        for (String input : new String[]{"'😀'; b();", "'\\ud800'; b();", "'\\udfff'; b();"}) {
            var output = swc4j.parse(input, parse);
            assertThat(output.getSourceText()).isEqualTo(input);
            var span = output.getProgram().as(Swc4jAstScript.class).getBody().get(1).getSpan();
            assertThat(input.substring(span.getStart(), span.getEnd())).isEqualTo("b();");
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
    public void testPluginJsxAttributes() throws Swc4jCoreException {
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.Jsx).setCaptureAst(true);
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.Jsx).setSourceMap(Swc4jSourceMapOption.None);
        var transpile = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Jsx).setSourceMap(Swc4jSourceMapOption.None);
        String code = "<p title=\"old\"/>";
        for (String value : new String[]{"&amp;", "'\"\\\n", "é😀"}) {
            for (String raw : new String[]{null, "\"" + value.replace("&", "&amp;").replace("\"", "&quot;") + "\""}) {
                ISwc4jPluginHost edit = program -> {
                    program.find(Swc4jAstStr.class).get(0).setValue(value).setRaw(raw);
                    return true;
                };
                for (String output : new String[]{
                        swc4j.transform(code, transform.setMinify(false).setPluginHost(edit)).getCode(),
                        swc4j.transform(code, transform.setMinify(true)).getCode(),
                        swc4j.transpile(code, transpile.setPluginHost(edit)).getCode()}) {
                    assertThat(swc4j.parse(output, parse).getProgram().find(Swc4jAstStr.class).get(0).getValue()).isEqualTo(value);
                }
            }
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
    public void testPluginLiteralEdits() throws Swc4jCoreException {
        String code = "f('\\x61', 0xFF, tag`a`, <C>a</C>);";
        String cooked = "b`\\${x}\r";
        String text = "b&<>{}\\u0061" + (char) 0xD800;
        ISwc4jPluginHost plugin = program -> {
            program.find(Swc4jAstStr.class).get(0).setValue("b").setRaw(null);
            program.find(Swc4jAstNumber.class).get(0).setValue(9).setRaw("0x9");
            program.find(Swc4jAstTplElement.class).get(0).setCooked(cooked).setRaw("b\\`\\\\\\${x}\\r");
            program.find(Swc4jAstJsxText.class).get(0).setValue(text).setRaw("b&amp;&lt;&gt;&#123;&#125;&#92;u0061&#55296;");
            return true;
        };
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.Tsx).setSourceMap(Swc4jSourceMapOption.None);
        var transpile = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.Tsx).setSourceMap(Swc4jSourceMapOption.None).setPluginHost(plugin);
        assertThat(swc4j.transform(code, transform.setMinify(false).setPluginHost(program -> true)).getCode()).contains("'\\x61'", "0xFF", "tag`a`", "<C>a</C>");
        transform.setPluginHost(plugin);
        for (String output : new String[]{
                swc4j.transform(code, transform.setParseMode(Swc4jParseMode.Script)).getCode(),
                swc4j.transform(code, transform.setParseMode(Swc4jParseMode.Module).setMinify(true)).getCode(),
                swc4j.transpile(code, transpile.setParseMode(Swc4jParseMode.Program)).getCode()}) {
            var program = swc4j.parse(output, new Swc4jParseOptions().setMediaType(Swc4jMediaType.Tsx).setCaptureAst(true)).getProgram();
            assertThat(program.find(Swc4jAstStr.class).get(0).getValue()).isEqualTo("b");
            assertThat(program.find(Swc4jAstNumber.class).get(0).getValue()).isEqualTo(9);
            assertThat(program.find(Swc4jAstTplElement.class).get(0).getCooked()).contains(cooked);
            assertThat(program.find(Swc4jAstJsxText.class).get(0).getValue()).isEqualTo(text);
        }
        transform.setPluginHost(program -> {
            program.find(Swc4jAstTplElement.class).get(0).setCooked("b").setRaw("\\x62");
            return true;
        });
        assertThat(swc4j.transform(code, transform).getCode()).contains("tag`\\x62`");
    }

    @Test
    public void testPluginLiteralRawValues() throws Swc4jCoreException {
        String code = "f('\\x61', 0xFF, tag`\\x61`, <C>&#97;</C>);";
        for (Swc4jParseMode mode : Swc4jParseMode.values()) {
            var options = new Swc4jParseOptions()
                    .setCaptureAst(true)
                    .setMediaType(Swc4jMediaType.Tsx)
                    .setParseMode(mode)
                    .setPluginHost(program -> {
                        program.find(Swc4jAstStr.class).get(0).setValue("b");
                        program.find(Swc4jAstNumber.class).get(0).setValue(9);
                        program.find(Swc4jAstTplElement.class).get(0).setCooked("b");
                        program.find(Swc4jAstJsxText.class).get(0).setValue("b&<>{}");
                        return true;
                    });
            var program = swc4j.parse(code, options).getProgram();
            var string = program.find(Swc4jAstStr.class).get(0);
            assertThat(string.getValue()).isEqualTo("b");
            assertThat(string.getRaw()).contains("'\\x61'");
            var number = program.find(Swc4jAstNumber.class).get(0);
            assertThat(number.getValue()).isEqualTo(9);
            assertThat(number.getRaw()).contains("0xFF");
            var template = program.find(Swc4jAstTplElement.class).get(0);
            assertThat(template.getCooked()).contains("b");
            assertThat(template.getRaw()).isEqualTo("\\x61");
            var text = program.find(Swc4jAstJsxText.class).get(0);
            assertThat(text.getValue()).isEqualTo("b&<>{}");
            assertThat(text.getRaw()).isEqualTo("&#97;");
        }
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
            assertLocations(js.getCode(), js.getSourceMap());
            assertLocations(ts.getCode(), ts.getSourceMap());
        }
        Assertions.assertThatThrownBy(() -> swc4j.transpile("let a=1n; \n export = a; export = 2;", transpile))
                .isInstanceOf(Swc4jCoreException.class).hasMessageContaining(":2:14");
    }

    @Test
    public void testPluginNegativeNumbers() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.JavaScript).setSourceMap(Swc4jSourceMapOption.None);
        var transpile = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.JavaScript).setSourceMap(Swc4jSourceMapOption.None);
        for (double value : new double[]{-2, -0.0, Double.NEGATIVE_INFINITY}) {
            ISwc4jPluginHost edit = program -> {
                program.find(Swc4jAstNumber.class).get(0).setValue(value).setRaw(null);
                return true;
            };
            for (String code : new String[]{"2 ** 3;", "let a = { 2: 3 };", "class A { 2() { return 3; } }"}) {
                for (String output : new String[]{
                        swc4j.transform(code, transform.setPluginHost(edit).setMinify(false)).getCode(),
                        swc4j.transform(code, transform.setMinify(true)).getCode(),
                        swc4j.transpile(code, transpile.setPluginHost(edit)).getCode()}) {
                    swc4j.parse(output, new Swc4jParseOptions().setMediaType(Swc4jMediaType.JavaScript));
                    if (code.startsWith("2")) {
                        assertThat(output).startsWith("(-").contains("**");
                    } else {
                        String key = value == 0 ? "0" : value == -2 ? "-2" : "-Infinity";
                        assertThat(output).contains("\"" + key + "\"");
                    }
                }
            }
        }
    }

    @Test
    public void testPluginNumericLiteralTypes() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.TypeScript).setSourceMap(Swc4jSourceMapOption.None);
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.TypeScript).setCaptureAst(true);
        for (double value : new double[]{Double.NEGATIVE_INFINITY, Double.POSITIVE_INFINITY, Double.NaN}) {
            transform.setPluginHost(program -> {
                program.find(Swc4jAstNumber.class).get(0).setValue(value).setRaw(null);
                return true;
            });
            for (boolean minify : new boolean[]{true, false}) {
                transform.setMinify(minify);
                if (Double.isNaN(value)) {
                    Assertions.assertThatThrownBy(() -> swc4j.transform("type U = 2;", transform)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("NaN").hasMessageContaining("literal type");
                } else {
                    String output = swc4j.transform("type U = 2;", transform).getCode();
                    var literal = swc4j.parse(output, parse).getProgram().find(Swc4jAstTsLitType.class).get(0).getLit();
                    assertThat(literal).as(output).isInstanceOf(Swc4jAstNumber.class);
                    assertThat(((Swc4jAstNumber) literal).getValue()).isEqualTo(value);
                }
            }
        }
    }

    @Test
    public void testPluginNumericSignatureKeys() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.TypeScript).setSourceMap(Swc4jSourceMapOption.None);
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.TypeScript).setCaptureAst(true);
        for (double value : new double[]{-2, -0.0, Double.NEGATIVE_INFINITY, Double.POSITIVE_INFINITY, Double.NaN}) {
            String name = value == 0 ? "0" : value == -2 ? "-2" : Double.toString(value);
            transform.setPluginHost(program -> {
                for (var n : program.find(Swc4jAstNumber.class)) {
                    n.setValue(value).setRaw(null);
                }
                return true;
            });
            for (boolean minify : new boolean[]{true, false}) {
                transform.setMinify(minify);
                for (String member : new String[]{"2: string", "2(): void", "get 2(): number", "set 2(v: number)", "[2]: string"}) {
                    var code = swc4j.transform("type T = { " + member + " }", transform).getCode();
                    var program = swc4j.parse(code, parse).getProgram();
                    if (member.startsWith("[")) {
                        assertThat(code).contains("[");
                        assertThat(program.find(Swc4jAstStr.class)).isEmpty();
                    } else {
                        assertThat(program.find(Swc4jAstStr.class)).extracting(Swc4jAstStr::getValue).containsExactly(name);
                    }
                }
            }
        }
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
    public void testSourceMapDirectives() throws Swc4jCoreException {
        String code = "const a = 1; // keep\n//# sourceMappingURL=old.map";
        for (Swc4jSourceMapOption mode : Swc4jSourceMapOption.values()) {
            var js = swc4j.transform(code, new Swc4jTransformOptions().setKeepComments(true).setSourceMap(mode));
            var ts = swc4j.transpile(code, new Swc4jTranspileOptions().setKeepComments(true).setCaptureComments(true).setSourceMap(mode));
            for (String output : new String[]{js.getCode(), ts.getCode()}) {
                assertThat(output).contains("// keep").doesNotContain("old.map");
                assertThat(output.split("sourceMappingURL=", -1)).hasSize(mode == Swc4jSourceMapOption.Inline ? 2 : 1);
            }
            assertThat(ts.getComments().getComments().get(1).getText()).contains("old.map");
            if (mode == Swc4jSourceMapOption.Separate) {
                assertThat(ts.getSourceMap()).contains("old.map");
                assertThat(js.getSourceMap()).contains("old.map");
            }
        }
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
    public void testTransformJsxStrings() throws Swc4jCoreException {
        String code = "let x=<p a=\"&apos;&quot;\" b=\"&amp;amp;\" c='a\\b\nc' d=\"é😀\">é😀 &amp;</p>;";
        var parse = new Swc4jParseOptions().setMediaType(Swc4jMediaType.Jsx).setCaptureAst(true);
        var transform = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.Jsx).setSourceMap(Swc4jSourceMapOption.None);
        for (boolean minify : new boolean[]{true, false}) {
            for (boolean ascii : new boolean[]{true, false}) {
                String output = swc4j.transform(code, transform.setMinify(minify).setAsciiOnly(ascii)).getCode();
                if (ascii) {
                    assertThat(output.chars().allMatch(c -> c < 128)).isTrue();
                }
                var ast = swc4j.parse(output, parse).getProgram();
                assertThat(ast.find(Swc4jAstStr.class)).extracting(Swc4jAstStr::getValue).containsExactly("'\"", "&amp;", "a\\b\nc", "é😀");
                assertThat(ast.find(Swc4jAstJsxText.class).get(0).getValue()).isEqualTo("é😀 &");
            }
        }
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
    public void testTransformOverflowSignatureKeys() throws Swc4jCoreException {
        var transform = new Swc4jTransformOptions().setSourceMap(Swc4jSourceMapOption.None);
        var parse = new Swc4jParseOptions().setCaptureAst(true);
        for (var media : new Swc4jMediaType[]{Swc4jMediaType.TypeScript, Swc4jMediaType.Tsx}) {
            transform.setMediaType(media);
            parse.setMediaType(media);
            for (boolean minify : new boolean[]{true, false}) {
                String input = "type T = { 1e999: number; 1e999(): void; get 1e999(): number; set 1e999(v: number); [1e999]: number };";
                String output = swc4j.transform(input, transform.setMinify(minify)).getCode();
                var program = swc4j.parse(output, parse).getProgram();
                assertThat(program.find(Swc4jAstStr.class)).extracting(Swc4jAstStr::getValue).containsExactly("Infinity", "Infinity", "Infinity", "Infinity");
                assertThat(output).contains("[");
            }
        }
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
