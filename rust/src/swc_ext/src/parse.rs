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

use swc_atoms::Atom;
use swc_common::comments::SingleThreadedComments;
use swc_common::input::StringInput;
use swc_common::{BytePos, GLOBALS, Globals, Mark, SyntaxContext};
use swc_ecma_ast::{
  AssignTarget, BindingIdent, ClassDecl, ClassExpr, Decl, EsVersion, FnDecl, FnExpr, ForHead, Ident, Module,
  ModuleDecl, ModuleItem, Program, Script, Stmt, TsModuleRef, VarDecl, VarDeclarator,
};
use swc_ecma_parser::error::{Error, SyntaxError};
use swc_ecma_parser::input::Tokens;
use swc_ecma_parser::{Lexer, Parser};
use swc_ecma_transforms_base::resolver;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, span_to_range};
use crate::emit_literals::prepare_for_emit;
use crate::skipped_lines::fix_skipped_lines;
use crate::tokens::{Captured, CapturingTokens, TokenAndSpan, finish_tokens};
use crate::transpile::{has_invalid_code, has_top_level_await_name};
use crate::type_only::is_type_only_declaration;
use crate::{MediaType, ParsedComments};

/// The specifier of a source file, such as `file:///main.ts`.
pub type ModuleSpecifier = url::Url;

/// The language version that the parser accepts and the code generator writes.
pub(crate) const ES_VERSION: EsVersion = EsVersion::Es2021;

/// Leave all three emission options unset to preserve the parsed AST. Setting any of them prepares literals for direct emission after plugins run. Omitted options use the code generator's defaults.
pub struct ParseParams {
  pub specifier: ModuleSpecifier,
  pub text: String,
  pub media_type: MediaType,
  pub capture_tokens: bool,
  pub scope_analysis: bool,
  pub minify: Option<bool>,
  pub ascii_only: Option<bool>,
  pub target: Option<EsVersion>,
}

impl ParseParams {
  pub fn new(specifier: ModuleSpecifier, text: String, media_type: MediaType) -> Self {
    Self {
      specifier,
      text,
      media_type,
      capture_tokens: false,
      scope_analysis: false,
      minify: None,
      ascii_only: None,
      target: None,
    }
  }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ParseMode {
  /// A module or a script, depending on the code.
  #[default]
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

impl From<&ParsedSource> for ParseMode {
  fn from(source: &ParsedSource) -> Self {
    if source.compute_is_script() {
      Self::Script
    } else {
      Self::Module
    }
  }
}

/// The marks of scope analysis, created once per parsed file.
pub(crate) struct Marks {
  pub unresolved: Mark,
  pub top_level: Mark,
}

impl Marks {
  /// SWC registers import assignments only when it reaches them. Include
  /// their names in its hoisting pass without moving any initializer.
  pub(crate) fn resolve(&self, program: &mut Program) {
    let mut bindings = ImportBindings::default();
    program.visit_mut_with(&mut bindings);
    program.mutate(resolver(self.unresolved, self.top_level, true));
    program.visit_mut_with(&mut BaseClassNames);
    if bindings.added {
      bindings.remove = true;
      program.visit_mut_with(&mut bindings);
    }
  }
}

/// The name of a class expression also belongs to its base class, e.g. in `class A extends f(() => A) {}`. SWC looks for
/// it around the class.
struct BaseClassNames;

impl VisitMut for BaseClassNames {
  noop_visit_mut_type!();

  fn visit_mut_class_expr(&mut self, class: &mut ClassExpr) {
    class.visit_mut_children_with(self);
    if let (Some(id), Some(base)) = (&class.ident, &mut class.class.super_class) {
      let mut declared = DeclaredNames {
        name: &id.sym,
        contexts: vec![],
      };
      base.visit_with(&mut declared);
      let contexts = declared.contexts;
      base.visit_mut_with(&mut BaseClassName { id, contexts });
    }
  }
}

/// The scopes that declare a name again.
struct DeclaredNames<'a> {
  name: &'a Atom,
  contexts: Vec<SyntaxContext>,
}

impl DeclaredNames<'_> {
  fn add(&mut self, id: &Ident) {
    if id.sym == *self.name {
      self.contexts.push(id.ctxt);
    }
  }
}

impl Visit for DeclaredNames<'_> {
  noop_visit_type!();

  /// The names on the left of an assignment are uses, too.
  fn visit_assign_target(&mut self, _: &AssignTarget) {}

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.add(id);
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.add(&class.ident);
    class.visit_children_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    class.ident.iter().for_each(|id| self.add(id));
    class.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    self.add(&function.ident);
    function.visit_children_with(self);
  }

  fn visit_for_head(&mut self, head: &ForHead) {
    if !head.is_pat() {
      head.visit_children_with(self);
    }
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    function.ident.iter().for_each(|id| self.add(id));
    function.visit_children_with(self);
  }
}

struct BaseClassName<'a> {
  id: &'a Ident,
  contexts: Vec<SyntaxContext>,
}

impl VisitMut for BaseClassName<'_> {
  noop_visit_mut_type!();

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if id.sym == self.id.sym && !self.contexts.contains(&id.ctxt) {
      id.ctxt = self.id.ctxt;
    }
  }
}

/// Only modules and namespace blocks can contain import assignments.
/// The resolver leaves the order and number of items unchanged.
#[derive(Default)]
struct ImportBindings {
  added: bool,
  remove: bool,
}

impl VisitMut for ImportBindings {
  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    if let Stmt::Decl(Decl::TsModule(namespace)) = stmt {
      namespace.visit_mut_with(self);
    }
  }

  fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
    let mut bindings = VarDecl::default();
    let mut pop = false;
    for item in &mut *items {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if !import.is_type_only => {
          if self.remove {
            // One synthetic declaration per block with value aliases.
            pop = true;
          } else {
            bindings.decls.push(VarDeclarator {
              name: import.id.clone().into(),
              span: import.id.span,
              init: None,
              definite: false,
            });
          }
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => {
          if let Decl::TsModule(namespace) = &mut export.decl {
            namespace.visit_mut_with(self);
          }
        }
        ModuleItem::Stmt(stmt) => self.visit_mut_stmt(stmt),
        _ => {}
      }
    }
    if pop {
      items.pop();
    } else if !bindings.decls.is_empty() {
      items.push(Stmt::Decl(bindings.into()).into());
      self.added = true;
    }
  }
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
  pub scope_analysis: bool,
  /// Errors that the parser recovered from.
  pub diagnostics: Vec<ParseDiagnostic>,
  /// Errors that only count if the file is transpiled as a module.
  pub module_diagnostics: Vec<ParseDiagnostic>,
  /// Whether a plugin changed a file with the name `await`, so that its text differs from the program.
  is_changed: bool,
}

impl ParsedSourceInner {
  /// Runs `f` with the globals and marks of this file.
  pub fn with_marks<T>(&self, f: impl FnOnce(&Marks) -> T) -> T {
    GLOBALS.set(&self.globals, || f(&self.marks))
  }

  /// Reads a script again with the rules of a module, where `await (x)` waits for `x` instead of calling a function. It
  /// stays a script. Returns nothing if a module cannot have this code.
  pub fn with_top_level_await(&self) -> Option<ParsedSourceInner> {
    if self.is_changed {
      return None;
    }
    let reading = read(&self.text, self.media_type, ParseMode::Module, false);
    let ParserOutput {
      program,
      errors,
      module_errors,
    } = reading.output.ok()?;
    let known: Vec<_> = self.diagnostics.iter().chain(&self.module_diagnostics).collect();
    let is_new = |error: Error| {
      let error = ParseDiagnostic::from_error(error, &self.specifier, &self.text);
      error.is_fatal() && !known.iter().any(|known| known.range() == error.range())
    };
    if has_invalid_code(&program) || errors.into_iter().chain(module_errors).any(is_new) {
      return None;
    }
    let mut program = match program {
      // SWC stores a script with an alias such as `import K = N.k` as a module.
      Program::Module(Module { span, body, shebang }) if self.program.is_script() => {
        let body: Option<_> = body.into_iter().map(ModuleItem::stmt).collect();
        Program::Script(Script {
          span,
          body: body?,
          shebang,
        })
      }
      program => program,
    };
    fix_skipped_lines(&mut program, &self.text);
    if self.scope_analysis {
      self.with_marks(|marks| marks.resolve(&mut program));
    }
    Some(ParsedSourceInner {
      specifier: self.specifier.clone(),
      media_type: self.media_type,
      text: self.text.clone(),
      comments: ParsedComments::new(reading.comments),
      program: Arc::new(program),
      tokens: None,
      globals: self.globals.clone(),
      marks: Marks { ..self.marks },
      scope_analysis: self.scope_analysis,
      diagnostics: self.diagnostics.clone(),
      module_diagnostics: self.module_diagnostics.clone(),
      is_changed: false,
    })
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
      ProgramRef::Module(module) => self.media_type().is_typed() && is_commonjs_module(module, self.media_type()),
    }
  }
}

/// Whether a TypeScript module is a CommonJS one. It is if it has an
/// `import x = require()` or an `export =`, wherever they are, or if its only
/// module declarations are aliases such as `import x = A.B`. Declarations of
/// types decide nothing. A module that also has ES imports or exports is still
/// a CommonJS one, which cannot be turned into a script.
///
/// Everything in a declaration file is a type, so there the first module
/// declaration decides, other than `export as namespace`, as in 2.4.0.
pub(crate) fn is_commonjs_module(module: &Module, media_type: MediaType) -> bool {
  let mut declarations = module.body.iter().filter_map(ModuleItem::as_module_decl);
  if media_type.is_declaration() {
    return declarations
      .find_map(|declaration| match declaration {
        ModuleDecl::TsImportEquals(_) | ModuleDecl::TsExportAssignment(_) => Some(true),
        ModuleDecl::TsNamespaceExport(_) => None,
        _ => Some(false),
      })
      .unwrap_or(false);
  }
  let mut has_alias = false;
  let mut has_es_declaration = false;
  for declaration in declarations {
    match declaration {
      declaration if is_type_only_declaration(declaration) => {}
      ModuleDecl::TsImportEquals(import) if matches!(import.module_ref, TsModuleRef::TsExternalModuleRef(_)) => {
        return true;
      }
      ModuleDecl::TsExportAssignment(_) => return true,
      ModuleDecl::TsImportEquals(_) => has_alias = true,
      _ => has_es_declaration = true,
    }
  }
  has_alias && !has_es_declaration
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

/// What the parser made of a text.
struct Reading {
  output: Result<ParserOutput, Error>,
  comments: SingleThreadedComments,
  has_split_await: bool,
  tokens: Vec<Captured>,
}

impl Reading {
  fn new(text: &str, media_type: MediaType, parse_mode: ParseMode, capture_tokens: bool, join_awaits: bool) -> Self {
    let comments = SingleThreadedComments::default();
    let input = StringInput::new(text, BytePos(1), BytePos(1 + text.len() as u32));
    let lexer = Lexer::new(media_type.syntax(), ES_VERSION, input, Some(&comments));
    let mut parser = Parser::new_from(CapturingTokens::new(lexer, capture_tokens, join_awaits));
    let output = run_parser(&mut parser, parse_mode);
    let tokens = &mut parser.input_mut().iter;
    let (has_split_await, tokens) = (tokens.has_split_await(), tokens.take());
    drop(parser);
    Self {
      output,
      comments,
      has_split_await,
      tokens,
    }
  }
}

/// The parser takes `await` at the end of a line for a name, although a module has no such name. Its code is read again
/// then. In `class A { await }` it is the name of a field, so the first reading stays if the second one fails.
fn read(text: &str, media_type: MediaType, parse_mode: ParseMode, capture_tokens: bool) -> Reading {
  let reading = Reading::new(text, media_type, parse_mode, capture_tokens, false);
  let has_name = || match &reading.output {
    Ok(output) => output.program.is_module() && has_top_level_await_name(&output.program),
    Err(_) => true,
  };
  // The output of `.cts` files is a script.
  if reading.has_split_await && parse_mode != ParseMode::Script && media_type != MediaType::Cts && has_name() {
    let module = Reading::new(text, media_type, ParseMode::Module, capture_tokens, true);
    if module.output.is_ok() {
      return module;
    }
  }
  reading
}

/// Parses a file. `post_process` may change the program before scope
/// analysis, for example to run plugins. It receives the text that the spans
/// of the program refer to, which is the text without a byte order mark.
///
/// Most errors that the parser recovers from do not fail parsing. Transpiling
/// fails on the ones that would produce broken code.
pub fn parse(
  params: ParseParams,
  parse_mode: ParseMode,
  post_process: impl FnOnce(Program, &str) -> Program,
) -> Result<ParsedSource, ParseDiagnostic> {
  let ParseParams {
    specifier,
    text,
    media_type,
    capture_tokens,
    scope_analysis,
    minify,
    ascii_only,
    target,
  } = params;
  let text: Arc<str> = text.strip_prefix('\u{FEFF}').unwrap_or(&text).into();
  let parse_mode = parse_mode.for_media_type(media_type);
  let Reading {
    output,
    comments,
    tokens: captured,
    ..
  } = read(&text, media_type, parse_mode, capture_tokens);
  let to_diagnostic = |error: Error| ParseDiagnostic::from_error(error, &specifier, &text);
  let ParserOutput {
    mut program,
    errors,
    module_errors,
  } = output.map_err(to_diagnostic)?;
  // A recovered literal can still carry invalid raw text. Reject it before
  // token capture, plugin conversion or emission can expose that spelling.
  if let Some(error) = errors
    .iter()
    .find(|error| matches!(error.kind(), SyntaxError::NumericSeparatorIsAllowedOnlyBetweenTwoDigits))
  {
    return Err(to_diagnostic(error.clone()));
  }
  fix_skipped_lines(&mut program, &text);
  let tokens = capture_tokens.then(|| finish_tokens(&text, &program, captured));
  let globals = Arc::new(Globals::new());
  let marks = GLOBALS.set(&globals, || Marks {
    unresolved: Mark::new(),
    top_level: Mark::fresh(Mark::root()),
  });
  let original = (media_type.is_jsx() && has_top_level_await_name(&program)).then(|| program.clone());
  let mut program = post_process(program, &text);
  let is_changed = original.is_some_and(|original| original != program);
  if scope_analysis {
    GLOBALS.set(&globals, || marks.resolve(&mut program));
  }
  if minify.is_some() || ascii_only.is_some() || target.is_some() {
    prepare_for_emit(
      &mut program,
      minify.unwrap_or(false),
      ascii_only.unwrap_or(false),
      target.unwrap_or_else(EsVersion::latest),
    )
    .map_err(|(span, message)| {
      ParseDiagnostic::new(
        DiagnosticKind::Invalid(message.into()),
        span_to_range(span),
        &specifier,
        &text,
      )
    })?;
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
    scope_analysis,
    is_changed,
  })))
}
