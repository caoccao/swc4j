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

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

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

#[derive(Debug, Clone)]
struct DiagnosticInner {
  kind: SyntaxError,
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
    Self::new(error.into_kind(), range, specifier, text)
  }

  pub(crate) fn new(kind: SyntaxError, range: Range<usize>, specifier: &ModuleSpecifier, text: &Arc<str>) -> Self {
    ParseDiagnostic(Box::new(DiagnosticInner {
      kind,
      range,
      specifier: specifier.clone(),
      text: text.clone(),
    }))
  }

  pub fn kind(&self) -> &SyntaxError {
    &self.0.kind
  }

  /// Whether this error prevents transpiling. The other errors are ones
  /// that the parser recovers from.
  pub(crate) fn is_fatal(&self) -> bool {
    matches!(
      self.0.kind,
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

  /// The 1-based line and column of the start of the error.
  fn position(&self) -> (usize, usize) {
    let before = self.0.text.get(..self.0.range.start).unwrap_or_default();
    let line = before.matches('\n').count() + 1;
    let line_text = before.rfind('\n').map_or(before, |index| &before[index + 1..]);
    let column = line_text
      .chars()
      .map(|c| if c == '\t' { TAB_WIDTH } else { 1 })
      .sum::<usize>()
      + 1;
    (line, column)
  }

  /// The lines of the error with `~` under the error, or `None` if the range
  /// does not fit the text. It does not panic.
  fn snippet(&self, first_line_number: usize) -> Option<String> {
    let text = &*self.0.text;
    let Range { start, end } = self.0.range.clone();
    let mut first = line_start(text, start)?;
    let last = line_end(text, end)?;
    // Show the previous lines while there is nothing but whitespace.
    while text.get(first..last)?.trim().is_empty() && first > 0 {
      first = line_start(text, first - 1)?;
    }
    let shown = text.get(first..last)?;
    let error_start = start.checked_sub(first)?;
    let error_end = error_start + end.checked_sub(start)?;
    let lines: Vec<&str> = shown.split('\n').collect();
    let last_index = lines.len() - 1;
    let padding = " ".repeat(first_line_number.to_string().len());
    let mut entries = Vec::new();
    let mut line_number = first_line_number;
    for (index, line) in lines.into_iter().enumerate() {
      let line = line.strip_suffix('\r').unwrap_or(line);
      let is_last = index == last_index;
      // Show at most the first two lines, an ellipsis, and the last line.
      if index >= 2 && !is_last {
        if index == 2 {
          entries.push(format!("{padding} | ..."));
        }
        continue;
      }
      let mut from = if index == 0 {
        char_column(shown, error_start)?
      } else {
        0
      };
      let mut to = if is_last {
        char_column(shown, error_end)?
      } else {
        line.chars().count()
      };
      let shown_line = if line.chars().count() > MAX_LINE_CHARS {
        let (cut_line, cut_from, cut_to) = cut_long_line(line, from, to)?;
        from = cut_from;
        to = cut_to;
        cut_line
      } else {
        line.to_string()
      };
      let width = to.checked_sub(from)?.max(1);
      entries.push(format!(
        "{line_number} | {shown_line}\n{padding} | {}{}",
        " ".repeat(from),
        "~".repeat(width)
      ));
      line_number += 1;
    }
    Some(format!("{padding} |\n{}", entries.join("\n")))
  }
}

impl fmt::Display for ParseDiagnostic {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let (line, column) = self.position();
    writeln!(f, "SyntaxError: {}", self.0.kind.msg())?;
    match self.snippet(line) {
      Some(snippet) => f.write_str(&snippet)?,
      None => f.write_str("The source code snippet is not available.")?,
    }
    write!(f, "\n    at {}:{}:{}", self.0.specifier, line, column)
  }
}

impl std::error::Error for ParseDiagnostic {}

/// The errors that prevent transpiling, separated by an empty line.
#[derive(Debug)]
pub struct ParseDiagnosticsError(pub Vec<ParseDiagnostic>);

impl fmt::Display for ParseDiagnosticsError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (index, diagnostic) in self.0.iter().enumerate() {
      if index > 0 {
        f.write_str("\n\n")?;
      }
      write!(f, "{diagnostic}")?;
    }
    Ok(())
  }
}

impl std::error::Error for ParseDiagnosticsError {}

/// Converts a span to a byte range. Byte positions start at 1.
pub(crate) fn span_to_range(span: Span) -> Range<usize> {
  (span.lo.0 as usize).saturating_sub(1)..(span.hi.0 as usize).saturating_sub(1)
}

/// The start of the line that contains `pos`, or `None` if `pos` is not in the text.
fn line_start(text: &str, pos: usize) -> Option<usize> {
  Some(text.get(..pos)?.rfind('\n').map_or(0, |index| index + 1))
}

/// The end of the line that contains `pos`, without the line break, or `None`
/// if `pos` is not in the text.
fn line_end(text: &str, pos: usize) -> Option<usize> {
  Some(match text.get(pos..)?.find('\n') {
    Some(offset) if text[..pos + offset].ends_with('\r') => pos + offset - 1,
    Some(offset) => pos + offset,
    None => text.len(),
  })
}

/// The number of characters between the start of the line and `pos`.
fn char_column(text: &str, pos: usize) -> Option<usize> {
  let before = text.get(..pos)?;
  let line = before.rfind('\n').map_or(before, |index| &before[index + 1..]);
  Some(line.chars().count())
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

  /// Fails with every error, each with its position, separated by an empty line.
  pub fn check(&self, source_map: &SourceMap) -> anyhow::Result<()> {
    let messages: Vec<String> = self
      .0
      .lock()
      .iter()
      .filter(|diagnostic| !matches!(diagnostic.level, Level::Help | Level::Note | Level::Warning))
      .map(|diagnostic| match diagnostic.span.primary_span() {
        Some(span) => {
          let location = source_map.lookup_char_pos(span.lo);
          format!(
            "{} at {}:{}:{}",
            diagnostic.message(),
            source_map.span_to_filename(span),
            location.line,
            location.col_display + 1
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
