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

use std::borrow::Cow;
use std::cell::OnceCell;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use swc_atoms::Atom;
use swc_common::errors::{Diagnostic, DiagnosticBuilder, Emitter, Handler, Level};
use swc_common::sync::{Lock, Lrc};
use swc_common::{SourceMap, Span, Spanned};
use swc_ecma_parser::error::{Error, SyntaxError};

use crate::ModuleSpecifier;

/// A tab counts as this many columns in the reported position.
const TAB_WIDTH: usize = 2;
/// Lines longer than this are cut around the error.
const MAX_LINE_CHARS: usize = 90;
/// The number of characters shown of a line that is cut.
const SHOWN_LINE_CHARS: usize = 80;
/// The shown part of a cut line starts this many characters before the error.
const CHARS_BEFORE_ERROR: usize = 20;
/// The error must start after this many characters for the start to be cut.
const MIN_CUT_START: usize = 60;

/// A syntax error with the code around it.
///
/// The text looks like this:
///
/// ```text
/// SyntaxError: Expression expected
///   |
/// 3 |   let a = ;
///   |           ~
///     at file:///main.js:3:11
/// ```
#[derive(Debug, Clone)]
pub struct ParseDiagnostic(Box<DiagnosticInner>);

/// What a diagnostic reports.
#[derive(Debug, Clone)]
pub enum DiagnosticKind {
  /// An error of swc's parser.
  Syntax(SyntaxError),
  /// A top-level declaration of a name that CommonJS output refers to, such
  /// as `require`. TypeScript reports it as TS2441.
  ReservedCommonJsName(Atom),
  /// A second `export =`. TypeScript reports it as TS2300.
  DuplicateExportAssignment,
  /// A module-only expression in CommonJS output.
  ModuleOnly(&'static str),
  /// A module expression in a script produced by varDeclImports.
  ImportMetaInScript,
  /// A requested output spelling cannot preserve the original syntax.
  InvalidLiteral(&'static str),
}

impl DiagnosticKind {
  fn msg(&self) -> Cow<'static, str> {
    match self {
      DiagnosticKind::Syntax(error) => error.msg(),
      DiagnosticKind::InvalidLiteral(message) => (*message).into(),
      DiagnosticKind::ReservedCommonJsName(name) => {
        format!("Duplicate identifier '{name}'. Compiler reserves name '{name}' in top level scope of a module.").into()
      }
      DiagnosticKind::ImportMetaInScript => "import.meta cannot be used with varDeclImports".into(),
      DiagnosticKind::ModuleOnly(feature) => format!("{feature} cannot be used in CommonJS output").into(),
      DiagnosticKind::DuplicateExportAssignment => "Duplicate identifier 'export='.".into(),
    }
  }
}

#[derive(Debug, Clone)]
struct DiagnosticInner {
  kind: DiagnosticKind,
  located: bool,
  /// The byte range of the error in `text`.
  range: Range<usize>,
  specifier: ModuleSpecifier,
  text: Arc<str>,
}

impl ParseDiagnostic {
  /// Creates a diagnostic for a parser error. An empty error at the end of
  /// the file moves to the end of the last line that is not blank.
  pub(crate) fn from_error(error: Error, specifier: &ModuleSpecifier, text: &Arc<str>) -> Self {
    let mut range = span_to_range(error.span());
    if range.is_empty() && range.end == text.len() {
      let end = text.trim_end().len();
      range = end..end;
    }
    Self::new(DiagnosticKind::Syntax(error.into_kind()), range, specifier, text)
  }

  pub(crate) fn new(kind: DiagnosticKind, range: Range<usize>, specifier: &ModuleSpecifier, text: &Arc<str>) -> Self {
    ParseDiagnostic(Box::new(DiagnosticInner {
      kind,
      located: true,
      range,
      specifier: specifier.clone(),
      text: text.clone(),
    }))
  }

  pub(crate) fn without_location(mut self) -> Self {
    self.0.located = false;
    self
  }

  pub fn kind(&self) -> &DiagnosticKind {
    &self.0.kind
  }

  /// The byte range of the error in the text.
  pub fn range(&self) -> Range<usize> {
    self.0.range.clone()
  }

  /// Whether this error prevents transpiling. The other errors are ones
  /// that the parser recovers from.
  pub(crate) fn is_fatal(&self) -> bool {
    let DiagnosticKind::Syntax(kind) = &self.0.kind else {
      return true;
    };
    matches!(
      kind,
      SyntaxError::Expected(..)
        | SyntaxError::InitRequiredForUsingDecl
        | SyntaxError::LegacyDecimal
        | SyntaxError::LegacyOctal
        | SyntaxError::NullishCoalescingWithLogicalOp
        | SyntaxError::TS1003
        | SyntaxError::TS1005
        | SyntaxError::TS1085
        | SyntaxError::TS1109
        | SyntaxError::TS2406
        | SyntaxError::UnterminatedStrLit
    )
  }

  /// The lines of the error with `~` under the error, or `None` if the range
  /// does not fit the text. It does not panic.
  fn snippet(&self, lines_index: &LineIndex<'_>) -> Option<String> {
    let text = &*self.0.text;
    let Range { start, end } = self.0.range.clone();
    let mut first = line_start(text, start)?;
    let last = line_end(text, end)?;
    // Show the previous lines while there is nothing but whitespace.
    while text.get(first..last)?.trim().is_empty() && first > 0 {
      first = line_start(text, previous_line_end(text, first)?)?;
    }
    let shown = text.get(first..last)?;
    let error_start = start.checked_sub(first)?;
    let error_end = error_start + end.checked_sub(start)?;
    let lines = split_lines(shown);
    let last_index = lines.len() - 1;
    let first_line_number = lines_index.line_number(first);
    let padding = " ".repeat((first_line_number + last_index).to_string().len());
    let mut entries = Vec::new();
    for (index, line) in lines.into_iter().enumerate() {
      let line_number = first_line_number + index;
      let is_last = index == last_index;
      // Show at most the first two lines, an ellipsis, and the last line.
      if index >= 2 && !is_last {
        if index == 2 {
          entries.push(format!("{padding} | ..."));
        }
        continue;
      }
      // A tab is shown as spaces, as wide as the columns of the position
      // count it, so that the underline is under the error.
      let line = expand_tabs(line);
      let mut from = if index == 0 {
        display_column(shown, error_start)?
      } else {
        0
      };
      let mut to = if is_last {
        display_column(shown, error_end)?
      } else {
        line.chars().count()
      };
      let shown_line = if line.chars().count() > MAX_LINE_CHARS {
        let (cut_line, cut_from, cut_to) = cut_long_line(&line, from, to)?;
        from = cut_from;
        to = cut_to;
        cut_line
      } else {
        line
      };
      let underline = to.checked_sub(from)?.max(1);
      entries.push(format!(
        "{line_number:<width$} | {shown_line}\n{padding} | {}{}",
        " ".repeat(from),
        "~".repeat(underline),
        width = padding.len(),
      ));
    }
    Some(format!("{padding} |\n{}", entries.join("\n")))
  }

  fn write(&self, f: &mut fmt::Formatter<'_>, lines: &LineIndex<'_>) -> fmt::Result {
    if !self.0.located {
      return write!(f, "SyntaxError: {}", self.0.kind.msg());
    }
    let (line, column) = lines.position(self.0.range.start);
    writeln!(f, "SyntaxError: {}", self.0.kind.msg())?;
    match self.snippet(lines) {
      Some(snippet) => f.write_str(&snippet)?,
      None => f.write_str("The source code snippet is not available.")?,
    }
    write!(f, "\n    at {}:{}:{}", self.0.specifier, line, column)
  }
}

impl fmt::Display for ParseDiagnostic {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.write(f, &LineIndex::new(&self.0.text))
  }
}

impl std::error::Error for ParseDiagnostic {}

/// The errors that prevent transpiling, separated by an empty line.
#[derive(Debug)]
pub struct ParseDiagnosticsError(pub Vec<ParseDiagnostic>);

impl fmt::Display for ParseDiagnosticsError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut lines = LineIndex::new("");
    for (index, diagnostic) in self.0.iter().enumerate() {
      if index > 0 {
        f.write_str("\n\n")?;
      }
      if !std::ptr::eq(lines.text, diagnostic.0.text.as_ref()) {
        lines = LineIndex::new(&diagnostic.0.text);
      }
      diagnostic.write(f, &lines)?;
    }
    Ok(())
  }
}

impl std::error::Error for ParseDiagnosticsError {}

/// Converts a span to a byte range. Byte positions start at 1.
pub(crate) fn span_to_range(span: Span) -> Range<usize> {
  (span.lo.0 as usize).saturating_sub(1)..(span.hi.0 as usize).saturating_sub(1)
}

/// Whether a character ends a line in JavaScript. A CRLF ends one line.
fn is_line_terminator(c: char) -> bool {
  matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Build the line index once per source when formatting a batch of diagnostics.
struct LineIndex<'a> {
  text: &'a str,
  starts: OnceCell<Vec<usize>>,
}

impl<'a> LineIndex<'a> {
  fn line_number(&self, pos: usize) -> usize {
    let starts = self.starts.get_or_init(|| {
      let mut starts = vec![0];
      let mut chars = self.text.char_indices().peekable();
      while let Some((index, c)) = chars.next() {
        if is_line_terminator(c) {
          let mut next = index + c.len_utf8();
          if c == '\r' && chars.next_if(|(_, next)| *next == '\n').is_some() {
            next += 1;
          }
          starts.push(next);
        }
      }
      starts
    });
    starts.partition_point(|start| *start <= pos)
  }

  fn new(text: &'a str) -> Self {
    Self {
      text,
      starts: OnceCell::new(),
    }
  }

  fn position(&self, pos: usize) -> (usize, usize) {
    let pos = pos.min(self.text.len());
    (
      self.line_number(pos),
      display_column(self.text, pos).unwrap_or_default() + 1,
    )
  }
}

/// The start of the line that contains `pos`, or `None` if `pos` is not in the text.
fn line_start(text: &str, pos: usize) -> Option<usize> {
  let before = text.get(..pos)?;
  Some(
    before
      .char_indices()
      .rfind(|(_, c)| is_line_terminator(*c))
      .map_or(0, |(index, c)| index + c.len_utf8()),
  )
}

/// The end of the line that contains `pos`, without the line break, or `None`
/// if `pos` is not in the text.
fn line_end(text: &str, pos: usize) -> Option<usize> {
  Some(
    text
      .get(pos..)?
      .find(is_line_terminator)
      .map_or(text.len(), |offset| pos + offset),
  )
}

/// The end of the line before the line that starts at `line_start`, which is
/// where its line break starts.
fn previous_line_end(text: &str, line_start: usize) -> Option<usize> {
  let before = text.get(..line_start)?;
  if before.ends_with("\r\n") {
    Some(line_start - 2)
  } else {
    before.char_indices().next_back().map(|(index, _)| index)
  }
}

/// The lines of a text, without their line breaks.
fn split_lines(text: &str) -> Vec<&str> {
  let mut lines = Vec::new();
  let mut start = 0;
  let mut chars = text.char_indices().peekable();
  while let Some((index, c)) = chars.next() {
    if is_line_terminator(c) {
      lines.push(&text[start..index]);
      start = index + c.len_utf8();
      if c == '\r' && chars.next_if(|(_, next)| *next == '\n').is_some() {
        start += 1;
      }
    }
  }
  lines.push(&text[start..]);
  lines
}

/// The width of a text, where a tab counts as `TAB_WIDTH` columns.
fn display_width(text: &str) -> usize {
  text.chars().map(|c| if c == '\t' { TAB_WIDTH } else { 1 }).sum()
}

/// A text with each tab replaced by `TAB_WIDTH` spaces.
fn expand_tabs(text: &str) -> String {
  text.replace('\t', &" ".repeat(TAB_WIDTH))
}

/// The width of the text between the start of the line and `pos`.
fn display_column(text: &str, pos: usize) -> Option<usize> {
  let line_start = line_start(text, pos)?;
  Some(display_width(text.get(line_start..pos)?))
}

/// Cuts a long line to the part around the error, marked with `...`, and
/// moves the error columns along.
fn cut_long_line(line: &str, from: usize, to: usize) -> Option<(String, usize, usize)> {
  let char_count = line.chars().count();
  let skip = if from > MIN_CUT_START {
    (from - CHARS_BEFORE_ERROR).min(char_count - SHOWN_LINE_CHARS)
  } else {
    0
  };
  let mut from = from.checked_sub(skip)?;
  let mut to = to.checked_sub(skip)?;
  let code: String = line.chars().skip(skip).take(SHOWN_LINE_CHARS).collect();
  let code_chars = code.chars().count();
  let mut cut = String::new();
  if skip > 0 {
    cut.push_str("...");
    from += 3;
    to += 3;
  }
  cut.push_str(&code);
  if char_count > skip + code_chars {
    to = to.min(cut.chars().count());
    cut.push_str("...");
  }
  Some((cut, from, to))
}

/// Collects the errors that swc's transforms report while transpiling.
#[derive(Default, Clone)]
pub(crate) struct TransformDiagnostics(Lrc<Lock<Vec<Diagnostic>>>);

impl Emitter for TransformDiagnostics {
  fn emit(&mut self, diagnostic: &mut DiagnosticBuilder<'_>) {
    self.0.lock().push(diagnostic.take());
  }
}

impl TransformDiagnostics {
  pub fn handler(&self) -> Handler {
    Handler::with_emitter(true, false, Box::new(self.clone()))
  }

  /// Fails with every error, each with its position, separated by an empty
  /// line. The position follows the rules of the syntax errors, so that every
  /// line terminator of JavaScript ends a line.
  pub fn check(&self, source_map: &SourceMap, text: &str) -> anyhow::Result<()> {
    let lines = LineIndex::new(text);
    let messages: Vec<String> = self
      .0
      .lock()
      .iter()
      .filter(|diagnostic| !matches!(diagnostic.level, Level::Help | Level::Note | Level::Warning))
      .map(|diagnostic| match diagnostic.span.primary_span() {
        Some(span) => {
          let (line, column) = lines.position(span_to_range(span).start);
          format!(
            "{} at {}:{}:{}",
            diagnostic.message(),
            source_map.span_to_filename(span),
            line,
            column
          )
        }
        None => diagnostic.message(),
      })
      .collect();
    if messages.is_empty() {
      Ok(())
    } else {
      Err(anyhow::anyhow!(messages.join("\n\n")))
    }
  }
}
