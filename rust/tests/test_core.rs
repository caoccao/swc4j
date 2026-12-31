/*
* Copyright (c) 2024-2027. caoccao.com Sam Cao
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

use swc_ext::swc::common::{comments::CommentKind, BytePos, Span, DUMMY_SP};
use swc4j::span_utils::ByteToIndexMap;
use swc_ext::{JsxClassicOptions, JsxRuntime};

use enums::*;
use swc4j::token_utils::{to_swc4j_token, Swc4jToken};
use swc4j::*;

#[test]
fn test_get_version() {
  assert_eq!(core::get_version(), "3.0.0");
}

#[test]
fn test_parse_mode_java_ids() {
  assert_eq!(swc_ext::ParseMode::Program, ParseMode::default());
  for (id, mode) in [(0, ParseMode::Program), (1, ParseMode::Module), (2, ParseMode::Script)] {
    assert_eq!(id, mode.get_id());
    assert_eq!(mode, ParseMode::parse_by_id(id));
  }
  assert_eq!(ParseMode::Program, ParseMode::parse_by_id(-1));
}

#[test]
fn test_parse_jsx_with_default_options() {
  let code = String::from("import React from 'react';\n")
    + "import './App.css';\n"
    + "function App() {\n"
    + "    return (\n"
    + "        <h1> Hello World! </h1>\n"
    + "    );\n"
    + "}\n"
    + "export default App;";
  let options = options::ParseOptions {
    media_type: MediaType::Jsx,
    ..Default::default()
  };
  let output = core::parse(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  assert!(matches!(output.parse_mode, ParseMode::Module));
  assert_eq!(MediaType::Jsx, output.media_type);
}

#[test]
fn test_parse_typescript_with_capture_tokens() {
  let code = "function add(a:number, b:number) { return a+b; }";
  let options = options::ParseOptions {
    capture_tokens: true,
    media_type: MediaType::TypeScript,
    ..Default::default()
  };
  let output = core::parse(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  assert!(matches!(output.parse_mode, ParseMode::Script));
  assert!(output.tokens.is_some());
  let tokens = output.tokens.unwrap();
  assert_eq!(18, tokens.len());
  let java_tokens: Vec<Swc4jToken> = tokens.iter().map(|token| to_swc4j_token(code, token)).collect();
  assert!(matches!(java_tokens[0], Swc4jToken::Keyword(TokenType::Function)));
  assert!(matches!(&java_tokens[1], Swc4jToken::IdentOther(name) if name == "add"));
  assert!(matches!(java_tokens[2], Swc4jToken::GenericOperator(TokenType::LParen)));
  assert!(matches!(&java_tokens[3], Swc4jToken::IdentOther(name) if name == "a"));
  assert!(matches!(&java_tokens[5], Swc4jToken::IdentKnown(name) if name == "number"));
  assert!(matches!(java_tokens[12], Swc4jToken::Keyword(TokenType::Return)));
  assert!(matches!(java_tokens[14], Swc4jToken::BinaryOperator(TokenType::Add)));
  assert!(tokens[0].had_line_break);
  assert!(!tokens[1].had_line_break);
  assert!(!tokens[2].had_line_break);
  assert!(!tokens[3].had_line_break);
  assert!(!tokens[12].had_line_break);
  assert_eq!(BytePos(1), tokens[0].span.lo);
  assert_eq!(BytePos(9), tokens[0].span.hi);
}

/// The tokens of a script with captured tokens, as Java receives them.
fn java_tokens(code: &str, media_type: MediaType) -> Vec<Swc4jToken> {
  let options = options::ParseOptions {
    capture_tokens: true,
    media_type,
    parse_mode: ParseMode::Script,
    ..Default::default()
  };
  let output = core::parse(code.to_owned(), &options, &mut None).unwrap();
  let tokens = output.tokens.unwrap();
  tokens.iter().map(|token| to_swc4j_token(code, token)).collect()
}

#[test]
fn test_parse_tokens_after_html_comment() {
  // The lexer skips the comment while it reads the next token, so the span
  // of the token includes the comment, but its text does not.
  let first = |code: &str| java_tokens(code, MediaType::JavaScript).remove(0);
  for space in ["\n", "\n\u{a0}", "\n\u{2003}", "\n/* a */ ", "\n/*/ a */ ", "\n/*/\u{1f4a5}*/"] {
    let prefix = format!("<!-- c{space}");
    let token = first(&format!("{prefix}async function f() {{}}"));
    assert!(matches!(&token, Swc4jToken::IdentKnown(text) if text == "async"), "{token:?}");
    let token = first(&format!("{prefix}get = 1;"));
    assert!(matches!(&token, Swc4jToken::IdentKnown(text) if text == "get"), "{token:?}");
    let token = first(&format!("{prefix}1n;"));
    assert!(matches!(&token, Swc4jToken::BigInt { raw } if raw == "1n"), "{token:?}");
    let token = first(&format!("{prefix}123;"));
    assert!(matches!(&token, Swc4jToken::Num { raw, .. } if raw == "123"), "{token:?}");
    let token = first(&format!("{prefix}\"<!-- abc\";"));
    assert!(
      matches!(&token, Swc4jToken::Str { raw, value } if raw == "\"<!-- abc\"" && value == "<!-- abc"),
      "{token:?}"
    );
    let token = first(&format!("{prefix}out = 1;"));
    assert!(matches!(&token, Swc4jToken::IdentOther(text) if text == "out"), "{token:?}");
    let token = first(&format!("{prefix}override = 1;"));
    assert!(matches!(&token, Swc4jToken::IdentOther(text) if text == "override"), "{token:?}");
  }
  // A template is split at its own backquote, even with one in the comment.
  let tokens = java_tokens("<!-- `c\n`a${x}b`", MediaType::JavaScript);
  assert!(matches!(tokens[0], Swc4jToken::GenericOperator(TokenType::BackQuote)));
  assert!(matches!(&tokens[1], Swc4jToken::Template { raw, cooked: Some(cooked) } if raw == "a" && cooked == "a"));
  // The same after a closing HTML-style comment at the start of a line.
  let tokens = java_tokens("x\n--> c\n0x1n", MediaType::JavaScript);
  assert!(matches!(&tokens[1], Swc4jToken::BigInt { raw } if raw == "0x1n"), "{:?}", tokens[1]);
}

#[test]
fn test_span_lines_after_each_line_terminator() {
  // A line ends at LF, CR, U+2028 and U+2029, and a CRLF ends one line.
  let code = "a;\rb;\u{2028}c;\u{2029}d;\r\ne;";
  let mut map = ByteToIndexMap::new();
  let positions: Vec<usize> = ["b", "c", "d", "e"].iter().map(|name| code.find(name).unwrap() + 1).collect();
  for position in &positions {
    map.register_by_byte_pos(&BytePos(*position as u32));
  }
  map.update_by_str(code);
  let lines: Vec<(u32, u32)> = positions
    .iter()
    .map(|position| {
      let span_ex = map.get_span_ex_by_byte_pos(&BytePos(*position as u32));
      (span_ex.line, span_ex.column)
    })
    .collect();
  assert_eq!(vec![(2, 1), (3, 1), (4, 1), (5, 1)], lines);
  // A node without a span, such as one that a plugin created, has the dummy
  // span, also in a debug build.
  map.register_by_span(&DUMMY_SP);
  let span_ex = map.get_span_ex_by_span(&DUMMY_SP);
  assert_eq!((0, 0, 0, 0), (span_ex.start, span_ex.end, span_ex.line, span_ex.column));
}

#[test]
fn test_big_int_raw_values() {
  // A BigInt from Java has the value of its raw text, in every radix.
  let value = |raw: &str| ast_utils::parse_big_int_raw(raw).map(|value| value.to_string()).ok();
  assert_eq!(Some("255".to_owned()), value("0xFFn"));
  assert_eq!(Some("255".to_owned()), value("0XFFn"));
  assert_eq!(Some("5".to_owned()), value("0b101n"));
  assert_eq!(Some("63".to_owned()), value("0o77n"));
  assert_eq!(Some("1000".to_owned()), value("1_000n"));
  assert_eq!(Some("0".to_owned()), value("0n"));
  assert_eq!(Some("255".to_owned()), value("0xF_Fn"));
  // A literal type can have a minus sign.
  assert_eq!(Some("-1".to_owned()), value("-1n"));
  assert_eq!(Some("0".to_owned()), value("-0n"));
  assert_eq!(Some("-31".to_owned()), value("-0x1Fn"));
  assert_eq!(Some("-10".to_owned()), value("-1_0n"));
  for raw in ["-n", "--1n", "- 1n", "+1n", "-01n", "-_1n", "-0xn", "", "123", "123x", "1__2n", "_1n", "1_n", "0x_1n", "0xn", "n", "12a3n", "01n", "0_1n", "0x-1n", "0x+fn", "١n", "0xGn", "0b2n"] {
    assert_eq!(None, value(raw), "{raw}");
  }
}

#[test]
fn test_parse_typescript_with_default_options() {
  let code = "function add(a:number, b:number) { return a+b; }";
  let options = options::ParseOptions {
    media_type: MediaType::TypeScript,
    ..Default::default()
  };
  let output = core::parse(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  assert!(matches!(output.parse_mode, ParseMode::Script));
  assert!(output.tokens.is_none());
}

#[test]
fn test_parse_typescript_with_comments() {
  let code = "let a: /* Comment 1 */ number = 1; // Comment 2";
  let options = options::ParseOptions {
    media_type: MediaType::TypeScript,
    capture_comments: true,
    ..Default::default()
  };
  let output = core::parse(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  let comments = output.comments.unwrap();
  let all_comments = comments.get_vec();
  assert_eq!(2, all_comments.len());
  assert_eq!(CommentKind::Block, all_comments[0].kind);
  assert_eq!(
    Span {
      lo: BytePos(8),
      hi: BytePos(23),
      ..Default::default()
    },
    all_comments[0].span
  );
  assert_eq!(" Comment 1 ", all_comments[0].text.as_str());
  assert_eq!(CommentKind::Line, all_comments[1].kind);
  assert_eq!(
    Span {
      lo: BytePos(36),
      hi: BytePos(48),
      ..Default::default()
    },
    all_comments[1].span
  );
  assert_eq!(" Comment 2", all_comments[1].text.as_str());
  let leading_comment_map = comments.leading_map();
  assert_eq!(1, leading_comment_map.len());
  let tailing_comment_map = comments.trailing_map();
  assert_eq!(1, tailing_comment_map.len());
}

#[test]
fn test_parse_wrong_media_type() {
  let code = "function add(a:number, b:number) { return a+b; }";
  let expected_message = String::from("SyntaxError: Expected ',', got ':'\n")
    + "  |\n"
    + "1 | function add(a:number, b:number) { return a+b; }\n"
    + "  |               ~\n"
    + "    at file:///main.js:1:15";
  let options = options::ParseOptions {
    media_type: MediaType::JavaScript,
    ..Default::default()
  };
  let output = core::parse(code.to_owned(), &options, &mut None);
  assert!(output.is_err());
  let err = output.err().unwrap();
  let output_message = err.to_string();
  assert_eq!(expected_message, output_message);
}

#[test]
fn test_transform_with_default_options() {
  let code = "function add(a:number, b:number) { return a+b; }";
  let expected_code = "function add(a:number,b:number){return a+b;}\n";
  let expected_source_map_prefix = "//# sourceMappingURL=data:application/json;base64,";
  let options = options::TransformOptions {
    media_type: MediaType::TypeScript,
    ..Default::default()
  };
  let output = core::transform(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  assert_eq!(MediaType::TypeScript, output.media_type);
  assert!(matches!(output.parse_mode, ParseMode::Script));
  let output_code = output.code;
  assert_eq!(expected_code, &output_code[0..expected_code.len()]);
  assert!(output_code[expected_code.len()..].starts_with(expected_source_map_prefix));
}

#[test]
fn test_transpile_jsx_with_custom_jsx_factory() {
  let code = String::from("import React from 'react';\n")
    + "import './App.css';\n"
    + "function App() {\n"
    + "    return (\n"
    + "        <h1> Hello World! </h1>\n"
    + "    );\n"
    + "}\n"
    + "export default App;";
  let expected_code = String::from("import React from 'react';\n")
    + "import './App.css';\n"
    + "function App() {\n"
    + "  return CustomJsxFactory.createElement(\"h1\", null, \" Hello World! \");\n"
    + "}\n"
    + "export default App;\n";
  let expected_source_map_prefix = "//# sourceMappingURL=data:application/json;base64,";
  let options = options::TranspileOptions {
    jsx: Some(JsxRuntime::Classic(JsxClassicOptions {
      factory: "CustomJsxFactory.createElement".into(),
      fragment_factory: "React.Fragment".into(),
    })),
    media_type: MediaType::Jsx,
    ..Default::default()
  };
  let output = core::transpile(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  assert!(matches!(output.parse_output.parse_mode, ParseMode::Module));
  let output_code = output.code;
  assert_eq!(expected_code, &output_code[0..expected_code.len()]);
  assert!(output_code[expected_code.len()..].starts_with(expected_source_map_prefix));
}

#[test]
fn test_transpile_jsx_with_default_options() {
  let code = String::from("import React from 'react';\n")
    + "import './App.css';\n"
    + "function App() {\n"
    + "    return (\n"
    + "        <h1> Hello World! </h1>\n"
    + "    );\n"
    + "}\n"
    + "export default App;";
  let expected_code = String::from("import React from 'react';\n")
    + "import './App.css';\n"
    + "function App() {\n"
    + "  return React.createElement(\"h1\", null, \" Hello World! \");\n"
    + "}\n"
    + "export default App;\n";
  let expected_source_map_prefix = "//# sourceMappingURL=data:application/json;base64,";
  let options = options::TranspileOptions {
    media_type: MediaType::Jsx,
    jsx: Some(JsxRuntime::default()),
    ..Default::default()
  };
  let output = core::transpile(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  assert!(matches!(output.parse_output.parse_mode, ParseMode::Module));
  assert_eq!(MediaType::Jsx, output.parse_output.media_type);
  let output_code = output.code;
  assert_eq!(expected_code, &output_code[0..expected_code.len()]);
  assert!(output_code[expected_code.len()..].starts_with(expected_source_map_prefix));
}

#[test]
fn test_transpile_type_script_with_inline_source_map() {
  let code = "function add(a:number, b:number) { return a+b; }";
  let expected_code = "function add(a, b) {\n  return a + b;\n}\n";
  let expected_source_map_prefix = "//# sourceMappingURL=data:application/json;base64,";
  let options = options::TranspileOptions::default();
  let output = core::transpile(code.to_owned(), &options, &mut None);
  assert!(output.is_ok());
  let output = output.unwrap();
  assert!(matches!(output.parse_output.parse_mode, ParseMode::Script));
  let output_code = output.code;
  assert_eq!(expected_code, &output_code[0..expected_code.len()]);
  assert!(output_code[expected_code.len()..].starts_with(expected_source_map_prefix));
}

#[test]
fn test_transpile_type_script_without_inline_source_map() {
  let code = "function add(a:number, b:number) { return a+b; }";
  let expected_code = "function add(a, b) {\n  return a + b;\n}\n";
  vec![enums::ParseMode::Module, enums::ParseMode::Script]
    .iter()
    .for_each(|parse_mode| {
      let options = options::TranspileOptions {
        parse_mode: parse_mode.clone(),
        source_map: enums::SourceMapOption::None,
        specifier: "file:///main.ts".to_owned(),
        ..Default::default()
      };
      let output = core::transpile(code.to_owned(), &options, &mut None);
      assert!(output.is_ok());
      let output = output.unwrap();
      let output_code = output.code;
      assert_eq!(expected_code, output_code);
      assert!(output.source_map.is_none());
    });
}

#[test]
fn test_transpile_wrong_media_type() {
  let code = "function add(a:number, b:number) { return a+b; }";
  let expected_message = String::from("SyntaxError: Expected ',', got ':'\n")
    + "  |\n"
    + "1 | function add(a:number, b:number) { return a+b; }\n"
    + "  |               ~\n"
    + "    at file:///main.js:1:15";
  let options = options::TranspileOptions {
    media_type: MediaType::JavaScript,
    ..Default::default()
  };
  let output = core::transpile(code.to_owned(), &options, &mut None);
  assert!(output.is_err());
  let err = output.err().unwrap();
  let output_message = err.to_string();
  assert_eq!(expected_message, output_message);
}
