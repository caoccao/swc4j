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

//! The lexer skips an HTML-style comment (`<!--`, or `-->` at the start of a
//! line) or a merge conflict marker while it reads the next token, so the span
//! of that token starts at the comment. The parser reads the text of some
//! nodes from that span, and reads some tokens again from its start. This
//! module finds the token's own text in such a span.

use swc_atoms::Atom;
use swc_common::{BytePos, Span};
use swc_ecma_ast::{BigInt, Ident, IdentName, Number, Program, Str, TplElement};
use swc_ecma_visit::{VisitMut, VisitMutWith};

/// Whether a character is white space or a line terminator in JavaScript.
fn is_js_space(c: char) -> bool {
  c == '\u{FEFF}' || (c.is_whitespace() && c != '\u{85}')
}

pub(crate) fn is_line_terminator(c: char) -> bool {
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

/// Whether a text contains something that the lexer may skip to the end of
/// the line, so that the program may need [`fix_skipped_lines`].
fn contains_skipped_line(text: &str) -> bool {
  text.contains("<!--")
    || text.contains("-->")
    || text.contains("<<<<<<< ")
    || text.contains(">>>>>>> ")
    || text.contains("=======")
}

/// The offset in `text` after white space and comments, from `offset` on.
pub(crate) fn skip_space(text: &str, mut offset: usize) -> usize {
  loop {
    let rest = &text[offset..];
    if let Some(c) = rest.chars().next().filter(|c| is_js_space(*c)) {
      offset += c.len_utf8();
    } else if rest.starts_with("//") {
      offset += rest.find(is_line_terminator).unwrap_or(rest.len());
    } else if let Some(body) = rest.strip_prefix("/*") {
      // The comment ends at the first `*/` after `/*`, so `/*/` does not end
      // it.
      offset += body.find("*/").map_or(rest.len(), |end| end + 4);
    } else {
      return offset;
    }
  }
}

/// The offset in a token's text where the token itself starts. It is not 0
/// only if the text starts with an HTML-style comment or a merge conflict
/// marker that the lexer skipped, which may be followed by more white space
/// and comments.
pub(crate) fn own_text_offset(text: &str) -> usize {
  let mut offset = 0;
  while starts_with_skipped_line(&text[offset..]) {
    let rest = &text[offset..];
    offset += rest.find(is_line_terminator).unwrap_or(rest.len());
    offset = skip_space(text, offset);
  }
  debug_assert!(text.is_char_boundary(offset));
  // A token is never empty, so a text that is skipped to its end is the
  // token itself.
  if offset < text.len() { offset } else { 0 }
}

/// Corrects the text that the parser read from a span that starts with a
/// skipped comment: the raw text of strings, numbers and BigInts, the name of
/// an identifier, and the first part of a template, whose span starts after
/// the backquote of the template. The spans of the nodes keep the comment.
pub(crate) fn fix_skipped_lines(program: &mut Program, text: &str) {
  if contains_skipped_line(text) {
    program.visit_mut_with(&mut FixSkippedLines { text });
  }
}

struct FixSkippedLines<'a> {
  text: &'a str,
}

impl FixSkippedLines<'_> {
  /// The text of a span, whose positions start at 1.
  fn slice(&self, lo: BytePos, hi: BytePos) -> &str {
    self.text.get(lo.0 as usize - 1..hi.0 as usize - 1).unwrap_or_default()
  }

  /// The own text of a span that starts with a skipped comment.
  fn own_text(&self, span: Span) -> Option<&str> {
    let text = self.slice(span.lo, span.hi);
    match own_text_offset(text) {
      0 => None,
      offset => Some(&text[offset..]),
    }
  }

  /// The own text of a span if `read` is the text of the whole span.
  fn fix(&self, span: Span, read: &str) -> Option<Atom> {
    if span.is_dummy() || self.slice(span.lo, span.hi) != read {
      return None;
    }
    self.own_text(span).map(Atom::from)
  }

  fn fix_raw(&self, span: Span, raw: &mut Option<Atom>) {
    if let Some(own) = raw.as_deref().and_then(|read| self.fix(span, read)) {
      *raw = Some(own);
    }
  }
}

// Types are visited too, for template literal types.
impl VisitMut for FixSkippedLines<'_> {
  fn visit_mut_big_int(&mut self, big_int: &mut BigInt) {
    self.fix_raw(big_int.span, &mut big_int.raw);
  }

  fn visit_mut_ident(&mut self, ident: &mut Ident) {
    if let Some(own) = self.fix(ident.span, &ident.sym) {
      ident.sym = own;
    }
  }

  fn visit_mut_ident_name(&mut self, ident_name: &mut IdentName) {
    if let Some(own) = self.fix(ident_name.span, &ident_name.sym) {
      ident_name.sym = own;
    }
  }

  fn visit_mut_number(&mut self, number: &mut Number) {
    self.fix_raw(number.span, &mut number.raw);
  }

  fn visit_mut_str(&mut self, str: &mut Str) {
    self.fix_raw(str.span, &mut str.raw);
  }

  fn visit_mut_tpl_element(&mut self, tpl_element: &mut TplElement) {
    // The span of the first part starts one byte after the start of the
    // token, which is a backquote, or a skipped comment before it.
    if tpl_element.span.is_dummy() || tpl_element.span.lo.0 < 2 {
      return;
    }
    let token_lo = tpl_element.span.lo - BytePos(1);
    if let Some(own) = self.own_text(Span::new(token_lo, tpl_element.span.hi)) {
      let lo = tpl_element.span.hi - BytePos(own.len() as u32 - 1);
      tpl_element.span = Span::new(lo, tpl_element.span.hi);
      tpl_element.raw = Atom::from(self.slice(lo, tpl_element.span.hi));
    }
  }
}

/// The position of a token's own text, for a token that starts at `start`.
pub(crate) fn own_start(rest: &str, start: BytePos) -> BytePos {
  start + BytePos(own_text_offset(rest) as u32)
}
