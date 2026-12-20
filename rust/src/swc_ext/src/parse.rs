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

use std::sync::Arc;

use swc_common::comments::SingleThreadedComments;
use swc_common::input::StringInput;
use swc_common::{BytePos, GLOBALS, Globals, Mark};
use swc_ecma_ast::{EsVersion, Module, ModuleDecl, ModuleItem, Program, Script};
use swc_ecma_parser::error::Error;
use swc_ecma_parser::input::Tokens;
use swc_ecma_parser::{Lexer, Parser};
use swc_ecma_transforms_base::resolver;

use crate::diagnostics::ParseDiagnostic;
use crate::tokens::{CapturingTokens, TokenAndSpan, finish_tokens};
use crate::{MediaType, ParsedComments};

/// The specifier of a source file, such as `file:///main.ts`.
pub type ModuleSpecifier = url::Url;

/// The language version that the parser accepts and the code generator writes.
pub(crate) const ES_VERSION: EsVersion = EsVersion::Es2021;

pub struct ParseParams {
  pub specifier: ModuleSpecifier,
  pub text: String,
  pub media_type: MediaType,
  pub capture_tokens: bool,
  pub scope_analysis: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseMode {
  /// A module or a script, depending on the code.
  Program,
  Module,
  Script,
}

impl ParseMode {
  /// Some media types decide the mode of a program.
  fn for_media_type(self, media_type: MediaType) -> ParseMode {
    match (self, media_type) {
      (ParseMode::Program, MediaType::Cjs) => ParseMode::Script,
      // `.cts` files may contain `import x = require()` and `export =`, which
      // swc only parses in modules.
      (ParseMode::Program, MediaType::Cts | MediaType::Mjs | MediaType::Mts) => ParseMode::Module,
      (parse_mode, _) => parse_mode,
    }
  }
}

/// The marks of scope analysis, created once per parsed file.
pub(crate) struct Marks {
  pub unresolved: Mark,
  pub top_level: Mark,
}

pub(crate) struct ParsedSourceInner {
  pub specifier: ModuleSpecifier,
  pub media_type: MediaType,
  pub text: Arc<str>,
  pub comments: ParsedComments,
  pub program: Arc<Program>,
  pub tokens: Option<Vec<TokenAndSpan>>,
  pub globals: Arc<Globals>,
  pub marks: Marks,
  /// Errors that the parser recovered from.
  pub diagnostics: Vec<ParseDiagnostic>,
  /// Errors that only count if the file is transpiled as a module.
  pub module_diagnostics: Vec<ParseDiagnostic>,
}

impl ParsedSourceInner {
  /// Runs `f` with the globals and marks of this file.
  pub fn with_marks<T>(&self, f: impl FnOnce(&Marks) -> T) -> T {
    GLOBALS.set(&self.globals, || f(&self.marks))
  }
}

/// A parsed file. Cloning is cheap.
#[derive(Clone)]
pub struct ParsedSource(pub(crate) Arc<ParsedSourceInner>);

#[derive(Debug, Clone, Copy)]
pub enum ProgramRef<'a> {
  Module(&'a Module),
  Script(&'a Script),
}

impl ParsedSource {
  pub fn media_type(&self) -> MediaType {
    self.0.media_type
  }

  pub fn specifier(&self) -> &ModuleSpecifier {
    &self.0.specifier
  }

  /// The text, without a byte order mark.
  pub fn text(&self) -> &Arc<str> {
    &self.0.text
  }

  pub fn comments(&self) -> &ParsedComments {
    &self.0.comments
  }

  pub fn program(&self) -> Arc<Program> {
    self.0.program.clone()
  }

  pub fn program_ref(&self) -> ProgramRef<'_> {
    match &*self.0.program {
      Program::Module(module) => ProgramRef::Module(module),
      Program::Script(script) => ProgramRef::Script(script),
    }
  }

  /// The tokens, if they were captured.
  pub fn tokens(&self) -> Option<&[TokenAndSpan]> {
    self.0.tokens.as_deref()
  }

  /// Whether the file is a script. swc parses TypeScript files with
  /// `import x = require()` or `export =` as modules, although they are
  /// CommonJS scripts.
  pub fn compute_is_script(&self) -> bool {
    match self.program_ref() {
      ProgramRef::Script(_) => true,
      ProgramRef::Module(module) => self.media_type().is_typed() && is_commonjs_module(module),
    }
  }
}

/// Whether the first module declaration that decides it is a CommonJS one.
/// `export as namespace` decides nothing, because it is only a type.
pub(crate) fn is_commonjs_module(module: &Module) -> bool {
  module
    .body
    .iter()
    .find_map(|item| match item {
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(_) | ModuleDecl::TsExportAssignment(_)) => Some(true),
      ModuleItem::ModuleDecl(ModuleDecl::TsNamespaceExport(_)) | ModuleItem::Stmt(_) => None,
      ModuleItem::ModuleDecl(_) => Some(false),
    })
    .unwrap_or(false)
}

struct ParserOutput {
  program: Program,
  errors: Vec<Error>,
  module_errors: Vec<Error>,
}

fn run_parser<I: Tokens>(parser: &mut Parser<I>, parse_mode: ParseMode) -> Result<ParserOutput, Error> {
  let program = match parse_mode {
    ParseMode::Program => parser.parse_program()?,
    ParseMode::Module => Program::Module(parser.parse_module()?),
    ParseMode::Script => Program::Script(parser.parse_script()?),
  };
  Ok(ParserOutput {
    program,
    errors: parser.take_errors(),
    module_errors: parser.take_script_module_errors(),
  })
}

/// Parses a file. `post_process` may change the program before scope
/// analysis, for example to run plugins.
///
/// Errors that the parser recovers from do not fail parsing. Transpiling
/// fails on the ones that would produce broken code.
pub fn parse(
  params: ParseParams,
  parse_mode: ParseMode,
  post_process: impl FnOnce(Program) -> Program,
) -> Result<ParsedSource, ParseDiagnostic> {
  let ParseParams {
    specifier,
    text,
    media_type,
    capture_tokens,
    scope_analysis,
  } = params;
  let text: Arc<str> = text.strip_prefix('\u{FEFF}').unwrap_or(&text).into();
  let parse_mode = parse_mode.for_media_type(media_type);
  let comments = SingleThreadedComments::default();
  let input = StringInput::new(&text, BytePos(1), BytePos(1 + text.len() as u32));
  let lexer = Lexer::new(media_type.syntax(), ES_VERSION, input, Some(&comments));
  let (output, captured) = if capture_tokens {
    let mut parser = Parser::new_from(CapturingTokens::new(lexer));
    let output = run_parser(&mut parser, parse_mode);
    let captured = parser.input_mut().iter.take();
    (output, Some(captured))
  } else {
    (run_parser(&mut Parser::new_from(lexer), parse_mode), None)
  };
  let to_diagnostic = |error: Error| ParseDiagnostic::from_error(error, &specifier, &text);
  let ParserOutput {
    program,
    errors,
    module_errors,
  } = output.map_err(to_diagnostic)?;
  let tokens = captured.map(|captured| finish_tokens(&text, &program, captured));
  let globals = Arc::new(Globals::new());
  let marks = GLOBALS.set(&globals, || Marks {
    unresolved: Mark::new(),
    top_level: Mark::fresh(Mark::root()),
  });
  let mut program = post_process(program);
  if scope_analysis {
    program = GLOBALS.set(&globals, || {
      program.apply(&mut resolver(marks.unresolved, marks.top_level, true))
    });
  }
  Ok(ParsedSource(Arc::new(ParsedSourceInner {
    diagnostics: errors.into_iter().map(to_diagnostic).collect(),
    module_diagnostics: module_errors.into_iter().map(to_diagnostic).collect(),
    specifier,
    media_type,
    text,
    comments: ParsedComments::new(comments),
    program: Arc::new(program),
    tokens,
    globals,
    marks,
  })))
}
