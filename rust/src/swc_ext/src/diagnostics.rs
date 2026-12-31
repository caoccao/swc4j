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
  /// Syntax or a requested output spelling that cannot become valid JavaScript.
  Invalid(Cow<'static, str>),
  /// Code that is only valid in a script, but the output loads the JSX runtime with `import` or `await import()`.
  ScriptOnly { feature: String, is_module: bool },
}

impl DiagnosticKind {
  fn msg(&self) -> Cow<'static, str> {
    match self {
      DiagnosticKind::Syntax(error) => error.msg(),
      DiagnosticKind::Invalid(message) => message.clone(),
      DiagnosticKind::ReservedCommonJsName(name) => {
        format!("Duplicate identifier '{name}'. Compiler reserves name '{name}' in top level scope of a module.").into()
      }
      DiagnosticKind::ScriptOnly { feature, is_module } => {
        let reason = if *is_module {
          "in an ES module, and the import of the JSX runtime makes the file one"
        } else {
          "at the top level, because the JSX runtime is loaded with await import() there"
        };
        format!("{feature} is not allowed {reason}. CommonJS output loads the runtime with require()").into()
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

  /// Whether this error prevents transpiling, because the output would not be
  /// valid JavaScript. The parser also recovers from errors in types, which
  /// disappear, and reports some valid code, such as a static accessor named
  /// `constructor`, `await` in a parameter decorator, or a label in a static
  /// block. `output_syntax` checks more.
  pub(crate) fn is_fatal(&self) -> bool {
    let DiagnosticKind::Syntax(kind) = &self.0.kind else {
      return true;
    };
    matches!(
      kind,
      SyntaxError::ArgumentsInClassField
        | SyntaxError::AwaitInFunction
        | SyntaxError::ConstDeclarationsRequireInitialization
        | SyntaxError::DuplicateConstructor
        | SyntaxError::DuplicatedRegExpFlags(..)
        | SyntaxError::EmptyParenExpr
        | SyntaxError::Expected(..)
        | SyntaxError::ExportBindingIsString
        | SyntaxError::GetterParam
        | SyntaxError::IllegalLanguageModeDirective
        | SyntaxError::InitRequiredForUsingDecl
        | SyntaxError::InvalidNameInUsingDecl
        | SyntaxError::LabelledGeneratorOrAsync
        | SyntaxError::LegacyDecimal
        | SyntaxError::LegacyOctal
        | SyntaxError::NonLastRestParam
        | SyntaxError::NullishCoalescingWithLogicalOp
        | SyntaxError::PrivateConstructor
        | SyntaxError::ReservedWordInObjShorthandOrPat
        | SyntaxError::RestPatInSetter
        | SyntaxError::TS1003
        | SyntaxError::TS1005
        | SyntaxError::TS1048
        | SyntaxError::TS1085
        | SyntaxError::TS1105
        | SyntaxError::TS1107
        | SyntaxError::TS1109
        | SyntaxError::TS1115
        | SyntaxError::TS1116
        | SyntaxError::TS2406
        | SyntaxError::TooManyVarInForInHead
        | SyntaxError::UnicodeEscapeInRegExpFlags
        | SyntaxError::UnknownRegExpFlags
        | SyntaxError::UnterminatedStrLit
        | SyntaxError::UsingDeclNotAllowedForForInLoop
        | SyntaxError::VarInitializerInForInHead
    )
  }

  /// The lines of the error with `~` under the error, or `None` if the range
  /// does not fit the text. It does not panic.
  fn snippet(&self, lines_index: &LineIndex<'_>) -> Option<String> {
    let Range { start, end } = self.0.range.clone();
    lines_index.text.get(start..end)?;
    let lines = lines_index.lines();
    let start_line = lines_index.line_index(start);
    let last = lines_index.line_index(end);
    let mut first = start_line;
    // Include the previous nonblank line when the entire diagnostic is on whitespace.
    if lines[first..=last].iter().all(|line| line.blank) {
      while first > 0 && lines[first].blank {
        first -= 1;
      }
    }
    let padding = " ".repeat((last + 1).to_string().len());
    let mut entries = Vec::new();
    for index in first..=last {
      if index >= first + 2 && index < last {
        if index == first + 2 {
          entries.push(format!("{padding} | ..."));
        }
        continue;
      }
      let line = &lines[index];
      let line_number = index + 1;
      let from = if index == first {
        lines[start_line].column(start)?
      } else {
        0
      };
      let to = if index == last { line.column(end)? } else { line.width };
      let (shown_line, from, to) = line.window(from, to);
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

/// Store byte and display offsets together so both error positions and snippets can start near the requested column on long lines.
struct Line<'a> {
  start: usize,
  text: &'a str,
  width: usize,
  blank: bool,
  checkpoints: Vec<(usize, usize)>,
}

impl<'a> Line<'a> {
  fn checkpoint(&self, index: usize) -> (usize, usize) {
    if index == 0 {
      (0, 0)
    } else {
      self.checkpoints[index - 1]
    }
  }

  fn column(&self, pos: usize) -> Option<usize> {
    let offset = pos.checked_sub(self.start)?;
    let index = self.checkpoints.partition_point(|&(byte, _)| byte <= offset);
    let (byte, column) = self.checkpoint(index);
    Some(column + self.text.get(byte..offset)?.chars().map(char_width).sum::<usize>())
  }

  fn new(start: usize, text: &'a str) -> Self {
    let mut width = 0;
    let mut checkpoints = vec![];
    for (byte, c) in text.char_indices() {
      if width >= (checkpoints.len() + 1) * SHOWN_LINE_CHARS {
        checkpoints.push((byte, width));
      }
      width += char_width(c);
    }
    Self {
      start,
      text,
      width,
      blank: text.trim().is_empty(),
      checkpoints,
    }
  }

  /// Expand tabs only within the selected display window, including a tab that straddles either boundary.
  fn window(&self, from: usize, to: usize) -> (String, usize, usize) {
    let cut = self.width > MAX_LINE_CHARS;
    let skip = if cut && from > MIN_CUT_START {
      (from - CHARS_BEFORE_ERROR).min(self.width - SHOWN_LINE_CHARS)
    } else {
      0
    };
    let count = if cut { SHOWN_LINE_CHARS } else { self.width };
    let index = self.checkpoints.partition_point(|&(_, col)| col <= skip);
    let (byte, column) = self.checkpoint(index);
    let mut text = String::new();
    if skip > 0 {
      text.push_str("...");
    }
    let prefix = text.len();
    text.extend(
      self.text[byte..]
        .chars()
        .flat_map(|c| std::iter::repeat_n(if c == '\t' { ' ' } else { c }, char_width(c)))
        .skip(skip - column)
        .take(count),
    );
    if self.width > skip + count {
      text.push_str("...");
    }
    (
      text,
      prefix + from.saturating_sub(skip),
      prefix + to.saturating_sub(skip).min(count),
    )
  }
}

fn char_width(c: char) -> usize {
  if c == '\t' { TAB_WIDTH } else { 1 }
}

/// Build the line index once per source when formatting a batch of diagnostics.
struct LineIndex<'a> {
  text: &'a str,
  lines: OnceCell<Vec<Line<'a>>>,
}

impl<'a> LineIndex<'a> {
  fn line_index(&self, pos: usize) -> usize {
    self.lines().partition_point(|line| line.start <= pos) - 1
  }

  fn lines(&self) -> &[Line<'a>] {
    self.lines.get_or_init(|| {
      let mut lines = vec![];
      let mut start = 0;
      let mut chars = self.text.char_indices().peekable();
      while let Some((index, c)) = chars.next() {
        if is_line_terminator(c) {
          lines.push(Line::new(start, &self.text[start..index]));
          start = index + c.len_utf8();
          if c == '\r' && chars.next_if(|(_, next)| *next == '\n').is_some() {
            start += 1;
          }
        }
      }
      lines.push(Line::new(start, &self.text[start..]));
      lines
    })
  }

  fn new(text: &'a str) -> Self {
    Self {
      text,
      lines: OnceCell::new(),
    }
  }

  fn position(&self, pos: usize) -> (usize, usize) {
    let pos = pos.min(self.text.len());
    let line = self.line_index(pos);
    (line + 1, self.lines()[line].column(pos).unwrap_or_default() + 1)
  }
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
        // Generated code and the nodes of a plugin have no position.
        Some(span) if !span.is_dummy() => {
          let (line, column) = lines.position(span_to_range(span).start);
          format!(
            "{} at {}:{}:{}",
            diagnostic.message(),
            source_map.span_to_filename(span),
            line,
            column
          )
        }
        _ => diagnostic.message(),
      })
      .collect();
    if messages.is_empty() {
      Ok(())
    } else {
      Err(anyhow::anyhow!(messages.join("\n\n")))
    }
  }
}
