/*
* Copyright (c) 2026-2027. caoccao.com Sam Cao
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
      capture_tokens,
      ..ParseParams::new(
        ModuleSpecifier::parse(&format!("file:///{name}")).unwrap(),
        code.to_owned(),
        media_type,
      )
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
  // A tab counts as two columns, and is shown as two spaces, so that the
  // underline is under the error whatever the width of a tab is where the
  // message is shown.
  let expected = "SyntaxError: Expression expected
  |
3 |     let a = ;
  |             ~
    at file:///a.js:3:13";
  assert_eq!(
    expected,
    parse_error("a.js", "function f() {\n\tif (true) {\n\t\tlet a = ;\n\t}\n}\n")
  );
}

#[test]
fn test_error_with_tabs_in_a_long_line() {
  // A long line is cut around the error after its tabs are expanded.
  let code = format!("\t{}\tlet a = ;", "x; ".repeat(60));
  let error = parse_error("a.js", &code);
  let lines: Vec<&str> = error.lines().collect();
  let underline = lines[3].find('~').unwrap();
  assert_eq!("=", &lines[2][underline - 2..underline - 1], "{error}");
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
fn test_parse_emission_options() {
  use swc_ext::swc::{ast::EsVersion, codegen::to_code};

  let code = r#"<p a="&amp;" b="\u{61}">é</p>"#;
  let emit = |minify, ascii_only, target| {
    let params = ParseParams {
      minify,
      ascii_only,
      target,
      ..ParseParams::new(
        ModuleSpecifier::parse("file:///a.jsx").unwrap(),
        code.to_owned(),
        MediaType::Jsx,
      )
    };
    let parsed = parse(params, ParseMode::Program, |program, _| {
      assert!(to_code(&program).contains(code));
      program
    })
    .unwrap();
    to_code(&*parsed.program())
  };
  assert!(emit(None, None, None).contains(code));
  assert!(emit(Some(true), None, None).contains("&#38;"));
  assert!(emit(None, Some(true), None).contains("&#233;"));
  assert!(emit(None, None, Some(EsVersion::Es5)).contains("&#92;u{61}"));
  assert!(emit(Some(false), Some(false), Some(EsVersion::Es2015)).contains(code));
}

#[test]
fn test_parse_emission_after_plugin() {
  for minify in [None, Some(false), Some(true)] {
    let mut params = ParseParams::new(
      ModuleSpecifier::parse("file:///a.js").unwrap(),
      "2 ** 3".to_owned(),
      MediaType::JavaScript,
    );
    params.minify = minify;
    let parsed = parse(params, ParseMode::Script, |mut program, _| {
      let stmt = program.as_mut_script().unwrap().body[0].as_mut_expr().unwrap();
      let left = &mut stmt.expr.as_mut_bin().unwrap().left;
      let number = left.as_mut_lit().unwrap().as_mut_num().unwrap();
      number.value = -2.0;
      number.raw = None;
      program
    })
    .unwrap();
    let program = parsed.program();
    let stmt = program.as_script().unwrap().body[0].as_expr().unwrap();
    let left = &stmt.expr.as_bin().unwrap().left;
    if minify.is_some() {
      assert!(left.is_paren());
    } else {
      assert_eq!(-2.0, left.as_lit().unwrap().as_num().unwrap().value);
    }
  }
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
fn test_tokens_after_block_comments_that_start_with_a_slash() {
  // `/*/` opens a block comment and does not close it.
  for (code, index, text, own_text) in [
    ("<!--c\n/*/ foo */1n", 0, "<!--c\n/*/ foo */1n", "1n"),
    ("x;\n--> c\n/*/ foo */123", 2, "--> c\n/*/ foo */123", "123"),
    ("a;\n=======\n/*/ foo */b", 2, "=======\n/*/ foo */b", "b"),
    ("a;\n>>>>>>> c\n/*/ foo */b", 2, ">>>>>>> c\n/*/ foo */b", "b"),
  ] {
    let tokens = token_texts(MediaType::TypeScript, code);
    assert_eq!(
      (text.to_owned(), own_text.to_owned()),
      (tokens[index].1.clone(), tokens[index].2.clone()),
      "{code}"
    );
  }
  // A supplementary character in the comment, and a template after it.
  let tokens = token_texts(MediaType::JavaScript, "var a=1; <!-- foo\n/*/\u{1f4a5}*/`x`");
  assert_eq!(
    (Token::BackQuote, "<!-- foo\n/*/\u{1f4a5}*/`".to_owned(), "`".to_owned()),
    tokens[5]
  );
  assert_eq!((Token::Template, "x".to_owned(), "x".to_owned()), tokens[6]);
}

#[test]
fn test_syntax_tree_after_html_comments() {
  // The parser reads the raw text of literals, the names of identifiers and
  // the first part of a template from spans that start with the comment, and
  // reads regular expressions and the other parts of templates again from the
  // start of such a span. The program is the same as without the comment,
  // with token capture or without.
  let cases = [
    ("<!--c\n1n", "1n;\n"),
    ("<!--c\n123", "123;\n"),
    ("<!--c\n\"abc\"", "\"abc\";\n"),
    ("<!--c\n/*/ d */`hello`", "`hello`;\n"),
    ("<!--c\n`a${b}c`", "`a${b}c`;\n"),
    ("`a${x\n<!-- c\n}b`", "`a${x}b`;\n"),
    ("x\n--> c\n`a`", "x`a`;\n"),
    ("x = <!--c\n/a/g", "x = /a/g;\n"),
    ("var get = 1;<!-- c\nget", "var get = 1;\nget;\n"),
    (
      "x = {\n<!-- c\n\"k\": 1,\n<!-- d\n2: 3}",
      "x = {\n  \"k\": 1,\n  2: 3\n};\n",
    ),
  ];
  let emit = EmitOptions {
    inline_sources: false,
    remove_comments: true,
    source_map: SourceMapOption::None,
  };
  for capture_tokens in [false, true] {
    for (code, expected) in cases {
      let parsed = parse_text("a.js", MediaType::JavaScript, code, capture_tokens).unwrap();
      let emitted = parsed.transpile(&TranspileOptions::default(), &emit).unwrap().text;
      assert_eq!(expected, emitted, "{code}");
      parse_text("a.mjs", MediaType::Mjs, &emitted, false).unwrap();
    }
  }
  // A template literal type.
  let parsed = parse_text("a.ts", MediaType::TypeScript, "type T =\n<!-- c\n`a${string}`;", false).unwrap();
  let program = format!("{:?}", parsed.program());
  assert!(program.contains("raw: \"a\"") && !program.contains("!--"), "{program}");
}

#[test]
fn test_tokens_after_merge_conflict_markers() {
  let tokens = token_texts(MediaType::TypeScript, "a;\n=======\nb;\n>>>>>>> c\nd;");
  assert_eq!((Token::Ident, "=======\nb".to_owned(), "b".to_owned()), tokens[2]);
  assert_eq!((Token::Ident, ">>>>>>> c\nd".to_owned(), "d".to_owned()), tokens[4]);
}

/// In a module, `await` is no name, so its operand can follow on the next line.
#[test]
fn test_await_before_line_break() {
  use swc_ext::swc::ast::{Expr, ModuleItem, Program, Stmt};
  let parse = |code: &str, mode| {
    let params = ParseParams::new(
      ModuleSpecifier::parse("file:///a.js").unwrap(),
      code.into(),
      MediaType::JavaScript,
    );
    let params = ParseParams {
      capture_tokens: true,
      ..params
    };
    parse(params, mode, |program, _| program)
  };
  for (code, mode) in [
    ("await\nb;", ParseMode::Module),
    ("await // comment\r\nb; export {};", ParseMode::Program),
    ("await /* \n */ b; export {};", ParseMode::Module),
    // This is no valid script.
    ("await\nb(await\nc);", ParseMode::Program),
  ] {
    let source = parse(code, mode).unwrap();
    let program = source.program();
    let Program::Module(module) = &*program else {
      panic!("{code}");
    };
    let ModuleItem::Stmt(Stmt::Expr(stmt)) = &module.body[0] else {
      panic!("{code}");
    };
    assert!(matches!(&*stmt.expr, Expr::Await(_)), "{code}");
    // The tokens still tell about the line break.
    assert!(source.tokens().unwrap()[1].had_line_break, "{code}");
  }
  // A script calls a function, and a class can have a field with this name.
  let source = parse("await\nb;", ParseMode::Program).unwrap();
  assert!(source.compute_is_script());
  let source = parse("export class A { await\n b = 1; }", ParseMode::Program).unwrap();
  let program = source.program();
  let ModuleItem::ModuleDecl(export) = &program.as_module().unwrap().body[0] else {
    panic!();
  };
  let class = export.as_export_decl().unwrap().decl.as_class().unwrap();
  assert_eq!(class.class.body.len(), 2);
}

/// The line break after `await` only ends a name. The token before the name tells which one it is.
#[test]
fn test_await_names_before_line_breaks() {
  let run = |name: &str, media_type, code: &str, capture_tokens| {
    let source = parse_text(name, media_type, code, capture_tokens)?;
    let emit = EmitOptions {
      inline_sources: false,
      remove_comments: true,
      source_map: SourceMapOption::None,
    };
    let output = source.transpile(&Default::default(), &emit);
    let output = output.map_err(|error| error.to_string())?;
    Ok::<_, String>(output.text.split_whitespace().collect::<Vec<_>>().join(" "))
  };
  for line_break in ["\n", "\r\n", " // comment\n", " /* \n */ ", "\u{2028}"] {
    for (code, expected) in [
      ("export const r = [...await|p];", "[ ...await p ]"),
      ("export const r = { ...await|p };", "{ ...await p }"),
      ("export const r = f(...await|p, await|q);", "f(...await p, await q)"),
      (
        "export const r = [ // text.\n await|p];",
        "export const r = [ await p ];",
      ),
      (
        "class A { await|x = 1 } export const r = await|p;",
        "class A { await; x = 1; } export const r = await p;",
      ),
      (
        "class A { static await|static x = 1 } f(await|p); export {};",
        "class A { static await; static x = 1; } f(await p);",
      ),
      (
        "class A { x = 1; await|['k'] = 2; m() {} } class B { await|*g() {} } export const r = await|p;",
        "class A { x = 1; await; ['k'] = 2; m() {} } class B { await; *g() {} } export const r = await p;",
      ),
      (
        "o./*a*/await|++o.await; export const r = await|p;",
        "o.await; ++o.await; export const r = await p;",
      ),
      ("o?.await|f(await|p); export {};", "o?.await; f(await p);"),
      (
        "export const r = `${await|p}${{ await: [await|q] }.await|}`;",
        "`${await p}${{ await: [ await q ] }.await}`",
      ),
      (
        "export const r = (await|/a/g).source;",
        "export const r = (await /a/g).source;",
      ),
      (
        "export const r = { a: await|p, m() { return { await|() {}, b: 1 }; } };",
        "a: await p,",
      ),
      (
        "if (a) { await|p } export const r = class extends (await|q) { [await|k] = 1 };",
        "if (a) { await p; } export const r = class extends (await q) { [await k] = 1; };",
      ),
    ] {
      let code = code.replace('|', line_break);
      for capture_tokens in [false, true] {
        let js = run("a.mjs", MediaType::Mjs, &code, capture_tokens).unwrap();
        assert!(js.contains(expected), "{code}\n{js}");
      }
    }
    // The members of types have no value either.
    for base in [
      "B.C",
      "class {}",
      "class extends class { x = { a: 1 } } {}",
      "(function () {})",
      "async function* f(a, b) { return {}; }",
      "function () {}.prototype",
      "new class { a() {} }().a",
      "{ a: 1 }.b",
      "f({}, () => { return {}; })",
      "f`${{}}`",
    ] {
      let members = format!("(class A extends {base} {{ await|x = 1 }}); ").repeat(40);
      let code = format!("{members}export const r = await|p;").replace('|', line_break);
      let js = run("a.mjs", MediaType::Mjs, &code, false).unwrap();
      assert!(js.ends_with("export const r = await p;"), "{base}\n{js}");
    }
    // A block after a class or a function is no body of a class.
    for before in [
      "class A {}",
      "class A extends class {} {}",
      "function f() {}",
      "{}",
      "x = {};",
    ] {
      let code = format!("{before} {{ await|p }} export {{}};").replace('|', line_break);
      let js = run("a.mjs", MediaType::Mjs, &code, false).unwrap();
      assert!(js.contains("{ await p; }"), "{before}\n{js}");
    }
    let code =
      "interface I { await|x: 1; y: { await|z: 1 } } type T = { await|w: 1 }; export const r = await|(p as I);";
    let js = run("a.mts", MediaType::Mts, &code.replace('|', line_break), false);
    assert_eq!("export const r = await p;", js.unwrap());
    // A script can have a function or a list with this name, whose expression goes on.
    for (code, expected) in [
      ("const r = await|(42);", "const r = await(42);"),
      ("const r = await|[0];", "const r = await[0];"),
      ("const r = await|`text`;", "const r = await`text`;"),
      ("const r = await|.name;", "const r = await.name;"),
      ("f(await|(1), 2);", "f(await(1), 2);"),
      ("await|f();", "await; f();"),
      ("class A { await|x = 1 }", "class A { await; x = 1; }"),
      // The name can also belong to a function.
      (
        "function f(await) { return await|(42); }",
        "function f(await) { return await(42); }",
      ),
      (
        "() => { const await = [1]; return await|[0]; };",
        "()=>{ const await = [ 1 ]; return await[0]; };",
      ),
      (
        "class A { m(await) { return await|`a`; } }",
        "class A { m(await) { return await`a`; } }",
      ),
      (
        "async () => ({ m(await) { return await|(1); }, n: await|(1) });",
        "async ()=>({ m (await) { return await(1); }, n: await 1 });",
      ),
    ] {
      let code = code.replace('|', line_break);
      for capture_tokens in [false, true] {
        for (name, media_type) in [("a.js", MediaType::JavaScript), ("a.ts", MediaType::TypeScript)] {
          let js = run(name, media_type, &code, capture_tokens).unwrap();
          assert_eq!(expected, js, "{code}");
        }
      }
    }
  }
}

#[test]
fn test_decorators_of_exported_classes() {
  for (name, media_type) in [("a.mjs", MediaType::Mjs), ("a.ts", MediaType::TypeScript)] {
    for code in [
      "@d export class A {}",
      "export default @d class {}",
      "@d @e export default class {}",
    ] {
      assert!(parse_text(name, media_type, code, false).is_ok(), "{code}");
    }
    for code in ["@d export @e class A {}", "@d export default @e class {}"] {
      let error = parse_text(name, media_type, code, false).err().unwrap();
      assert!(error.to_string().contains("Decorators may not appear after"), "{error}");
    }
  }
}

/// The output of a `.cts` file can also be a module.
#[test]
fn test_await_before_line_breaks_in_cts() {
  let run = |code: &str, module_kind| {
    let source = parse_text("a.cts", MediaType::Cts, code, false).unwrap();
    let options = TranspileOptions {
      module_kind: Some(module_kind),
      ..Default::default()
    };
    let emit = EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    };
    let output = source.transpile(&options, &emit);
    output.map_or_else(|error| format!("error: {error}"), |output| output.text)
  };
  for (code, one_line) in [
    ("export const r = await\n  (42);", "export const r = await (42);"),
    ("f(await\n  p); export {};", "f(await p); export {};"),
  ] {
    let js = run(code, ModuleKind::Esm);
    assert!(js.contains("await") && !js.starts_with("error: "), "{code}\n{js}");
    assert_eq!(run(one_line, ModuleKind::Esm).lines().next(), js.lines().next());
    assert!(run(code, ModuleKind::Cjs).starts_with("error: "), "{code}");
  }
}
