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
    |program| program,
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
  // Only the first two lines and the last line are shown.
  let expected = "SyntaxError: Unterminated template
  |
1 | const text = `line 1
  |              ~~~~~~~
2 | line 2
  | ~~~~~~
  | ...
3 | 
  | ~
    at file:///a.js:1:14";
  assert_eq!(
    expected,
    parse_error("a.js", "const text = `line 1\nline 2\nline 3\nline 4\n")
  );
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
  assert!(!is_script(
    MediaType::TypeScript,
    "import { a } from 'a';\nimport b = require('b');"
  ));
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
