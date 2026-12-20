/*
* Copyright (c) 2026. caoccao.com Sam Cao
* All rights reserved.

* Licensed under the Apache License, Version 2.0 (the "License");
* you may not use this file except in compliance with the License.
* You may obtain a copy of the License at

* http://www.apache.org/licenses/LICENSE-2.0

* Unless required by applicable law or agreed to in writing, software
* distributed under the License is distributed on an "AS IS" BASIS,
* WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
* See the License for the specific language governing permissions and
* limitations under the License.
*/

use swc_ext::swc::parser::{Token, TokenValue};
use swc_ext::*;

fn parse_text(name: &str, media_type: MediaType, code: &str, capture_tokens: bool) -> Result<ParsedSource, String> {
  parse(
    ParseParams {
      specifier: ModuleSpecifier::parse(&format!("file:///{name}")).unwrap(),
      text: code.to_owned(),
      media_type,
      capture_tokens,
      scope_analysis: false,
    },
    ParseMode::Program,
    |program, _| program,
  )
  .map_err(|err| err.to_string())
}

fn parse_error(name: &str, code: &str) -> String {
  match parse_text(name, MediaType::JavaScript, code, false) {
    Ok(_) => panic!("{name} should not parse"),
    Err(err) => err,
  }
}

#[test]
fn test_error_with_tabs() {
  let expected = "SyntaxError: Expression expected
  |
3 | \t\tlet a = ;
  |           ~
    at file:///a.js:3:13";
  assert_eq!(
    expected,
    parse_error("a.js", "function f() {\n\tif (true) {\n\t\tlet a = ;\n\t}\n}\n")
  );
}

#[test]
fn test_error_with_crlf() {
  let expected = "SyntaxError: Expression expected
  |
2 | const second = ;
  |                ~
    at file:///a.js:2:16";
  assert_eq!(
    expected,
    parse_error("a.js", "const first = 1;\r\nconst second = ;\r\n")
  );
}

#[test]
fn test_error_at_end_of_file() {
  // An error at the end of the file points after the last code.
  let expected = "SyntaxError: Expression expected
  |
1 | const value =
  |              ~
    at file:///a.js:1:14";
  assert_eq!(expected, parse_error("a.js", "const value =\n\n   \n\n"));
}

#[test]
fn test_error_in_long_line() {
  let values = (1..=60).map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
  let code = format!("const values = [{values}, ]; const broken = values.map((value) => value * 2;\n");
  let expected = "SyntaxError: Expected ',', got ';'
  |
1 | ..., 54, 55, 56, 57, 58, 59, 60, ]; const broken = values.map((value) => value * 2;
  |                                                                                   ~
    at file:///a.js:1:297";
  assert_eq!(expected, parse_error("a.js", &code));
}

#[test]
fn test_error_over_many_lines() {
  // Only the first two lines and the last line are shown, with their numbers.
  // 2.4.0 numbered the last line 3.
  let expected = "SyntaxError: Unterminated template
  |
1 | const text = `line 1
  |              ~~~~~~~
2 | line 2
  | ~~~~~~
  | ...
5 | 
  | ~
    at file:///a.js:1:14";
  assert_eq!(
    expected,
    parse_error("a.js", "const text = `line 1\nline 2\nline 3\nline 4\n")
  );
  // The numbers are as wide as the widest one.
  let expected = "SyntaxError: Unterminated template
   |
8  | const text = `line 8
   |              ~~~~~~~
9  | line 9
   | ~~~~~~
   | ...
11 | line 11
   | ~~~~~~~
    at file:///a.js:8:14";
  assert_eq!(
    expected,
    parse_error("a.js", "\n\n\n\n\n\n\nconst text = `line 8\nline 9\nline 10\nline 11")
  );
}

#[test]
fn test_error_after_other_line_terminators() {
  // A carriage return, a line separator and a paragraph separator end a line,
  // as a line feed does.
  for line_break in ["\r", "\u{2028}", "\u{2029}", "\r\n"] {
    let expected = "SyntaxError: Expression expected
  |
2 | let b = ;
  |         ~
    at file:///a.js:2:9";
    let code = format!("let a = 1;{line_break}let b = ;");
    assert_eq!(expected, parse_error("a.js", &code), "{line_break:?}");
  }
}

#[test]
fn test_error_with_non_ascii_text() {
  let expected = "SyntaxError: Expression expected
  |
1 | const 名前 = \"🦕\" +;
  |                 ~
    at file:///a.js:1:17";
  assert_eq!(expected, parse_error("a.js", "const 名前 = \"🦕\" +;\n"));
}

#[test]
fn test_byte_order_mark() {
  let parsed = parse_text("a.js", MediaType::JavaScript, "\u{FEFF}const a = 1;", false).unwrap();
  assert_eq!("const a = 1;", &**parsed.text());
  let expected = "SyntaxError: Expression expected
  |
1 | const a = ;
  |           ~
    at file:///a.js:1:11";
  assert_eq!(expected, parse_error("a.js", "\u{FEFF}const a = ;"));
}

#[test]
fn test_parse_mode_by_media_type() {
  let is_script = |media_type, code| parse_text("a", media_type, code, false).unwrap().compute_is_script();
  assert!(is_script(MediaType::JavaScript, "const a = 1;"));
  assert!(!is_script(MediaType::JavaScript, "export const a = 1;"));
  assert!(is_script(MediaType::Cjs, "const a = require('a');"));
  assert!(!is_script(MediaType::Mjs, "const a = 1;"));
  assert!(!is_script(MediaType::Mts, "const a = 1;"));
  // `import x = require()` and `export =` make a TypeScript module a script.
  assert!(is_script(MediaType::Cts, "import a = require('a');\nexport = a;"));
  assert!(is_script(MediaType::TypeScript, "import a = require('a');"));
  // Wherever they are, and with type-only declarations before them.
  assert!(is_script(
    MediaType::Cts,
    "import type { T } from 't';\nimport a = require('a');\nexport = a;"
  ));
  // A CommonJS module with ES imports is still one, and cannot be transpiled.
  assert!(is_script(
    MediaType::TypeScript,
    "import { a } from 'a';\nimport b = require('b');"
  ));
  // An alias decides only if there are no ES imports or exports.
  assert!(is_script(MediaType::TypeScript, "import a = A.B;\nconst b = a;"));
  assert!(!is_script(
    MediaType::TypeScript,
    "import { A } from 'a';\nimport b = A.B;"
  ));
  assert!(!is_script(
    MediaType::TypeScript,
    "import type { T } from 't';\nconst a: T = 1;"
  ));
  // Everything in a declaration file is a type, so the first module
  // declaration decides, as in 2.4.0.
  assert!(!is_script(MediaType::Dts, "import * as a from 'a';\nexport = A;"));
  assert!(is_script(MediaType::Dts, "export = A;\nimport * as a from 'a';"));
}

fn tokens(media_type: MediaType, code: &str) -> Vec<(Token, String, bool)> {
  let parsed = parse_text("a", media_type, code, true).unwrap();
  parsed
    .tokens()
    .unwrap()
    .iter()
    .map(|token| {
      let text = code[token.span.lo.0 as usize - 1..token.span.hi.0 as usize - 1].to_owned();
      (token.token, text, token.had_line_break)
    })
    .collect()
}

#[test]
fn test_tokens_of_templates() {
  let expected = vec![
    (Token::BackQuote, "`".to_owned(), true),
    (Token::Template, "a".to_owned(), false),
    (Token::DollarLBrace, "${".to_owned(), false),
    (Token::Ident, "b".to_owned(), false),
    (Token::RBrace, "}".to_owned(), false),
    (Token::DollarLBrace, "${".to_owned(), false),
    (Token::Ident, "c".to_owned(), false),
    (Token::RBrace, "}".to_owned(), false),
    (Token::BackQuote, "`".to_owned(), false),
  ];
  assert_eq!(expected, tokens(MediaType::JavaScript, "`a${b}${c}`"));
}

#[test]
fn test_tokens_of_optional_chaining() {
  let kinds: Vec<Token> = tokens(MediaType::JavaScript, "a?.b").into_iter().map(|t| t.0).collect();
  assert_eq!(vec![Token::Ident, Token::QuestionMark, Token::Dot, Token::Ident], kinds);
}

#[test]
fn test_tokens_of_jsx() {
  let code = "const a = <div>\n  text\n</div>;";
  let expected = vec![
    (Token::Const, "const".to_owned(), true),
    (Token::Ident, "a".to_owned(), false),
    (Token::Eq, "=".to_owned(), false),
    (Token::JSXTagStart, "<".to_owned(), false),
    (Token::JSXName, "div".to_owned(), false),
    (Token::JSXTagEnd, ">".to_owned(), false),
    (Token::JSXText, "\n  text\n".to_owned(), false),
    (Token::JSXTagStart, "<".to_owned(), false),
    (Token::Slash, "/".to_owned(), false),
    (Token::JSXName, "div".to_owned(), false),
    (Token::JSXTagEnd, ">".to_owned(), false),
    (Token::Semi, ";".to_owned(), false),
  ];
  assert_eq!(expected, tokens(MediaType::Jsx, code));
}

#[test]
fn test_tokens_of_regular_expressions() {
  let parsed = parse_text("a.js", MediaType::JavaScript, "x = /a+b/gi;", true).unwrap();
  let regex = &parsed.tokens().unwrap()[2];
  assert_eq!(Token::Regex, regex.token);
  // The value is the position of the closing slash.
  assert!(matches!(regex.value, Some(TokenValue::Regex(end)) if end.0 == 9));
}

/// The kind, the text of the span and the text of `text_span` of each token.
fn token_texts(media_type: MediaType, code: &str) -> Vec<(Token, String, String)> {
  let parsed = parse_text("a", media_type, code, true).unwrap();
  let slice = |lo: u32, hi: u32| code[lo as usize - 1..hi as usize - 1].to_owned();
  parsed
    .tokens()
    .unwrap()
    .iter()
    .map(|token| {
      (
        token.token,
        slice(token.span.lo.0, token.span.hi.0),
        slice(token.text_span.lo.0, token.text_span.hi.0),
      )
    })
    .collect()
}

#[test]
fn test_tokens_after_html_comments() {
  // The span of the token after the comment includes the comment, with the
  // white space and comments after it. The text span is the token alone.
  let code = "<!-- a\n\u{a0}async function f() {}\nx = 1 <!-- b\n\u{2003}/* c */ get;\n--> d\n// e\n1n;";
  let tokens = token_texts(MediaType::JavaScript, code);
  let skipped: Vec<(Token, &str, &str)> = tokens
    .iter()
    .filter(|(_, text, own_text)| text != own_text)
    .map(|(token, text, own_text)| (*token, text.as_str(), own_text.as_str()))
    .collect();
  assert_eq!(
    vec![
      (Token::Async, "<!-- a\n\u{a0}async", "async"),
      (Token::Get, "<!-- b\n\u{2003}/* c */ get", "get"),
      (Token::BigInt, "--> d\n// e\n1n", "1n"),
    ],
    skipped
  );
  // A template is split at its own backquote.
  let tokens = token_texts(MediaType::JavaScript, "<!-- a\n`b${c}d`");
  assert_eq!((Token::BackQuote, "<!-- a\n`".to_owned(), "`".to_owned()), tokens[0]);
  assert_eq!((Token::Template, "b".to_owned(), "b".to_owned()), tokens[1]);
  // Optional chaining is split at its own question mark.
  let tokens = token_texts(MediaType::JavaScript, "a <!-- b\n?.c");
  assert_eq!((Token::QuestionMark, "<!-- b\n?".to_owned(), "?".to_owned()), tokens[1]);
  assert_eq!((Token::Dot, ".".to_owned(), ".".to_owned()), tokens[2]);
  // A template text and a string that look like a comment are not skipped.
  let tokens = token_texts(MediaType::JavaScript, "`${a}<!-- b`; '<!-- c'");
  assert_eq!((Token::Template, "<!-- b".to_owned(), "<!-- b".to_owned()), tokens[4]);
  assert_eq!((Token::Str, "'<!-- c'".to_owned(), "'<!-- c'".to_owned()), tokens[7]);
}

#[test]
fn test_tokens_after_merge_conflict_markers() {
  let tokens = token_texts(MediaType::TypeScript, "a;\n=======\nb;\n>>>>>>> c\nd;");
  assert_eq!((Token::Ident, "=======\nb".to_owned(), "b".to_owned()), tokens[2]);
  assert_eq!((Token::Ident, ">>>>>>> c\nd".to_owned(), "d".to_owned()), tokens[4]);
}
