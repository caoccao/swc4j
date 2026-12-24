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

package com.caoccao.swc4j.ast.expr.lit;

import com.caoccao.swc4j.ast.BaseTestSuiteSwc4jAst;
import com.caoccao.swc4j.ast.enums.Swc4jAstBigIntSign;
import com.caoccao.swc4j.ast.enums.Swc4jAstType;
import com.caoccao.swc4j.ast.enums.Swc4jAstUnaryOp;
import com.caoccao.swc4j.ast.expr.Swc4jAstUnaryExpr;
import com.caoccao.swc4j.ast.program.Swc4jAstScript;
import com.caoccao.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jSourceMapOption;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.options.Swc4jParseOptions;
import com.caoccao.swc4j.options.Swc4jTransformOptions;
import com.caoccao.swc4j.options.Swc4jTranspileOptions;
import com.caoccao.swc4j.outputs.Swc4jParseOutput;
import com.caoccao.swc4j.plugins.ISwc4jPluginHost;
import com.caoccao.swc4j.utils.BigIntUtils;
import com.caoccao.swc4j.utils.SimpleList;
import com.caoccao.swc4j.utils.SimpleMap;
import org.junit.jupiter.api.Test;

import java.math.BigInteger;
import java.util.List;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;


public class TestSwc4jAstBigInt extends BaseTestSuiteSwc4jAst {
    @Test
    public void testAfterHtmlComment() throws Swc4jCoreException {
        // The span includes the comment, but the raw text does not.
        String code = "<!--c\n/*/ d */0xFFn";
        for (boolean captureTokens : new boolean[]{false, true}) {
            Swc4jParseOutput output = swc4j.parse(code, jsScriptParseOptions.setCaptureTokens(captureTokens));
            Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
            Swc4jAstExprStmt exprStmt = script.getBody().get(0).as(Swc4jAstExprStmt.class);
            Swc4jAstBigInt bigInt = assertAst(
                    exprStmt, exprStmt.getExpr().as(Swc4jAstBigInt.class), Swc4jAstType.BigInt, 0, 19);
            assertThat(bigInt.getRaw().get()).isEqualTo("0xFFn");
            assertThat(bigInt.getValue()).isEqualTo(BigInteger.valueOf(255));
        }
    }

    @Test
    public void testExtraLongNumber() throws Swc4jCoreException {
        String code = "1234567890123456789012345678901234567890n";
        Swc4jParseOutput output = swc4j.parse(code, tsScriptParseOptions);
        Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
        Swc4jAstExprStmt exprStmt = assertAst(
                script, script.getBody().get(0).as(Swc4jAstExprStmt.class), Swc4jAstType.ExprStmt, 0, 41);
        Swc4jAstBigInt bigInt = assertAst(
                exprStmt, exprStmt.getExpr().as(Swc4jAstBigInt.class), Swc4jAstType.BigInt, 0, 41);
        assertThat(bigInt.getRaw().get()).isEqualTo("1234567890123456789012345678901234567890n");
        assertThat(bigInt.getValue().toString()).isEqualTo("1234567890123456789012345678901234567890");
        assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.Plus);
        assertSpan(code, script);
    }

    @Test
    public void testMalformedSeparator() {
        for (String code : List.of("1__2n", "1_n")) {
            for (boolean ast : new boolean[]{true, false}) {
                for (boolean tokens : new boolean[]{true, false}) {
                    var options = new Swc4jParseOptions().setMediaType(Swc4jMediaType.JavaScript).setCaptureAst(ast).setCaptureTokens(tokens);
                    assertThatThrownBy(() -> swc4j.parse(code, options)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("separator");
                    options.setPluginHost(program -> { throw new AssertionError("Invalid literal reached plugin"); });
                    assertThatThrownBy(() -> swc4j.parse(code, options)).isInstanceOf(Swc4jCoreException.class).hasMessageContaining("separator");
                }
            }
            assertThatThrownBy(() -> swc4j.transpile(code, new Swc4jTranspileOptions())).isInstanceOf(Swc4jCoreException.class);
        }
    }

    @Test
    public void testNegativeLiteralType() throws Swc4jCoreException {
        // SWC stores the minus sign of a literal type in the literal itself. The value does not have it, and zero has no sign.
        for (String raw : List.of("-1n", "-0n", "-0x1Fn", "-1_0n", "-0b11n", "-1234567890123456789012345678901234567890n")) {
            String code = "let a: " + raw + " | 1n;";
            for (boolean captureTokens : new boolean[]{false, true}) {
                var program = swc4j.parse(code, tsScriptParseOptions.setCaptureTokens(captureTokens)).getProgram();
                Swc4jAstBigInt bigInt = program.find(Swc4jAstBigInt.class).get(0);
                assertThat(bigInt.getRaw()).contains(raw);
                assertThat(bigInt.getValue()).isEqualTo(BigIntUtils.parseValue(raw));
                assertThat(bigInt.getValue().signum()).isEqualTo("-0n".equals(raw) ? 0 : 1);
                assertThat(bigInt.getSign())
                        .isEqualTo("-0n".equals(raw) ? Swc4jAstBigIntSign.NoSign : Swc4jAstBigIntSign.Minus);
                assertThat(bigInt.toString()).isEqualTo(raw);
            }
            // The output is the same without a plugin and with one that changes nothing.
            for (boolean minify : new boolean[]{true, false}) {
                var options = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.TypeScript)
                        .setMinify(minify).setSourceMap(Swc4jSourceMapOption.None);
                String expected = swc4j.transform(code, options).getCode();
                assertThat(minify || expected.contains(raw)).as(expected).isTrue();
                assertThat(swc4j.transform(code, options.setPluginHost(program -> true)).getCode()).isEqualTo(expected);
            }
            var options = new Swc4jTranspileOptions().setMediaType(Swc4jMediaType.TypeScript)
                    .setSourceMap(Swc4jSourceMapOption.None).setPluginHost(program -> true);
            assertThat(swc4j.transpile(code, options).getCode()).isEqualToIgnoringWhitespace("let a;");
        }
        // A plugin can change the type.
        var options = new Swc4jTransformOptions().setMediaType(Swc4jMediaType.TypeScript)
                .setMinify(false).setSourceMap(Swc4jSourceMapOption.None);
        options.setPluginHost(program -> {
            var nodes = program.find(Swc4jAstBigInt.class);
            nodes.get(0).setRaw("2n");
            nodes.get(1).setRaw("-0x3n");
            nodes.get(2).setSign(Swc4jAstBigIntSign.Minus);
            return true;
        });
        assertThat(swc4j.transform("let a: -1n | 1n | 0x4n;", options).getCode())
                .isEqualToIgnoringWhitespace("let a: 2n | -0x3n | -0x4n;");
        // The minus sign can be in the raw text or in the sign.
        for (Swc4jAstBigIntSign sign : Swc4jAstBigIntSign.values()) {
            for (String raw : List.of("2n", "-2n", "0n", "-0n")) {
                options.setPluginHost(program -> {
                    var node = program.find(Swc4jAstBigInt.class).get(0);
                    node.getParent().replaceNode(node, Swc4jAstBigInt.create(sign, raw));
                    return true;
                });
                String expected = sign == Swc4jAstBigIntSign.Minus && "2n".equals(raw) ? "-2n" : raw;
                assertThat(swc4j.transform("let a: 1n;", options).getCode()).as(sign + " " + raw)
                        .isEqualToIgnoringWhitespace("let a: " + expected + ";");
            }
        }
    }

    @Test
    public void testPluginEdits() throws Swc4jCoreException {
        for (boolean minify : new boolean[]{true, false}) {
            var options = new Swc4jTransformOptions().setMinify(minify).setMediaType(Swc4jMediaType.JavaScript).setSourceMap(Swc4jSourceMapOption.None);
            options.setPluginHost(program -> {
                var nodes = program.find(Swc4jAstBigInt.class);
                nodes.get(0).setRaw("123n");
                nodes.get(1).setValue(BigInteger.ONE);
                nodes.get(2).setValue(BigInteger.ZERO);
                nodes.get(4).getParent().replaceNode(nodes.get(4), Swc4jAstBigInt.create().setValue(BigInteger.TEN));
                return true;
            });
            assertThat(swc4j.transform("[0n,0n,1n,42n,0n];", options).getCode()).isEqualToIgnoringWhitespace("[123n,1n,0n,42n,10n];");
            options.setPluginHost(program -> {
                program.find(Swc4jAstBigInt.class).get(0).setRaw("1__2n");
                return true;
            });
            assertThatThrownBy(() -> swc4j.transform("42n;", options))
                    .isInstanceOf(Swc4jCoreException.class)
                    .hasCauseInstanceOf(NumberFormatException.class)
                    .hasRootCauseMessage("Invalid BigInt 1__2n");
            options.setPluginHost(program -> {
                program.find(Swc4jAstBigInt.class).get(0).setValue(BigInteger.ONE.negate());
                return true;
            });
            assertThat(swc4j.transform("42n;", options).getCode()).isEqualToIgnoringWhitespace("-1n;");
        }
    }

    @Test
    public void testPluginRawRoundTrip() throws Swc4jCoreException {
        String code = "[0n, 0B1_01n, 0o7_7n, 1_000n, 123456789012345678901234567890n];";
        ISwc4jPluginHost plugin = program -> {
            var nodes = program.find(Swc4jAstBigInt.class);
            nodes.get(0).setRaw("0XF_Fn");
            assertThatThrownBy(() -> nodes.get(1).setRaw("")).isInstanceOf(NumberFormatException.class);
            return true;
        };
        var transform = new Swc4jTransformOptions().setSourceMap(Swc4jSourceMapOption.None).setPluginHost(plugin);
        var transpile = new Swc4jTranspileOptions().setSourceMap(Swc4jSourceMapOption.None).setPluginHost(plugin);
        String formatted = swc4j.transform(code, transform.setMinify(false)).getCode();
        assertThat(formatted).isEqualToIgnoringWhitespace("[0XF_Fn, 0B1_01n, 0o7_7n, 1_000n, 123456789012345678901234567890n];");
        for (String output : List.of(formatted, swc4j.transform(code, transform.setMinify(true)).getCode(), swc4j.transpile(code, transpile).getCode())) {
            var nodes = swc4j.parse(output, jsScriptParseOptions).getProgram().find(Swc4jAstBigInt.class);
            assertThat(nodes).extracting(Swc4jAstBigInt::getValue).containsExactly(
                    BigInteger.valueOf(255), BigInteger.valueOf(5), BigInteger.valueOf(63), BigInteger.valueOf(1000), new BigInteger("123456789012345678901234567890"));
        }
    }

    @Test
    public void testPluginUnaryMinus() throws Swc4jCoreException {
        String code = "const a = [3n - 2n, - -2n, 2n ** 3n];";
        for (boolean minify : new boolean[]{true, false}) {
            var options = new Swc4jTransformOptions().setMinify(minify).setSourceMap(Swc4jSourceMapOption.None);
            options.setPluginHost(program -> true);
            String output = swc4j.transform(code, options).getCode();
            assertThat(output).isEqualToIgnoringWhitespace(code);
            swc4j.parse(output, jsScriptParseOptions);
        }
    }

    @Test
    public void testSetRaw() {
        Swc4jAstBigInt bigInt = Swc4jAstBigInt.create(Swc4jAstBigIntSign.Minus, "1n");
        bigInt.setRaw("0XF_Fn");
        assertThat(bigInt.getRaw()).contains("0XF_Fn");
        assertThat(bigInt.getValue()).isEqualTo(BigInteger.valueOf(255));
        assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.Plus);
        for (String invalid : List.of("", "123", "123N", "123n ", "n", "--1n", "1__2n", "0xGn")) {
            assertThatThrownBy(() -> bigInt.setRaw(invalid)).isInstanceOf(NumberFormatException.class);
            assertThat(bigInt.getRaw()).contains("0XF_Fn");
            assertThat(bigInt.getValue()).isEqualTo(BigInteger.valueOf(255));
            assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.Plus);
        }
        bigInt.setRaw("-1n");
        assertThat(bigInt.getRaw()).contains("-1n");
        assertThat(bigInt.getValue()).isEqualTo(BigInteger.ONE);
        assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.Minus);
        bigInt.setRaw(null);
        assertThat(bigInt.getRaw()).isEmpty();
        assertThat(bigInt.getValue()).isEqualTo(BigInteger.ZERO);
        assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.NoSign);
    }

    @Test
    public void testSignMinus() throws Swc4jCoreException {
        String code = "-1n";
        Swc4jParseOutput output = swc4j.parse(code, tsScriptParseOptions);
        Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
        Swc4jAstExprStmt exprStmt = assertAst(
                script, script.getBody().get(0).as(Swc4jAstExprStmt.class), Swc4jAstType.ExprStmt, 0, 3);
        Swc4jAstUnaryExpr unaryExpr = assertAst(
                exprStmt, exprStmt.getExpr().as(Swc4jAstUnaryExpr.class), Swc4jAstType.UnaryExpr, 0, 3);
        assertThat(unaryExpr.getOp()).isEqualTo(Swc4jAstUnaryOp.Minus);
        Swc4jAstBigInt bigInt = assertAst(
                unaryExpr, unaryExpr.getArg().as(Swc4jAstBigInt.class), Swc4jAstType.BigInt, 1, 3);
        assertThat(bigInt.getRaw().get()).isEqualTo("1n");
        assertThat(bigInt.getValue()).isEqualTo(BigInteger.ONE);
        assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.Plus);
        assertSpan(code, script);
    }

    @Test
    public void testSignPlus() throws Swc4jCoreException {
        String code = "+1n";
        Swc4jParseOutput output = swc4j.parse(code, tsScriptParseOptions);
        Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
        Swc4jAstExprStmt exprStmt = assertAst(
                script, script.getBody().get(0).as(Swc4jAstExprStmt.class), Swc4jAstType.ExprStmt, 0, 3);
        Swc4jAstUnaryExpr unaryExpr = assertAst(
                exprStmt, exprStmt.getExpr().as(Swc4jAstUnaryExpr.class), Swc4jAstType.UnaryExpr, 0, 3);
        assertThat(unaryExpr.getOp()).isEqualTo(Swc4jAstUnaryOp.Plus);
        Swc4jAstBigInt bigInt = assertAst(
                unaryExpr, unaryExpr.getArg().as(Swc4jAstBigInt.class), Swc4jAstType.BigInt, 1, 3);
        assertThat(bigInt.getRaw().get()).isEqualTo("1n");
        assertThat(bigInt.getValue()).isEqualTo(BigInteger.ONE);
        assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.Plus);
        assertSpan(code, script);
    }

    @Test
    public void testVisitor() {
        assertVisitor(tsScriptParseOptions, SimpleList.of(
                new VisitorCase("0n", SimpleMap.of(
                        Swc4jAstType.Script, 1,
                        Swc4jAstType.ExprStmt, 1,
                        Swc4jAstType.BigInt, 1)),
                new VisitorCase("-1n", SimpleMap.of(
                        Swc4jAstType.Script, 1,
                        Swc4jAstType.ExprStmt, 1,
                        Swc4jAstType.UnaryExpr, 1,
                        Swc4jAstType.BigInt, 1)),
                new VisitorCase("+1n", SimpleMap.of(
                        Swc4jAstType.Script, 1,
                        Swc4jAstType.ExprStmt, 1,
                        Swc4jAstType.UnaryExpr, 1,
                        Swc4jAstType.BigInt, 1))));
    }

    @Test
    public void testZero() throws Swc4jCoreException {
        String code = "0n";
        Swc4jParseOutput output = swc4j.parse(code, tsScriptParseOptions);
        Swc4jAstScript script = output.getProgram().as(Swc4jAstScript.class);
        Swc4jAstExprStmt exprStmt = assertAst(
                script, script.getBody().get(0).as(Swc4jAstExprStmt.class), Swc4jAstType.ExprStmt, 0, 2);
        Swc4jAstBigInt bigInt = assertAst(
                exprStmt, exprStmt.getExpr().as(Swc4jAstBigInt.class), Swc4jAstType.BigInt, 0, 2);
        assertThat(bigInt.getRaw().isPresent()).isTrue();
        assertThat(bigInt.getRaw().get()).isEqualTo("0n");
        assertThat(bigInt.getValue()).isEqualTo(BigInteger.ZERO);
        assertThat(bigInt.getSign()).isEqualTo(Swc4jAstBigIntSign.NoSign);
        assertSpan(code, script);
    }

    @Test
    public void testZeroSpelling() throws Swc4jCoreException {
        assertThatThrownBy(() -> Swc4jAstBigInt.create("")).isInstanceOf(NumberFormatException.class);
        Swc4jAstBigInt zero = Swc4jAstBigInt.create();
        assertThat(zero.toString()).isEqualTo("0n");
        assertThat(zero.asString()).isEqualTo("0n");
        assertThat(zero.getRaw()).isEmpty();
        assertThat(Swc4jAstBigInt.create(zero.toString()).getValue()).isEqualTo(BigInteger.ZERO);
        var options = new Swc4jTransformOptions().setSourceMap(Swc4jSourceMapOption.None);
        options.setPluginHost(program -> {
            var nodes = program.find(Swc4jAstBigInt.class);
            nodes.get(0).getParent().replaceNode(nodes.get(0), Swc4jAstBigInt.create());
            nodes.get(1).getParent().replaceNode(nodes.get(1), Swc4jAstBigInt.create("0n"));
            return true;
        });
        String code = "[1n,2n,0x0n];";
        for (boolean minify : new boolean[]{true, false}) {
            String output = swc4j.transform(code, options.setMinify(minify)).getCode();
            var nodes = swc4j.parse(output, jsScriptParseOptions).getProgram().find(Swc4jAstBigInt.class);
            assertThat(nodes).hasSize(3);
            for (var node : nodes) {
                assertThat(node.getValue()).isEqualTo(BigInteger.ZERO);
                assertThat(node.getSign()).isEqualTo(Swc4jAstBigIntSign.NoSign);
            }
            assertThat(nodes.get(0).toString()).isEqualTo("0n");
            assertThat(nodes.get(1).asString()).isEqualTo("0n");
            if (!minify) {
                assertThat(nodes.get(2).toString()).isEqualTo("0x0n");
            }
        }
    }
}
