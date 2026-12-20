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
    public void testParseRaw() {
        assertThat(Swc4jAstBigInt.parseRaw("")).isEqualTo(BigInteger.ZERO);
        assertThat(Swc4jAstBigInt.parseRaw(null)).isEqualTo(BigInteger.ZERO);
        assertThat(Swc4jAstBigInt.parseRaw("1_000n")).isEqualTo(BigInteger.valueOf(1000));
        assertThat(Swc4jAstBigInt.parseRaw("0xF_Fn")).isEqualTo(BigInteger.valueOf(255));
        assertThat(Swc4jAstBigInt.parseRaw("0B101n")).isEqualTo(BigInteger.valueOf(5));
        assertThat(Swc4jAstBigInt.parseRaw("0o77n")).isEqualTo(BigInteger.valueOf(63));
        assertThat(Swc4jAstBigInt.parseRaw("0n")).isEqualTo(BigInteger.ZERO);
        // Malformed text is an error, not another number.
        for (String raw : List.of("123", "123x", "1__2n", "_1n", "1_n", "0x_1n", "0xn", "n", "12a3n", "01n", "0_1n", "0x-1n", "0x+fn", "١n", "0xGn", "0b2n")) {
            assertThatThrownBy(() -> Swc4jAstBigInt.parseRaw(raw))
                    .as(raw)
                    .isInstanceOf(NumberFormatException.class);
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
                assertThat(nodes.get(2).getSign()).isEqualTo(Swc4jAstBigIntSign.NoSign);
                var node = nodes.get(3);
                assertThatThrownBy(() -> node.setRaw("1__2n")).isInstanceOf(NumberFormatException.class);
                assertThatThrownBy(() -> node.setValue(BigInteger.valueOf(-1))).isInstanceOf(IllegalArgumentException.class).hasMessageContaining("unary minus");
                assertThat(node.getRaw()).contains("42n");
                assertThat(node.getValue()).isEqualTo(BigInteger.valueOf(42));
                assertThat(node.getSign()).isEqualTo(Swc4jAstBigIntSign.Plus);
                nodes.get(4).getParent().replaceNode(nodes.get(4), Swc4jAstBigInt.create().setValue(BigInteger.TEN));
                return true;
            });
            assertThat(swc4j.transform("[0n,0n,1n,42n,0n];", options).getCode()).isEqualToIgnoringWhitespace("[123n,1n,0n,42n,10n];");
        }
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
}
