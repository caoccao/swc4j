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

use std::collections::HashSet;
use std::mem;

use swc_atoms::{Atom, Wtf8Atom};
use swc_common::{BytePos, Span};
use swc_ecma_ast::{EsVersion, JSXClosingElement, JSXClosingFragment, JSXOpeningElement, JSXOpeningFragment, Program};
use swc_ecma_parser::error::Error;
use swc_ecma_parser::input::Tokens;
use swc_ecma_parser::unstable::{Token, TokenAndSpan as SwcTokenAndSpan, TokenFlags, TokenValue};
use swc_ecma_parser::{Context, SyntaxFlags};
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

/// A captured token. Its kind and value come from swc's lexer, with a few
/// tokens split or renamed so that they match the tokens that swc4j reports:
///
/// - A template part becomes a backquote, the text, and `${` or a backquote.
///   Empty text produces no token.
/// - `?.` becomes `?` and `.`.
/// - `</` becomes a JSX tag start and `/`.
/// - `<` and `>` around a JSX tag become a JSX tag start and end.
/// - JSX text, and the token after it, are never after a line break, because
///   the line break is part of the text.
///
/// The lexer skips an HTML-style comment (`<!--`, or `-->` at the start of a
/// line) or a merge conflict marker while it reads the next token, so the span
/// of that token starts at the comment. `text_span` is the span of the token's
/// own text.
#[derive(Debug, Clone)]
pub struct TokenAndSpan {
  pub token: Token,
  /// The value of a literal, a JSX name or text, an error, or the unescaped
  /// spelling of a word that contains Unicode escapes.
  pub value: Option<TokenValue>,
  /// The span that the parser reports, which includes a skipped HTML-style
  /// comment or merge conflict marker before the token.
  pub span: Span,
  /// The span of the token's own text. It differs from `span` only after an
  /// HTML-style comment or a merge conflict marker.
  pub text_span: Span,
  pub had_line_break: bool,
}

#[derive(Clone)]
pub(crate) struct Captured {
  token: Token,
  value: Option<TokenValue>,
  span: Span,
  had_line_break: bool,
}

/// Passes the tokens of a lexer to the parser and records each of them with
/// its value. The parser reads some tokens again after going back, so a token
/// replaces the ones that do not end before it.
#[derive(Clone)]
pub(crate) struct CapturingTokens<I> {
  inner: I,
  captured: Vec<Captured>,
}

impl<I: Tokens> CapturingTokens<I> {
  pub fn new(inner: I) -> Self {
    CapturingTokens {
      inner,
      captured: vec![],
    }
  }

  pub fn take(&mut self) -> Vec<Captured> {
    mem::take(&mut self.captured)
  }

  fn record(&mut self, next: SwcTokenAndSpan) -> SwcTokenAndSpan {
    while self.captured.last().is_some_and(|last| last.span.lo >= next.span.lo) {
      self.captured.pop();
    }
    if next.token != Token::Eof {
      self.captured.push(Captured {
        token: next.token,
        value: self.inner.clone_token_value(),
        span: next.span,
        had_line_break: next.had_line_break,
      });
    }
    next
  }
}

/// Forwards the methods that produce a token, and records the token.
macro_rules! record {
  ($($name:ident($($arg:ident: $ty:ty),*);)*) => {
    $(fn $name(&mut self, $($arg: $ty),*) -> SwcTokenAndSpan {
      let next = self.inner.$name($($arg),*);
      self.record(next)
    })*
  };
}

/// Forwards the other methods unchanged.
macro_rules! forward {
  ($(fn $name:ident(&self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?;)*) => {
    $(fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
      self.inner.$name($($arg),*)
    })*
  };
}

macro_rules! forward_mut {
  ($(fn $name:ident(&mut self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?;)*) => {
    $(fn $name(&mut self $(, $arg: $ty)*) $(-> $ret)? {
      self.inner.$name($($arg),*)
    })*
  };
}

impl<I: Tokens> Tokens for CapturingTokens<I> {
  type Checkpoint = (usize, I::Checkpoint);

  fn checkpoint_save(&self) -> Self::Checkpoint {
    (self.captured.len(), self.inner.checkpoint_save())
  }

  fn checkpoint_load(&mut self, checkpoint: Self::Checkpoint) {
    self.captured.truncate(checkpoint.0);
    self.inner.checkpoint_load(checkpoint.1);
  }

  fn try_load_lookahead(&mut self, checkpoint: Self::Checkpoint) -> bool {
    self.inner.try_load_lookahead(checkpoint.1)
  }

  fn update_token_flags(&mut self, f: impl FnOnce(&mut TokenFlags)) {
    self.inner.update_token_flags(f);
  }

  record! {
    first_token();
    next_token();
    scan_jsx_token();
    scan_jsx_open_el_terminal_token();
    rescan_jsx_open_el_terminal_token(reset: BytePos);
    rescan_jsx_token(reset: BytePos);
    rescan_type_gt(span: Span);
    scan_jsx_identifier(start: BytePos);
    scan_jsx_attribute_value();
    rescan_template_token(start: BytePos, start_with_back_tick: bool);
  }

  forward! {
    fn ctx(&self) -> Context;
    fn syntax(&self) -> SyntaxFlags;
    fn target(&self) -> EsVersion;
    fn read_string(&self, span: Span) -> &str;
    fn read_atom(&self, span: Span) -> Atom;
    fn start_pos(&self) -> BytePos;
    fn end_pos(&self) -> BytePos;
    fn has_errors(&self) -> bool;
    fn diagnostic_checkpoint_save(&self) -> (usize, usize);
    fn token_flags(&self) -> TokenFlags;
    fn clone_token_value(&self) -> Option<TokenValue>;
    fn get_token_value(&self) -> Option<&TokenValue>;
  }

  forward_mut! {
    fn ctx_mut(&mut self) -> &mut Context;
    fn set_ctx(&mut self, ctx: Context);
    fn set_expr_allowed(&mut self, allow: bool);
    fn set_next_regexp(&mut self, start: Option<BytePos>);
    fn add_error(&mut self, error: Error);
    fn add_module_mode_error(&mut self, error: Error);
    fn take_errors(&mut self) -> Vec<Error>;
    fn take_script_module_errors(&mut self) -> Vec<Error>;
    fn diagnostic_checkpoint_load(&mut self, checkpoint: (usize, usize));
    fn set_defer_comments(&mut self, defer: bool);
    fn swap_defer_comments(&mut self, defer: bool) -> Option<bool>;
    fn finalize_comments(&mut self);
    fn take_token_value(&mut self) -> Option<TokenValue>;
    fn set_token_value(&mut self, token_value: Option<TokenValue>);
  }
}

/// The positions of the `<` and `>` that delimit JSX tags. The lexer reports
/// most of them as comparison operators.
#[derive(Default)]
struct JsxTagPositions {
  starts: HashSet<BytePos>,
  ends: HashSet<BytePos>,
}

impl JsxTagPositions {
  fn add(&mut self, span: Span) {
    self.starts.insert(span.lo);
    self.ends.insert(span.hi - BytePos(1));
  }
}

impl Visit for JsxTagPositions {
  noop_visit_type!();

  fn visit_jsx_opening_element(&mut self, element: &JSXOpeningElement) {
    self.add(element.span);
    element.visit_children_with(self);
  }

  fn visit_jsx_closing_element(&mut self, element: &JSXClosingElement) {
    self.add(element.span);
  }

  fn visit_jsx_opening_fragment(&mut self, fragment: &JSXOpeningFragment) {
    self.add(fragment.span);
  }

  fn visit_jsx_closing_fragment(&mut self, fragment: &JSXClosingFragment) {
    self.add(fragment.span);
  }
}

/// Whether a character is white space or a line terminator in JavaScript.
fn is_js_space(c: char) -> bool {
  c == '\u{FEFF}' || (c.is_whitespace() && c != '\u{85}')
}

fn is_line_terminator(c: char) -> bool {
  matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Whether a text starts with something that the lexer skips to the end of
/// the line while it reads a token: an HTML-style comment, or a merge
/// conflict marker, which is seven `<`, `=` or `>`.
fn starts_with_skipped_line(text: &str) -> bool {
  text.starts_with("<!--")
    || text.starts_with("-->")
    || text.starts_with("<<<<<<< ")
    || text.starts_with(">>>>>>> ")
    || text.starts_with("=======")
}

/// The offset in `text` after white space and comments, from `offset` on.
fn skip_space(text: &str, mut offset: usize) -> usize {
  loop {
    let rest = &text[offset..];
    if let Some(c) = rest.chars().next().filter(|c| is_js_space(*c)) {
      offset += c.len_utf8();
    } else if rest.starts_with("//") {
      offset += rest.find(is_line_terminator).unwrap_or(rest.len());
    } else if rest.starts_with("/*") {
      offset += rest.find("*/").map_or(rest.len(), |end| end + 2);
    } else {
      return offset;
    }
  }
}

/// The offset in a token's text where the token itself starts. It is not 0
/// only if the text starts with an HTML-style comment or a merge conflict
/// marker that the lexer skipped, which may be followed by more white space
/// and comments.
fn own_text_offset(text: &str) -> usize {
  let mut offset = 0;
  while starts_with_skipped_line(&text[offset..]) {
    let rest = &text[offset..];
    offset += rest.find(is_line_terminator).unwrap_or(rest.len());
    offset = skip_space(text, offset);
  }
  // A token is never empty, so a text that is skipped to its end is the
  // token itself.
  if offset < text.len() { offset } else { 0 }
}

/// Turns the captured tokens into the tokens that swc4j reports.
pub(crate) fn finish_tokens(text: &str, program: &Program, captured: Vec<Captured>) -> Vec<TokenAndSpan> {
  let mut jsx_tags = JsxTagPositions::default();
  program.visit_with(&mut jsx_tags);
  let mut tokens = Vec::with_capacity(captured.len());
  // `text_lo` is where the token's own text starts, which is `lo` unless the
  // span starts with a skipped comment.
  let mut push = |token: Token, value: Option<TokenValue>, (lo, text_lo, hi): (u32, u32, u32), had_line_break: bool| {
    tokens.push(TokenAndSpan {
      token,
      value,
      span: Span::new(BytePos(lo), BytePos(hi)),
      text_span: Span::new(BytePos(text_lo), BytePos(hi)),
      had_line_break,
    })
  };
  let mut after_jsx_text = false;
  for Captured {
    token,
    value,
    span,
    had_line_break,
  } in captured
  {
    let had_line_break = had_line_break && !after_jsx_text && token != Token::JSXText;
    after_jsx_text = token == Token::JSXText;
    let (lo, hi) = (span.lo.0, span.hi.0);
    // JSX text and the rest of a template are text that the lexer does not
    // skip comments in.
    let text_lo = match token {
      Token::JSXText | Token::TemplateMiddle | Token::TemplateTail => lo,
      _ => lo + own_text_offset(text.get(lo as usize - 1..hi as usize - 1).unwrap_or_default()) as u32,
    };
    match token {
      Token::OptionalChain => {
        push(Token::QuestionMark, None, (lo, text_lo, text_lo + 1), had_line_break);
        push(Token::Dot, None, (text_lo + 1, text_lo + 1, hi), false);
      }
      Token::LessSlash => {
        push(Token::JSXTagStart, None, (lo, text_lo, text_lo + 1), had_line_break);
        push(Token::Slash, None, (text_lo + 1, text_lo + 1, hi), false);
      }
      Token::Lt if jsx_tags.starts.contains(&span.lo) => {
        push(Token::JSXTagStart, None, (lo, text_lo, hi), had_line_break)
      }
      Token::Gt if jsx_tags.ends.contains(&span.lo) => push(Token::JSXTagEnd, None, (lo, text_lo, hi), had_line_break),
      Token::Template
      | Token::NoSubstitutionTemplateLiteral
      | Token::TemplateHead
      | Token::TemplateMiddle
      | Token::TemplateTail => {
        let opens = matches!(token, Token::NoSubstitutionTemplateLiteral | Token::TemplateHead);
        let closes = matches!(token, Token::NoSubstitutionTemplateLiteral | Token::TemplateTail);
        // A middle or tail part starts after `}`, which is a token of its own.
        let content_lo = if opens { text_lo + 1 } else { lo };
        let content_hi = if closes { hi - 1 } else { hi - 2 };
        if opens {
          push(Token::BackQuote, None, (lo, text_lo, content_lo), had_line_break);
        }
        if content_lo < content_hi {
          let cooked = match value {
            Some(TokenValue::Template(cooked)) => cooked,
            _ => Ok(Wtf8Atom::from(
              text
                .get(content_lo as usize - 1..content_hi as usize - 1)
                .unwrap_or_default(),
            )),
          };
          push(
            Token::Template,
            Some(TokenValue::Template(cooked)),
            (content_lo, content_lo, content_hi),
            false,
          );
        }
        let end = if closes { Token::BackQuote } else { Token::DollarLBrace };
        push(end, None, (content_hi, content_hi, hi), false);
      }
      token => push(token, value, (lo, text_lo, hi), had_line_break),
    }
  }
  tokens
}
