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

package com.caoccao.swc4j.sanitizer.checkers;

import com.caoccao.swc4j.ast.expr.lit.Swc4jAstStr;
import com.caoccao.swc4j.sanitizer.exceptions.SanitizerError;
import com.caoccao.swc4j.sanitizer.exceptions.SanitizerException;
import com.caoccao.swc4j.sanitizer.options.SanitizerOptions;
import com.caoccao.swc4j.span.Swc4jSpan;
import com.caoccao.swc4j.utils.SimpleList;
import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;

import java.util.List;

@SuppressWarnings("ThrowableNotThrown")
public class TestSanitizerSingleStatementChecker extends BaseTestSuiteCheckers {
    @BeforeEach
    public void beforeEach() {
        checker = new SanitizerSingleStatementChecker(SanitizerOptions.Default.toClone()
                .setKeywordExportEnabled(true)
                .setKeywordImportEnabled(true)
                .seal());
    }

    @Test
    public void testByteOrderMark() {
        for (String code : List.of("a();b();", "import a from 'a';", "#!/bin/js\na();", "eval('x')", "'😀' + eval('x')")) {
            String input = "\uFEFF" + code;
            SanitizerException plain = Assertions.catchThrowableOfType(SanitizerException.class, () -> checker.check(code));
            SanitizerException prefixed = Assertions.catchThrowableOfType(SanitizerException.class, () -> checker.check(input));
            Assertions.assertThat(prefixed.getDetailedMessage()).isEqualTo(plain.getDetailedMessage());
            Assertions.assertThat(prefixed.getCodeString()).isEqualTo(input);
            Assertions.assertThat(((BaseSanitizerChecker) checker).getCodeString()).isEqualTo(input);
        }
        SanitizerException exception = Assertions.catchThrowableOfType(SanitizerException.class, () -> checker.check("\uFEFF\uFEFFeval('x')"));
        Assertions.assertThat(exception.getDetailedMessage()).contains("Source: eval\n", "Start: 1\nEnd: 5");
    }

    @Test
    public void testInvalidCases() {
        SimpleList.of("", "   ", null).forEach(code ->
                assertException(
                        code,
                        SanitizerError.EmptyCodeString,
                        SanitizerError.EmptyCodeString.getFormat()));
        assertException(
                "a?.b.?.c",
                SanitizerError.ParsingError,
                """
                        SyntaxError: Expected ident
                          |
                        1 | a?.b.?.c
                          |      ~
                            at file:///main.js:1:6""");
        assertException(
                "1 +",
                SanitizerError.ParsingError,
                """
                        SyntaxError: Expression expected
                          |
                        1 | 1 +
                          |    ~
                            at file:///main.js:1:4""");
        assertException(
                "{ a: 1, b: 2 }",
                SanitizerError.ParsingError,
                """
                        SyntaxError: Expected ';', '}' or <eof>
                          |
                        1 | { a: 1, b: 2 }
                          |          ~
                            at file:///main.js:1:10""");
        assertException(
                ";;;",
                SanitizerError.NodeCountTooLarge,
                """
                        AST node count 3 is greater than the maximal AST node count 1.
                        Source: ;;;
                        Line: 1
                        Column: 1
                        Start: 0
                        End: 3""");
        assertException(
                "import a from 'a';",
                SanitizerError.InvalidNode,
                """
                        Import Declaration is unexpected. Expecting Statement in Single Statement.
                        Source: import a from 'a';
                        Line: 1
                        Column: 1
                        Start: 0
                        End: 18""");
        assertException(
                "export const a = {};",
                SanitizerError.InvalidNode,
                """
                        Export Declaration is unexpected. Expecting Statement in Single Statement.
                        Source: export const a = {};
                        Line: 1
                        Column: 1
                        Start: 0
                        End: 20""");
    }

    @Test
    public void testSourceLimit() {
        for (String prefix : List.of("", "\uFEFF")) {
            for (int position : List.of(79, 80, 81)) {
                String value = "a".repeat(position - 1) + "😀";
                var node = new Swc4jAstStr(value, null, new Swc4jSpan(0, value.length(), 1, 1));
                String message = SanitizerException.emptyCodeString().setNode(node).setCodeString(prefix + value).getDetailedMessage();
                Assertions.assertThat(message).contains("Source: " + (position == 79 ? value : "a".repeat(position - 1)) + "\nLine:");
            }
            var node = new Swc4jAstStr("", null, new Swc4jSpan(0, 2, 1, 1));
            String message = SanitizerException.emptyCodeString().setNode(node).setCodeString(prefix + "\u2028\u2029").getDetailedMessage();
            Assertions.assertThat(message).contains("Source: \\u2028\\u2029\n");
        }
    }

    @Test
    public void testValidCases() throws SanitizerException {
        List<String> statements = List.of(
                "() => 1", "() => {}", "(a, b) => {}",
                "function a() {}", "{ a; b; }", "const a;",
                "const a = Object;",
                "1", "'a'", "1 + 1", "a == b", "[1,2,3]", "x = { a: 1, b: 2, c: 3 }",
                "a?.b", "a?.b?.c?.d", "a?.['b']", "a?.b()");
        for (String statement : statements) {
            checker.check(statement);
        }
    }
}
