/*
 * Copyright (c) 2024-2027. caoccao.com Sam Cao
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

package com.caoccao.swc4j.tokens;

import com.caoccao.swc4j.BaseTestSuite;
import com.caoccao.swc4j.enums.Swc4jMediaType;
import com.caoccao.swc4j.enums.Swc4jParseMode;
import com.caoccao.swc4j.exceptions.Swc4jCoreException;
import com.caoccao.swc4j.options.Swc4jParseOptions;
import com.caoccao.swc4j.outputs.Swc4jParseOutput;
import org.junit.jupiter.api.Test;

import java.math.BigInteger;
import java.util.List;
import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;


@SuppressWarnings("unchecked")
public class TestSwc4jToken extends BaseTestSuite {
    protected <T> void assertTokenValue(T expectedValue, Swc4jToken token) {
        assertThat(token).isInstanceOf(Swc4jTokenTextValue.class);
        Swc4jTokenTextValue<T> tokenTextAndValue = (Swc4jTokenTextValue<T>) token;
        assertThat(tokenTextAndValue.getValue()).isEqualTo(expectedValue);
    }

    /**
     * Parses a script that starts with an HTML-style comment and asserts its first token. The span of the token
     * starts at the comment, as in 2.x, and its text is the token alone.
     */
    protected Swc4jToken parseAfterCommentAndAssert(
            String code,
            Swc4jTokenType type,
            String text)
            throws Swc4jCoreException {
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.JavaScript)
                .setParseMode(Swc4jParseMode.Script);
        assertThat(swc4j.parse(code, options)).as(code + " should be parsed without tokens").isNotNull();
        List<Swc4jToken> tokens = swc4j.parse(code, options.setCaptureTokens(true)).getTokens();
        Swc4jToken token = tokens.get(0);
        assertThat(token.getType()).as(code + " type should match").isEqualTo(type);
        assertThat(token.getText()).as(code + " text should match").isEqualTo(text);
        assertThat(token.getSpan().getStart()).as(code + " start position should match").isEqualTo(0);
        assertThat(token.getSpan().getEnd())
                .as(code + " end position should match")
                .isEqualTo(code.indexOf(text, code.indexOf('\n')) + text.length());
        return token;
    }

    protected Swc4jToken parseAndAssert(
            String code,
            Swc4jParseOptions options,
            Swc4jTokenType type,
            String text,
            int start,
            int end)
            throws Swc4jCoreException {
        return parseAndAssert(code, options, type, text, start, end, 0, 1);
    }

    protected Swc4jToken parseAndAssert(
            String code,
            Swc4jParseOptions options,
            Swc4jTokenType type,
            String text,
            int start,
            int end,
            int tokenIndex,
            int tokenSize)
            throws Swc4jCoreException {
        Swc4jParseOutput output = swc4j.parse(code, options);
        assertThat(output).as(code + " should be parsed successfully").isNotNull();
        List<Swc4jToken> tokens = output.getTokens();
        assertThat(tokens).as(code + " tokens shouldn't be null").isNotNull();
        assertThat(tokens.size())
                .as(code + " token size should be " + tokenSize)
                .isEqualTo(tokenSize);
        Swc4jToken token = tokens.get(tokenIndex);
        assertThat(token.getType()).as(code + " type should match").isEqualTo(type);
        assertThat(token.getText()).as(code + " text should match").isEqualTo(text);
        assertThat(token.getSpan().getStart()).as(code + " start position should match").isEqualTo(start);
        assertThat(token.getSpan().getEnd()).as(code + " end position should match").isEqualTo(end);
        assertThat(token.getText())
                .as(code + " text should match")
                .isEqualTo(code.substring(start, end));
        return token;
    }

    @Test
    public void testBigIntValues() throws Swc4jCoreException {
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.JavaScript)
                .setCaptureTokens(true);
        assertTokenValue(BigInteger.valueOf(255), parseAndAssert("a = 0xFFn;", options, Swc4jTokenType.BigInt, "0xFFn", 4, 9, 2, 4));
        assertTokenValue(BigInteger.valueOf(1000), parseAndAssert("a = 1_000n;", options, Swc4jTokenType.BigInt, "1_000n", 4, 10, 2, 4));
        assertTokenValue(BigInteger.valueOf(5), parseAndAssert("a = 0b101n;", options, Swc4jTokenType.BigInt, "0b101n", 4, 10, 2, 4));
        assertTokenValue(BigInteger.valueOf(63), parseAndAssert("a = 0O77n;", options, Swc4jTokenType.BigInt, "0O77n", 4, 9, 2, 4));
        assertTokenValue(BigInteger.valueOf(0xABCD), parseAndAssert("a = 0xAB_CDn;", options, Swc4jTokenType.BigInt, "0xAB_CDn", 4, 12, 2, 4));
    }

    @Test
    public void testByteToIndexMap() throws Swc4jCoreException {
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.TypeScript)
                .setCaptureTokens(true);
        String code = "function add加法(a變量:number, b變量:number) { return a變量+b變量; }";
        Swc4jParseOutput output = swc4j.parse(code, options);
        assertThat(output).isNotNull();
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Script);
        List<Swc4jToken> tokens = output.getTokens();
        assertThat(tokens).isNotNull();
        assertThat(tokens.size()).isEqualTo(18);
        assertThat(tokens.get(0).getType()).isEqualTo(Swc4jTokenType.Function);
        assertThat(tokens.get(0).isLineBreakAhead()).isTrue();
        assertThat(tokens.get(12).getType()).isEqualTo(Swc4jTokenType.Return);
        assertThat(tokens.get(12).isLineBreakAhead()).isFalse();
        tokens.forEach(token -> {
            assertThat(token.getType()).isNotEqualTo(Swc4jTokenType.Unknown);
            assertThat(
                token.getText()
        ).isEqualTo(
                code.substring(token.getSpan().getStart(), token.getSpan().getEnd())
        );;
        });
    }

    @Test
    public void testJsxTextAndValue() throws Swc4jCoreException {
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.Tsx)
                .setCaptureTokens(true);
        // The text is the source and the value has the entities decoded.
        assertTokenValue("a & A", parseAndAssert("const a = <p>a &amp; &#65;</p>;", options, Swc4jTokenType.JsxTagText, "a &amp; &#65;", 13, 26, 6, 12));
        // A line break in the text is kept as it is.
        assertTokenValue("a\r\nb", parseAndAssert("const a = <p>a\r\nb</p>;", options, Swc4jTokenType.JsxTagText, "a\r\nb", 13, 17, 6, 12));
    }

    @Test
    public void testSpansAfterSupplementaryCharacters() throws Swc4jCoreException {
        // The spans are indexes in the Java string, where these characters take two chars.
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.JavaScript)
                .setCaptureComments(true)
                .setCaptureTokens(true);
        String code = "'EMOJI';/* EMOJI */const a=1; // SCRIPTX\nlet bSCRIPTXc = 'EMOJIEMOJI';"
                .replace("EMOJI", "\uD83D\uDE00")
                .replace("SCRIPTX", "\uD835\uDCB3");
        Swc4jParseOutput output = swc4j.parse(code, options);
        List<Swc4jToken> tokens = output.getTokens();
        assertThat(tokens).hasSize(12);
        tokens.forEach(token -> assertThat(token.getText())
                .isEqualTo(code.substring(token.getSpan().getStart(), token.getSpan().getEnd())));
        Swc4jToken semi = tokens.get(6);
        assertThat(semi.getType()).isEqualTo(Swc4jTokenType.Semi);
        assertThat(semi.getSpan().getStart()).isEqualTo(code.indexOf(";", code.indexOf("=1")));
        Swc4jToken identifier = tokens.get(8);
        assertThat(identifier.getText()).isEqualTo("b\uD835\uDCB3c");
        // The column counts characters.
        assertThat(identifier.getSpan().getLine()).isEqualTo(2);
        assertThat(identifier.getSpan().getColumn()).isEqualTo(5);
        assertThat(tokens.get(9).getSpan().getColumn()).isEqualTo(9);
        List<String> comments = output.getComments().getComments().stream()
                .map(comment -> code.substring(comment.getSpan().getStart(), comment.getSpan().getEnd()))
                .toList();
        assertThat(comments).containsExactly("/* \uD83D\uDE00 */", "// \uD835\uDCB3");
    }

    @Test
    public void testStringValuesWithUnpairedSurrogates() throws Swc4jCoreException {
        // A JavaScript string may have unpaired surrogates, as a Java string may, so each code unit is kept.
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.JavaScript)
                .setCaptureTokens(true);
        String code = "'\\ud800'; `\\uDFFF`; '\\ud83d\\ude00'; '\\uFFFD';";
        List<Object> values = swc4j.parse(code, options).getTokens().stream()
                .filter(token -> token.getType() == Swc4jTokenType.Str || token.getType() == Swc4jTokenType.Template)
                .map(token -> (Object) ((Swc4jTokenTextValue<?>) token).getValue())
                .toList();
        assertThat(values).containsExactly("\uD800", "\uDFFF", "\uD83D\uDE00", "\uFFFD");
    }

    @Test
    public void testTokens() throws Swc4jCoreException {
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.TypeScript)
                .setCaptureTokens(true);
        // Keyword
        parseAndAssert("await f()", options, Swc4jTokenType.Await, "await", 0, 5, 0, 4);
        parseAndAssert("while (a) { break; }", options, Swc4jTokenType.Break, "break", 12, 17, 5, 8);
        parseAndAssert("switch (a) { case 1: break; }", options, Swc4jTokenType.Case, "case", 13, 17, 5, 11);
        parseAndAssert("try {} catch {}", options, Swc4jTokenType.Catch, "catch", 7, 12, 3, 6);
        parseAndAssert("class A {}", options, Swc4jTokenType.Class, "class", 0, 5, 0, 4);
        parseAndAssert("const a;", options, Swc4jTokenType.Const, "const", 0, 5, 0, 3);
        parseAndAssert("for (;;) { continue; }", options, Swc4jTokenType.Continue, "continue", 11, 19, 6, 9);
        parseAndAssert("debugger", options, Swc4jTokenType.Debugger, "debugger", 0, 8);
        parseAndAssert("export default a;", options, Swc4jTokenType.Default, "default", 7, 14, 1, 4);
        parseAndAssert("delete a.x;", options, Swc4jTokenType.Delete, "delete", 0, 6, 0, 5);
        parseAndAssert("do {} while (a);", options, Swc4jTokenType.Do, "do", 0, 2, 0, 8);
        parseAndAssert("if (a) {} else {}", options, Swc4jTokenType.Else, "else", 10, 14, 6, 9);
        parseAndAssert("export default a;", options, Swc4jTokenType.Export, "export", 0, 6, 0, 4);
        parseAndAssert("class A extends B {}", options, Swc4jTokenType.Extends, "extends", 8, 15, 2, 6);
        parseAndAssert("try {} catch {} finally {}", options, Swc4jTokenType.Finally, "finally", 16, 23, 6, 9);
        parseAndAssert("for (;;) {}", options, Swc4jTokenType.For, "for", 0, 3, 0, 7);
        parseAndAssert("function a() {}", options, Swc4jTokenType.Function, "function", 0, 8, 0, 6);
        parseAndAssert("if (a) {}", options, Swc4jTokenType.If, "if", 0, 2, 0, 6);
        parseAndAssert("import a from 'b';", options, Swc4jTokenType.Import, "import", 0, 6, 0, 5);
        parseAndAssert("a in b", options, Swc4jTokenType.In, "in", 2, 4, 1, 3);
        parseAndAssert("a instanceof b", options, Swc4jTokenType.InstanceOf, "instanceof", 2, 12, 1, 3);
        parseAndAssert("let a;", options, Swc4jTokenType.Let, "let", 0, 3, 0, 3);
        parseAndAssert("new Date()", options, Swc4jTokenType.New, "new", 0, 3, 0, 4);
        parseAndAssert("function a() { return 1; }", options, Swc4jTokenType.Return, "return", 15, 21, 5, 9);
        parseAndAssert("function a() { super(); }", options, Swc4jTokenType.Super, "super", 15, 20, 5, 10);
        parseAndAssert("switch (a) { case 1: break; }", options, Swc4jTokenType.Switch, "switch", 0, 6, 0, 11);
        parseAndAssert("function a() { this.x; }", options, Swc4jTokenType.This, "this", 15, 19, 5, 10);
        parseAndAssert("throw e;", options, Swc4jTokenType.Throw, "throw", 0, 5, 0, 3);
        parseAndAssert("try {} catch {}", options, Swc4jTokenType.Try, "try", 0, 3, 0, 6);
        parseAndAssert("typeof a", options, Swc4jTokenType.TypeOf, "typeof", 0, 6, 0, 2);
        parseAndAssert("var a;", options, Swc4jTokenType.Var, "var", 0, 3, 0, 3);
        parseAndAssert("void a", options, Swc4jTokenType.Void, "void", 0, 4, 0, 2);
        parseAndAssert("while (a) {}", options, Swc4jTokenType.While, "while", 0, 5, 0, 6);
        parseAndAssert("with (a) {}", options, Swc4jTokenType.With, "with", 0, 4, 0, 6);
        parseAndAssert("function *a() { yield 1; }", options, Swc4jTokenType.Yield, "yield", 16, 21, 6, 10);
        parseAndAssert("null", options, Swc4jTokenType.Null, "null", 0, 4);
        parseAndAssert("true", options, Swc4jTokenType.True, "true", 0, 4);
        parseAndAssert("false", options, Swc4jTokenType.False, "false", 0, 5);
        parseAndAssert("as", options, Swc4jTokenType.IdentKnown, "as", 0, 2);
        parseAndAssert("測試", options, Swc4jTokenType.IdentOther, "測試", 0, 2);
        // Operator - Generic
        parseAndAssert("() => {}", options, Swc4jTokenType.Arrow, "=>", 3, 5, 2, 5);
        parseAndAssert("class A { #abc; }", options, Swc4jTokenType.Hash, "#", 10, 11, 3, 7);
        parseAndAssert("a.b", options, Swc4jTokenType.Dot, ".", 1, 2, 1, 3);
        parseAndAssert("[...a]", options, Swc4jTokenType.DotDotDot, "...", 1, 4, 1, 4);
        parseAndAssert("!true", options, Swc4jTokenType.Bang, "!", 0, 1, 0, 2);
        parseAndAssert("a()", options, Swc4jTokenType.LParen, "(", 1, 2, 1, 3);
        parseAndAssert("a()", options, Swc4jTokenType.RParen, ")", 2, 3, 2, 3);
        parseAndAssert("a[0]", options, Swc4jTokenType.LBracket, "[", 1, 2, 1, 4);
        parseAndAssert("a[0]", options, Swc4jTokenType.RBracket, "]", 3, 4, 3, 4);
        parseAndAssert("a={}", options, Swc4jTokenType.LBrace, "{", 2, 3, 2, 4);
        parseAndAssert("a={}", options, Swc4jTokenType.RBrace, "}", 3, 4, 3, 4);
        parseAndAssert(";", options, Swc4jTokenType.Semi, ";", 0, 1);
        parseAndAssert("let a, b;", options, Swc4jTokenType.Comma, ",", 5, 6, 2, 5);
        parseAndAssert("``", options, Swc4jTokenType.BackQuote, "`", 0, 1, 0, 2);
        parseAndAssert("a={b:c}", options, Swc4jTokenType.Colon, ":", 4, 5, 4, 7);
        parseAndAssert("`${a}`", options, Swc4jTokenType.DollarLBrace, "${", 1, 3, 1, 5);
        parseAndAssert("a?.b", options, Swc4jTokenType.QuestionMark, "?", 1, 2, 1, 4);
        parseAndAssert("a++", options, Swc4jTokenType.PlusPlus, "++", 1, 3, 1, 2);
        parseAndAssert("a--", options, Swc4jTokenType.MinusMinus, "--", 1, 3, 1, 2);
        parseAndAssert("~true", options, Swc4jTokenType.Tilde, "~", 0, 1, 0, 2);
        // Operator - Binary
        parseAndAssert("1 == 2", options, Swc4jTokenType.EqEq, "==", 2, 4, 1, 3);
        parseAndAssert("1 != 2", options, Swc4jTokenType.NotEq, "!=", 2, 4, 1, 3);
        parseAndAssert("1 === 2", options, Swc4jTokenType.EqEqEq, "===", 2, 5, 1, 3);
        parseAndAssert("1 !== 2", options, Swc4jTokenType.NotEqEq, "!==", 2, 5, 1, 3);
        parseAndAssert("1 < 2", options, Swc4jTokenType.Lt, "<", 2, 3, 1, 3);
        parseAndAssert("1 <= 2", options, Swc4jTokenType.LtEq, "<=", 2, 4, 1, 3);
        parseAndAssert("1 > 2", options, Swc4jTokenType.Gt, ">", 2, 3, 1, 3);
        parseAndAssert("1 >= 2", options, Swc4jTokenType.GtEq, ">=", 2, 4, 1, 3);
        parseAndAssert("1 << 2", options, Swc4jTokenType.LShift, "<<", 2, 4, 1, 3);
        parseAndAssert("1 >> 2", options, Swc4jTokenType.RShift, ">>", 2, 4, 1, 3);
        parseAndAssert("1 >>> 2", options, Swc4jTokenType.ZeroFillRShift, ">>>", 2, 5, 1, 3);
        parseAndAssert("1 + 2", options, Swc4jTokenType.Add, "+", 2, 3, 1, 3);
        parseAndAssert("1 - 2", options, Swc4jTokenType.Sub, "-", 2, 3, 1, 3);
        parseAndAssert("1 * 2", options, Swc4jTokenType.Mul, "*", 2, 3, 1, 3);
        parseAndAssert("1 / 2", options, Swc4jTokenType.Div, "/", 2, 3, 1, 3);
        parseAndAssert("1 % 2", options, Swc4jTokenType.Mod, "%", 2, 3, 1, 3);
        parseAndAssert("1 | 2", options, Swc4jTokenType.BitOr, "|", 2, 3, 1, 3);
        parseAndAssert("1 ^ 2", options, Swc4jTokenType.BitXor, "^", 2, 3, 1, 3);
        parseAndAssert("1 & 2", options, Swc4jTokenType.BitAnd, "&", 2, 3, 1, 3);
        parseAndAssert("1 ** 2", options, Swc4jTokenType.Exp, "**", 2, 4, 1, 3);
        parseAndAssert("1 || 2", options, Swc4jTokenType.LogicalOr, "||", 2, 4, 1, 3);
        parseAndAssert("1 && 2", options, Swc4jTokenType.LogicalAnd, "&&", 2, 4, 1, 3);
        parseAndAssert("1 ?? 2", options, Swc4jTokenType.NullishCoalescing, "??", 2, 4, 1, 3);
        // Operator - Assign
        parseAndAssert("a = 2", options, Swc4jTokenType.Assign, "=", 2, 3, 1, 3);
        parseAndAssert("a += 2", options, Swc4jTokenType.AddAssign, "+=", 2, 4, 1, 3);
        parseAndAssert("a -= 2", options, Swc4jTokenType.SubAssign, "-=", 2, 4, 1, 3);
        parseAndAssert("a *= 2", options, Swc4jTokenType.MulAssign, "*=", 2, 4, 1, 3);
        parseAndAssert("a /= 2", options, Swc4jTokenType.DivAssign, "/=", 2, 4, 1, 3);
        parseAndAssert("a %= 2", options, Swc4jTokenType.ModAssign, "%=", 2, 4, 1, 3);
        parseAndAssert("a <<= 2", options, Swc4jTokenType.LShiftAssign, "<<=", 2, 5, 1, 3);
        parseAndAssert("a >>= 2", options, Swc4jTokenType.RShiftAssign, ">>=", 2, 5, 1, 3);
        parseAndAssert("a >>>= 2", options, Swc4jTokenType.ZeroFillRShiftAssign, ">>>=", 2, 6, 1, 3);
        parseAndAssert("a |= 2", options, Swc4jTokenType.BitOrAssign, "|=", 2, 4, 1, 3);
        parseAndAssert("a ^= 2", options, Swc4jTokenType.BitXorAssign, "^=", 2, 4, 1, 3);
        parseAndAssert("a &= 2", options, Swc4jTokenType.BitAndAssign, "&=", 2, 4, 1, 3);
        parseAndAssert("a **= 2", options, Swc4jTokenType.ExpAssign, "**=", 2, 5, 1, 3);
        parseAndAssert("a &&= 2", options, Swc4jTokenType.AndAssign, "&&=", 2, 5, 1, 3);
        parseAndAssert("a ||= 2", options, Swc4jTokenType.OrAssign, "||=", 2, 5, 1, 3);
        parseAndAssert("a ??= 2", options, Swc4jTokenType.NullishAssign, "??=", 2, 5, 1, 3);
        // TextValue
        assertTokenValue("/usr/bin/env -S -i node", parseAndAssert("#!/usr/bin/env -S -i node", options, Swc4jTokenType.Shebang, "#!/usr/bin/env -S -i node", 0, 25, 0, 1));
        assertTokenValue("x", parseAndAssert("a = 'x';", options, Swc4jTokenType.Str, "'x'", 4, 7, 2, 4));
        assertTokenValue(1D, parseAndAssert("a = 1;", options, Swc4jTokenType.Num, "1", 4, 5, 2, 4));
        assertTokenValue(1.23D, parseAndAssert("a = -1.23;", options, Swc4jTokenType.Num, "1.23", 5, 9, 3, 5));
        assertTokenValue(BigInteger.valueOf(1), parseAndAssert("a = 1n;", options, Swc4jTokenType.BigInt, "1n", 4, 6, 2, 4));
        assertTokenValue(BigInteger.valueOf(1), parseAndAssert("a = -1n;", options, Swc4jTokenType.BigInt, "1n", 5, 7, 3, 5));
        assertTokenValue(new BigInteger("1234567890123456789012345678901234567890"), parseAndAssert("a = 1234567890123456789012345678901234567890n;", options, Swc4jTokenType.BigInt, "1234567890123456789012345678901234567890n", 4, 45, 2, 4));
        // TextValueFlags
        Swc4jTokenTextValueFlags<String> astTokenRegex = (Swc4jTokenTextValueFlags<String>) parseAndAssert("a = /x/ig;", options, Swc4jTokenType.Regex, "/x/ig", 4, 9, 2, 4);
        assertThat(astTokenRegex.getValue()).isEqualTo("x");
        assertThat(astTokenRegex.getFlags()).isEqualTo("ig");
        assertTokenValue("a ", parseAndAssert("`a ${b} c`", options, Swc4jTokenType.Template, "a ", 1, 3, 1, 7));
        parseAndAssert("`a ${b} c`", options, Swc4jTokenType.IdentOther, "b", 5, 6, 3, 7);
        assertTokenValue(" c", parseAndAssert("`a ${b} c`", options, Swc4jTokenType.Template, " c", 7, 9, 5, 7));
        // Jsx
        options.setMediaType(Swc4jMediaType.Jsx);
        parseAndAssert("const a = <h1>b</h1>;", options, Swc4jTokenType.JsxTagStart, "<", 10, 11, 3, 12);
        parseAndAssert("const a = <h1>b</h1>;", options, Swc4jTokenType.JsxTagEnd, ">", 13, 14, 5, 12);
        parseAndAssert("const a = <h1>b</h1>;", options, Swc4jTokenType.JsxTagName, "h1", 11, 13, 4, 12);
        parseAndAssert("const a = <h1>b</h1>;", options, Swc4jTokenType.JsxTagText, "b", 14, 15, 6, 12);
    }

    @Test
    public void testTokensAfterHtmlComment() throws Swc4jCoreException {
        for (String space : List.of("\n", "\n\u00a0", "\n\u2003", "\n/* a */ ", "\n/*/ a */ ")) {
            String prefix = "<!-- c" + space;
            parseAfterCommentAndAssert(prefix + "async function f() {}", Swc4jTokenType.IdentKnown, "async");
            parseAfterCommentAndAssert(prefix + "get = 1;", Swc4jTokenType.IdentKnown, "get");
            parseAfterCommentAndAssert(prefix + "out = 1;", Swc4jTokenType.IdentOther, "out");
            parseAfterCommentAndAssert(prefix + "override = 1;", Swc4jTokenType.IdentOther, "override");
            assertTokenValue(BigInteger.ONE, parseAfterCommentAndAssert(prefix + "1n;", Swc4jTokenType.BigInt, "1n"));
            assertTokenValue(123D, parseAfterCommentAndAssert(prefix + "123;", Swc4jTokenType.Num, "123"));
            assertTokenValue("<!-- abc", parseAfterCommentAndAssert(prefix + "\"<!-- abc\";", Swc4jTokenType.Str, "\"<!-- abc\""));
        }
        // A template is split at its own backquote, even with a backquote in the comment.
        String code = "<!-- `c\n`a${x}b`";
        parseAfterCommentAndAssert(code, Swc4jTokenType.BackQuote, "`");
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.JavaScript)
                .setParseMode(Swc4jParseMode.Script)
                .setCaptureTokens(true);
        assertTokenValue("a", parseAndAssert(code, options, Swc4jTokenType.Template, "a", 9, 10, 1, 7));
        // A closing HTML-style comment at the start of a line is skipped the same way.
        code = "x\n--> c\n0x1n";
        Swc4jToken token = swc4j.parse(code, options).getTokens().get(1);
        assertThat(token.getText()).isEqualTo("0x1n");
        assertThat(token.getSpan().getStart()).isEqualTo(2);
        assertTokenValue(BigInteger.ONE, token);
    }

    @Test
    public void testTokensChangedFrom2x() throws Swc4jCoreException {
        Swc4jParseOptions options = new Swc4jParseOptions()
                .setMediaType(Swc4jMediaType.TypeScript)
                .setCaptureTokens(true);
        // A shift or a comparison after a type is one token, not a `>` and the rest.
        parseAndAssert("let x = n as number >> 1;", options, Swc4jTokenType.RShift, ">>", 20, 22, 6, 9);
        parseAndAssert("let y = n satisfies number >= 1;", options, Swc4jTokenType.GtEq, ">=", 27, 29, 6, 9);
        parseAndAssert("let z = n as number >>> 1;", options, Swc4jTokenType.ZeroFillRShift, ">>>", 20, 23, 6, 9);
        // `await` is an identifier in a script without other module syntax, so the slashes are divisions.
        options.setMediaType(Swc4jMediaType.JavaScript);
        String code = "var x = { y: 1 }; var g = 42; await /x.y/g;";
        Swc4jParseOutput output = swc4j.parse(code, options);
        assertThat(output.getParseMode()).isEqualTo(Swc4jParseMode.Script);
        parseAndAssert(code, options, Swc4jTokenType.Await, "await", 30, 35, 14, 22);
        parseAndAssert(code, options, Swc4jTokenType.Div, "/", 36, 37, 15, 22);
        parseAndAssert(code, options, Swc4jTokenType.Div, "/", 40, 41, 19, 22);
        // A CRLF in a template is a line feed in the cooked value.
        assertTokenValue("a\nb", parseAndAssert("tag`a\r\nb`;", options, Swc4jTokenType.Template, "a\r\nb", 4, 8, 2, 5));
        // A Unicode escape in JSX text fails in swc, as it already did without capturing tokens.
        options.setMediaType(Swc4jMediaType.Tsx);
        assertThatThrownBy(() -> swc4j.parse("const a = <p>\\u0061</p>;", options))
                .isInstanceOf(Swc4jCoreException.class)
                .hasMessageContaining("Invalid unicode escape");
    }
}
