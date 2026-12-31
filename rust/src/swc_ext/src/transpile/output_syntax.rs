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

//! Checks that the final program is valid JavaScript, where neither the
//! parser nor the transforms do.
//!
//! The parser recovers from some errors, and does not know others. Types are
//! gone here, so that a name in one is no error, and the program has the
//! strictness of the output. An import of the JSX runtime turns a script into
//! an ES module, whose rules then apply to all of its code.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::errors::HANDLER;
use swc_common::util::take::Take;
use swc_common::{BytePos, Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::es_decorators::is_lowered;
use super::jsx::has_use_strict;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::emit_literals::is_bare_base;
use crate::parse::ParsedSourceInner;
use crate::skipped_lines::skip_space;

/// The output of the transforms.
pub(super) struct Output {
  pub program: Program,
  /// Whether it runs as an ES module, even if no declaration tells so.
  pub is_module: bool,
  /// Whether the source is a script that only the JSX runtime can turn into a module.
  pub loads_runtime: bool,
}

impl Output {
  /// An empty output, or one that an error replaces.
  pub fn new(program: Program) -> Self {
    Self {
      program,
      is_module: false,
      loads_runtime: false,
    }
  }
}

/// What the output still needs, so that all engines accept it.
#[derive(Default)]
pub(super) struct Repairs {
  /// Parentheses around a base class such as `() => {}`.
  pub base_classes: bool,
  /// A function around the variable `await` in the value of a static field.
  pub static_awaits: bool,
  /// Parentheses around the variable `let` at the start of a statement or a loop head.
  pub variables: bool,
}

/// Fails if no JavaScript engine accepts the program.
pub(super) fn check(output: &Output, source: &ParsedSourceInner) -> Result<Repairs, ParseDiagnosticsError> {
  let Output {
    program,
    is_module,
    loads_runtime,
  } = output;
  // The parser drops a parameter such as `...a` in `(...a, b) => 1` and the comma in `(...a,) => 1`, so only its errors
  // tell about them.
  let is_misplaced = |error: &&ParseDiagnostic| {
    matches!(
      error.kind(),
      DiagnosticKind::Syntax(SyntaxError::CommaAfterRestElement | SyntaxError::TS1014)
    ) && !is_in_signature(&source.program, BytePos(error.range().start as u32 + 1))
  };
  if let Some(error) = source.diagnostics.iter().find(is_misplaced) {
    return Err(ParseDiagnosticsError(vec![error.clone()]));
  }
  let mut syntax = Syntax::new(program, *is_module, &source.text);
  program.visit_with(&mut syntax);
  if syntax.has_await {
    for id in std::mem::take(&mut syntax.await_names) {
      syntax.reserved_name(&id);
    }
  }
  let is_module = syntax.is_module;
  report(syntax.errors, is_module, *loads_runtime, source)?;
  Ok(syntax.repairs)
}

/// Fails if a class that the transform of the decorators changes is invalid.
pub(super) fn check_lowered_classes(
  program: &Program,
  is_module: bool,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  check_parts(program, Part::Classes, is_module, false, source)
}

/// Fails if a value of an attribute or a child is invalid that can become a part of a template. `loads_runtime` tells that
/// only the import of the JSX runtime makes the program a module.
pub(super) fn check_jsx_values(
  program: &Program,
  is_module: bool,
  loads_runtime: bool,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  check_parts(
    program,
    Part::JsxValues,
    is_module || loads_runtime,
    loads_runtime,
    source,
  )
}

fn check_parts(
  program: &Program,
  part: Part,
  is_module: bool,
  loads_runtime: bool,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  let mut syntax = Syntax::new(program, is_module, &source.text);
  syntax.has_es_decorators = part == Part::Classes;
  syntax.parts = Some((part, vec![]));
  program.visit_with(&mut syntax);
  let errors = syntax.parts.map(|(_, errors)| errors);
  report(errors.unwrap_or_default(), syntax.is_module, loads_runtime, source)
}

/// Reports what is invalid in an import whose declaration does not stay in the output.
pub(super) fn check_import(import: &ImportDecl, text: &str) {
  check_module_syntax(import, text);
}

/// Reports what is invalid in `export { a as b }` or `export { a } from "m"`.
pub(super) fn check_named_export(export: &NamedExport, text: &str) {
  check_module_syntax(export, text);
}

/// The names that an export has in other modules. `export * from "m"` does not name anything.
pub(super) fn exported_names(export: &NamedExport) -> impl Iterator<Item = (Atom, Span)> + '_ {
  export.specifiers.iter().map(|specifier| match specifier {
    ExportSpecifier::Default(specifier) => (specifier.exported.sym.clone(), specifier.exported.span),
    ExportSpecifier::Named(specifier) => {
      let name = specifier.exported.as_ref().unwrap_or(&specifier.orig);
      (name.atom().into_owned(), name.span())
    }
    ExportSpecifier::Namespace(specifier) => (specifier.name.atom().into_owned(), specifier.name.span()),
  })
}

/// Reports each name that a module exports again. The other names are the ones of exports that the module had before.
pub(super) fn check_exported_names(program: &Program, others: Vec<(Atom, Span)>) {
  let mut names = others;
  let items = program.as_module().map_or(&[][..], |module| &module.body);
  for declaration in items.iter().filter_map(ModuleItem::as_module_decl) {
    match declaration {
      ModuleDecl::ExportDecl(export) => match &export.decl {
        Decl::Class(class) => names.push((class.ident.sym.clone(), class.ident.span)),
        Decl::Fn(function) => names.push((function.ident.sym.clone(), function.ident.span)),
        Decl::Var(var) => {
          let ids = find_pat_ids::<_, Ident>(&var.decls).into_iter();
          names.extend(ids.map(|id| (id.sym, id.span)));
        }
        _ => {}
      },
      ModuleDecl::ExportDefaultDecl(export) => names.push(("default".into(), export.span)),
      ModuleDecl::ExportDefaultExpr(export) => names.push(("default".into(), export.span)),
      ModuleDecl::ExportNamed(export) => names.extend(exported_names(export)),
      _ => {}
    }
  }
  names.sort_by_key(|(_, span)| span.lo);
  let mut known = HashSet::new();
  for (name, span) in names {
    if !known.insert(name.clone()) {
      let message = format!("A module cannot export the name '{}' twice", name.escape_debug());
      HANDLER.with(|handler| handler.struct_span_err(span, &message).emit());
    }
  }
}

/// Reports what is invalid in `export * from "m"`.
pub(super) fn check_export_all(export: &ExportAll, text: &str) {
  check_module_syntax(export, text);
}

/// Reports what is invalid in the name of a module, e.g. of `import a = require("m")`.
pub(super) fn check_module_source(source: &Str, text: &str) {
  check_module_syntax(source, text);
}

/// All of these have the rules of an ES module, whatever the output is.
fn check_module_syntax<'a>(node: &impl VisitWith<Syntax<'a>>, text: &'a str) {
  let mut syntax = Syntax::new(&Program::Module(Default::default()), true, text);
  node.visit_with(&mut syntax);
  for (span, error) in syntax.errors {
    let message = match error {
      Invalid::Expression => "Expression expected".to_owned(),
      Invalid::InModule(feature) | Invalid::InStrictMode(feature) => {
        format!("{feature} is not allowed in an import or an export")
      }
      Invalid::Syntax(message) => message,
    };
    HANDLER.with(|handler| handler.struct_span_err(span, &message).emit());
  }
}

/// Fails with the first error.
fn report(
  errors: Vec<(Span, Invalid)>,
  is_module: bool,
  loads_runtime: bool,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  let Some((span, error)) = errors.into_iter().min_by_key(|(span, _)| span.lo) else {
    return Ok(());
  };
  let kind = match error {
    Invalid::Expression => {
      // The parser reported why it recovered.
      let start = span_to_range(span).start;
      let known = source.diagnostics.iter().filter(|known| known.range().start >= start);
      if let Some(known) = known.min_by_key(|known| known.range().start) {
        return Err(ParseDiagnosticsError(vec![known.clone()]));
      }
      DiagnosticKind::Syntax(SyntaxError::TS1109)
    }
    Invalid::Syntax(message) => DiagnosticKind::Invalid(message.into()),
    Invalid::InModule(feature) if loads_runtime => DiagnosticKind::ScriptOnly {
      feature,
      // Without an import, the runtime is loaded with `await import()`.
      is_module,
    },
    Invalid::InModule(feature) => DiagnosticKind::Invalid(format!("{feature} is not allowed in an ES module").into()),
    Invalid::InStrictMode(feature) => {
      DiagnosticKind::Invalid(format!("{feature} is not allowed in strict mode").into())
    }
  };
  let error = ParseDiagnostic::new(kind, span_to_range(span), &source.specifier, &source.text);
  Err(ParseDiagnosticsError(vec![if span.is_dummy() {
    error.without_location()
  } else {
    error
  }]))
}

/// Whether the program only runs as an ES module because of `import.meta`.
pub(super) fn has_import_meta(program: &Program) -> bool {
  let mut meta = ImportMeta(false);
  program.visit_with(&mut meta);
  meta.0
}

struct ImportMeta(bool);

impl Visit for ImportMeta {
  noop_visit_type!();

  fn visit_meta_prop_expr(&mut self, expr: &MetaPropExpr) {
    self.0 |= expr.kind == MetaPropKind::ImportMeta;
  }
}

/// Whether a position belongs to a type or a function without a body, which have no code.
fn is_in_signature(program: &Program, position: BytePos) -> bool {
  let mut signatures = Signatures {
    position,
    is_found: false,
  };
  program.visit_with(&mut signatures);
  signatures.is_found
}

struct Signatures {
  position: BytePos,
  is_found: bool,
}

impl Signatures {
  fn add(&mut self, span: Span) {
    self.is_found |= span.lo <= self.position && self.position < span.hi;
  }
}

impl Visit for Signatures {
  fn visit_constructor(&mut self, constructor: &Constructor) {
    if constructor.body.is_none() {
      self.add(constructor.span);
    }
    constructor.visit_children_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    if function.body.is_none() {
      self.add(function.span);
    }
    function.visit_children_with(self);
  }

  fn visit_ts_type(&mut self, ty: &TsType) {
    self.add(ty.span());
    ty.visit_children_with(self);
  }

  fn visit_ts_type_element(&mut self, element: &TsTypeElement) {
    self.add(element.span());
    element.visit_children_with(self);
  }
}

/// Whether a call of `import()` has the arguments that engines accept. `import.source()` takes no options.
pub(super) fn has_import_arguments(import: &Import, args: &[ExprOrSpread]) -> bool {
  let count = if import.phase == ImportPhase::Source { 1 } else { 2 };
  (1..=count).contains(&args.len()) && args.iter().all(|arg| arg.spread.is_none())
}

/// Whether a string has an escape sequence that strict mode forbids: `\1`, `\8` or `\0` before a digit.
pub(super) fn has_legacy_escape(raw: &str) -> bool {
  let mut chars = raw.chars().peekable();
  while let Some(c) = chars.next() {
    if c == '\\'
      && match chars.next() {
        Some('0') => chars.peek().is_some_and(char::is_ascii_digit),
        Some(c) => c.is_ascii_digit(),
        None => false,
      }
    {
      return true;
    }
  }
  false
}

/// The spelling of a name in the source. The position of a generated name can be the one of other code.
pub(super) fn raw_name(text: &str, span: Span) -> &str {
  let raw = text.get(span_to_range(span)).unwrap_or_default();
  let is_raw = |c: char| matches!(c, '\\' | '{' | '}' | '#') || Ident::is_valid_continue(c);
  &raw[..raw.find(|c| !is_raw(c)).unwrap_or(raw.len())]
}

/// The call in `new import("m")`, which needs parentheses around it. The output always has them.
pub(super) fn constructed_import(new: &NewExpr, text: &str) -> Option<Span> {
  let import = first_import(&new.callee)?;
  let start = span_to_range(new.span).start + "new".len();
  let next = start + skip_space(text.get(start..)?, 0);
  (next == span_to_range(import).start).then_some(import)
}

const INVALID_ESCAPE: &str = "Invalid Unicode or hexadecimal escape sequence";

/// Whether a string has an escape sequence such as `\u{1_2}`, which the parser accepts.
pub(super) fn has_invalid_escape(raw: &str) -> bool {
  let is_hex = |text: Option<&str>| text.is_some_and(|text| text.chars().all(|c| c.is_ascii_hexdigit()));
  let mut rest = raw;
  while let Some(index) = rest.find('\\') {
    rest = &rest[index + 1..];
    let is_valid = if let Some(code) = rest.strip_prefix("u{") {
      let digits = code.split('}').next();
      is_hex(digits) && digits.is_some_and(|code| u32::from_str_radix(code, 16).is_ok_and(|code| code <= 0x10ffff))
    } else if let Some(code) = rest.strip_prefix('u') {
      is_hex(code.get(..4))
    } else if let Some(code) = rest.strip_prefix('x') {
      is_hex(code.get(..2))
    } else {
      true
    };
    if !is_valid {
      return true;
    }
    // A backslash can escape another one.
    let mut chars = rest.chars();
    chars.next();
    rest = chars.as_str();
  }
  false
}

/// The first import attribute that no engine accepts. `import()` takes an object with any of them.
pub(super) fn invalid_attribute(attributes: &ObjectLit) -> Option<(Span, &'static str)> {
  let mut names = HashSet::new();
  attributes.props.iter().find_map(|prop| {
    let PropOrSpread::Prop(prop) = prop else {
      return Some((prop.span(), "An import attribute needs a name"));
    };
    let Prop::KeyValue(KeyValueProp { key, value }) = &**prop else {
      return Some((prop.span(), "An import attribute needs a value"));
    };
    let name = match key {
      PropName::Ident(id) => id.sym.clone().into(),
      PropName::Str(name) => name.value.clone(),
      _ => {
        return Some((
          key.span(),
          "The name of an import attribute must be an identifier or a string",
        ));
      }
    };
    if !names.insert(name) {
      return Some((key.span(), "Another import attribute has the same name"));
    }
    (!matches!(&**value, Expr::Lit(Lit::Str(_))))
      .then(|| (value.span(), "The value of an import attribute must be a string"))
  })
}

/// The expression that a member, a call or an operator starts with.
fn first_operand(expr: &Expr) -> Option<&Expr> {
  Some(match expr {
    Expr::Assign(AssignExpr {
      left: AssignTarget::Simple(SimpleAssignTarget::Member(member)),
      ..
    }) => &member.obj,
    Expr::Bin(bin) => &bin.left,
    Expr::Call(call) => call.callee.as_expr()?,
    Expr::Cond(cond) => &cond.test,
    Expr::Member(member) => &member.obj,
    Expr::OptChain(chain) => match &*chain.base {
      OptChainBase::Call(call) => &call.callee,
      OptChainBase::Member(member) => &member.obj,
    },
    Expr::Seq(seq) => seq.exprs.first()?,
    Expr::TaggedTpl(template) => &template.tag,
    Expr::Update(update) if !update.prefix => &update.arg,
    _ => return None,
  })
}

/// The call of `import()` that a callee starts with.
fn first_import(mut callee: &Expr) -> Option<Span> {
  loop {
    callee = match callee {
      Expr::Call(call) if call.callee.is_import() => return Some(call.span),
      Expr::Paren(paren) => &paren.expr,
      callee => first_operand(callee)?,
    };
  }
}

/// Whether the text of an expression starts with the variable `let`, and with `let[` if `in_bracket` is set.
fn starts_with_let(mut expr: &Expr, in_bracket: bool) -> bool {
  loop {
    let has_bracket = match expr {
      Expr::Assign(AssignExpr {
        left: AssignTarget::Simple(SimpleAssignTarget::Member(member)),
        ..
      })
      | Expr::Member(member) => member.prop.is_computed(),
      _ => false,
    };
    let Some(first) = first_operand(expr) else {
      return !in_bracket && expr.is_ident_ref_to("let");
    };
    if first.is_ident_ref_to("let") {
      return !in_bracket || has_bracket;
    }
    expr = first;
  }
}

fn head_starts_with_let(head: &ForHead, in_bracket: bool) -> bool {
  match head {
    ForHead::Pat(pat) => match &**pat {
      Pat::Expr(expr) => starts_with_let(expr, in_bracket),
      Pat::Ident(id) => !in_bracket && id.sym == "let",
      _ => false,
    },
    _ => false,
  }
}

/// `(let)[0] = 1` and `for ((let) of [1]) {}`. Only code that is not strict has this variable.
pub(super) struct LetParens;

impl LetParens {
  fn wrap(expr: &mut Expr) {
    if expr.is_ident_ref_to("let") {
      *expr = ParenExpr {
        span: expr.span(),
        expr: Box::new(expr.take()),
      }
      .into();
      return;
    }
    let first = match expr {
      Expr::Assign(AssignExpr {
        left: AssignTarget::Simple(SimpleAssignTarget::Member(member)),
        ..
      }) => &mut member.obj,
      Expr::Bin(bin) => &mut bin.left,
      Expr::Call(CallExpr {
        callee: Callee::Expr(callee),
        ..
      }) => callee,
      Expr::Cond(cond) => &mut cond.test,
      Expr::Member(member) => &mut member.obj,
      Expr::OptChain(chain) => match &mut *chain.base {
        OptChainBase::Call(call) => &mut call.callee,
        OptChainBase::Member(member) => &mut member.obj,
      },
      Expr::Seq(seq) => match seq.exprs.first_mut() {
        Some(first) => first,
        None => return,
      },
      Expr::TaggedTpl(template) => &mut template.tag,
      Expr::Update(update) if !update.prefix => &mut update.arg,
      _ => return,
    };
    Self::wrap(first);
  }

  fn wrap_head(head: &mut ForHead, in_bracket: bool) {
    if head_starts_with_let(head, in_bracket)
      && let ForHead::Pat(pat) = head
    {
      let mut expr = match &mut **pat {
        Pat::Expr(expr) => expr.take(),
        Pat::Ident(id) => Box::new(id.id.take().into()),
        _ => return,
      };
      Self::wrap(&mut expr);
      **pat = Pat::Expr(expr);
    }
  }
}

impl VisitMut for LetParens {
  noop_visit_mut_type!();

  fn visit_mut_expr_stmt(&mut self, stmt: &mut ExprStmt) {
    if starts_with_let(&stmt.expr, true) {
      Self::wrap(&mut stmt.expr);
    }
    stmt.visit_mut_children_with(self);
  }

  fn visit_mut_for_in_stmt(&mut self, stmt: &mut ForInStmt) {
    Self::wrap_head(&mut stmt.left, true);
    stmt.visit_mut_children_with(self);
  }

  fn visit_mut_for_of_stmt(&mut self, stmt: &mut ForOfStmt) {
    Self::wrap_head(&mut stmt.left, false);
    stmt.visit_mut_children_with(self);
  }

  fn visit_mut_for_stmt(&mut self, stmt: &mut ForStmt) {
    if let Some(VarDeclOrExpr::Expr(init)) = &mut stmt.init
      && starts_with_let(init, true)
    {
      Self::wrap(init);
    }
    stmt.visit_mut_children_with(self);
  }
}

enum Invalid {
  /// A missing expression, e.g. in `!()`.
  Expression,
  InModule(String),
  InStrictMode(String),
  Syntax(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Strictness {
  /// All code of an ES module.
  Module,
  Sloppy,
  /// The code of a class, or after a directive.
  Strict,
}

/// Whether `await` is a name at a position.
#[derive(Clone, Copy, PartialEq)]
enum AwaitName {
  Allowed,
  Reserved,
  /// Only if nothing awaits at the top level, which needs an async function around the output.
  TopLevel,
}

#[derive(Clone, Copy)]
struct Context {
  await_name: AwaitName,
  /// Whether the function awaits or yields here. Its parameters do neither.
  can_await: bool,
  can_yield: bool,
  can_break: bool,
  can_continue: bool,
  can_return: bool,
  /// Fields and static blocks have no `arguments`.
  has_arguments: bool,
  has_new_target: bool,
  /// Whether `yield` is not a name outside of strict mode.
  in_generator: bool,
  /// Whether this is the value of a static field, outside of the functions in it.
  in_static_field: bool,
  strictness: Strictness,
  /// Whether `super()` and `super.x` are possible.
  super_call: bool,
  super_member: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Declaration {
  /// The parameter of `catch (e)`, which `var` can repeat.
  CatchParameter,
  /// A function in a block, which another one can repeat outside of strict mode.
  Function,
  Lexical,
  /// A function at the top level of a module, which a script could repeat.
  ModuleFunction,
  /// Also a parameter and a function of the scope of a function.
  Var,
}

/// What a transform changes, so that the final program does not show whether it was valid.
#[derive(Clone, Copy, PartialEq)]
enum Part {
  /// The classes with decorators.
  Classes,
  /// Strings and numbers in JSX.
  JsxValues,
}

#[derive(Default)]
struct Scope {
  is_function: bool,
  names: HashMap<Atom, Declaration>,
}

struct Syntax<'a> {
  /// The names `await` that are only invalid if something awaits at the top level.
  await_names: Vec<Ident>,
  context: Context,
  errors: Vec<(Span, Invalid)>,
  /// Whether decorators follow the rules of ES, where few expressions need no parentheses.
  has_es_decorators: bool,
  has_await: bool,
  /// Whether the source has a backslash.
  has_escapes: bool,
  is_module: bool,
  /// The labels around the current position in the same function, and whether each of them belongs to a loop.
  labels: Vec<(Atom, bool)>,
  /// The errors in some parts of the program, if only they count.
  parts: Option<(Part, Vec<(Span, Invalid)>)>,
  repairs: Repairs,
  /// The private names of the classes around the current position.
  privates: Vec<HashSet<Atom>>,
  scopes: Vec<Scope>,
  /// The source.
  text: &'a str,
}

impl<'a> Syntax<'a> {
  fn new(program: &Program, is_module: bool, text: &'a str) -> Self {
    let (is_module, is_strict) = match program {
      Program::Module(module) => (
        is_module || module.body.iter().any(ModuleItem::is_module_decl),
        has_use_strict(module.body.iter().map_while(ModuleItem::as_stmt)),
      ),
      Program::Script(script) => (false, has_use_strict(&script.body)),
    };
    let (await_name, strictness) = match (is_module, is_strict) {
      (true, _) => (AwaitName::Reserved, Strictness::Module),
      (false, true) => (AwaitName::TopLevel, Strictness::Strict),
      (false, false) => (AwaitName::TopLevel, Strictness::Sloppy),
    };
    Self {
      await_names: vec![],
      // A script can also be the body of a function, or of an async one.
      context: Context {
        await_name,
        can_await: true,
        can_yield: false,
        can_break: false,
        can_continue: false,
        can_return: !is_module,
        has_arguments: true,
        has_new_target: !is_module,
        in_generator: false,
        in_static_field: false,
        strictness,
        super_call: false,
        super_member: false,
      },
      errors: vec![],
      has_es_decorators: false,
      has_await: false,
      has_escapes: text.contains('\\'),
      is_module,
      labels: vec![],
      parts: None,
      repairs: Repairs::default(),
      privates: vec![],
      scopes: vec![Scope {
        // The functions of a module are lexical declarations.
        is_function: !is_module,
        ..Default::default()
      }],
      text,
    }
  }

  fn add(&mut self, span: Span, message: impl Into<String>) {
    self.errors.push((span, Invalid::Syntax(message.into())));
  }

  /// Something that only sloppy code can do.
  fn sloppy(&mut self, span: Span, feature: impl Into<String>) {
    match self.context.strictness {
      Strictness::Module => self.errors.push((span, Invalid::InModule(feature.into()))),
      Strictness::Sloppy => {}
      Strictness::Strict => self.errors.push((span, Invalid::InStrictMode(feature.into()))),
    }
  }

  fn reserved_name(&mut self, id: &Ident) {
    let feature = format!("The name '{}'", id.sym);
    self.errors.push((id.span, Invalid::InModule(feature)));
  }

  /// An escape sequence can put any character into a name. The parser also accepts invalid ones such as `\u{1_61}`.
  fn check_name(&mut self, name: &Atom, span: Span) {
    if self.has_escapes && has_invalid_escape(raw_name(self.text, span)) {
      return self.add(span, INVALID_ESCAPE);
    }
    let mut chars = name.chars();
    if !chars.next().is_some_and(Ident::is_valid_start) || !chars.all(Ident::is_valid_continue) {
      self.add(span, format!("'{}' is not a valid name", name.escape_debug()));
    }
  }

  /// The name of an import or an export. It has to be a text, which half of a surrogate pair is not.
  fn export_name(&mut self, name: &ModuleExportName) {
    match name {
      ModuleExportName::Ident(id) => self.check_name(&id.sym, id.span),
      ModuleExportName::Str(name) => {
        name.visit_with(self);
        if name.value.as_str().is_none() {
          self.add(
            name.span,
            "The name of an import or an export cannot have an unpaired surrogate",
          );
        }
      }
    }
  }

  /// `using`, `let` and `const` have a rule of their own for the name `let`.
  fn declare_lexical(&mut self, pat: &Pat) {
    self.declare_pat(pat, Declaration::Lexical);
    if let Some(id) = find_pat_ids::<_, Ident>(pat).iter().find(|id| id.sym == "let") {
      self.add(id.span, "'let', 'const' and 'using' cannot declare the name 'let'");
    }
  }

  /// The keys and the values of `with { type: "json" }`.
  fn attributes(&mut self, attributes: Option<&ObjectLit>) {
    if let Some((span, message)) = attributes.and_then(invalid_attribute) {
      self.add(span, message);
    }
    attributes.iter().for_each(|attributes| attributes.visit_with(self));
  }

  /// A declared or assigned name.
  fn target(&mut self, id: &Ident) {
    if matches!(id.sym.as_str(), "arguments" | "eval") {
      self.sloppy(id.span, format!("Another value for '{}'", id.sym));
    }
  }

  fn target_expr(&mut self, expr: &Expr) {
    if let Expr::Ident(id) = expr.unwrap_parens() {
      self.target(id);
    }
  }

  fn declare(&mut self, id: &Ident, declaration: Declaration) {
    use Declaration::{CatchParameter, Function, ModuleFunction, Var};
    let mut is_valid = true;
    let mut is_sloppy = false;
    // A variable belongs to the function, but no block around it can have a lexical declaration of its name.
    for scope in self.scopes.iter_mut().rev() {
      let known = scope.names.get(&id.sym).copied();
      match (known, declaration) {
        (None, _) => drop(scope.names.insert(id.sym.clone(), declaration)),
        (Some(Var | CatchParameter), Var) => {}
        (Some(Function), Function) | (Some(ModuleFunction | Var), ModuleFunction) | (Some(ModuleFunction), Var) => {
          is_sloppy = true;
        }
        _ => is_valid = false,
      }
      if declaration != Var || scope.is_function {
        break;
      }
    }
    if !is_valid {
      self.add(id.span, format!("Identifier '{}' has already been declared", id.sym));
    } else if is_sloppy {
      self.sloppy(id.span, format!("Another declaration of '{}'", id.sym));
    }
  }

  fn declare_pat(&mut self, pat: &Pat, declaration: Declaration) {
    if let Pat::Ident(id) = pat {
      self.declare(id, declaration);
    } else {
      for id in find_pat_ids::<_, Ident>(pat) {
        self.declare(&id, declaration);
      }
    }
  }

  /// Visits a part of the program whose errors count. Returns whether it is one.
  fn visit_part(&mut self, part: Part, visit: impl FnOnce(&mut Self)) -> bool {
    let Some((_, errors)) = self.parts.take_if(|(known, _)| *known == part) else {
      return false;
    };
    let outer = std::mem::replace(&mut self.errors, errors);
    visit(self);
    self.parts = Some((part, std::mem::replace(&mut self.errors, outer)));
    true
  }

  fn with_context(&mut self, context: Context, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.context, context);
    visit(self);
    self.context = parent;
  }

  fn with_scope(&mut self, is_function: bool, visit: impl FnOnce(&mut Self)) {
    self.scopes.push(Scope {
      is_function,
      ..Default::default()
    });
    visit(self);
    self.scopes.pop();
  }

  /// A function has a scope with its parameters and the declarations of its body.
  fn function(&mut self, context: Context, params: Vec<&Pat>, is_unique: bool, stmts: &[Stmt]) {
    self.function_with_params(context, context, params, is_unique, |this| stmts.visit_with(this));
  }

  /// The parameters of an arrow function follow the rules for names of the code around it.
  fn function_with_params(
    &mut self,
    context: Context,
    param_context: Context,
    params: Vec<&Pat>,
    is_unique: bool,
    visit_body: impl FnOnce(&mut Self),
  ) {
    let is_unique = is_unique || !params.iter().all(|pat| pat.is_ident());
    let labels = std::mem::take(&mut self.labels);
    let param_context = Context {
      can_await: false,
      can_yield: false,
      ..param_context
    };
    let last = params.len().saturating_sub(1);
    self.with_scope(true, |this| {
      this.with_context(param_context, |this| {
        for (index, pat) in params.into_iter().enumerate() {
          if let Pat::Rest(rest) = pat
            && (index != last || rest.arg.is_assign())
          {
            this.add(
              pat.span(),
              "A rest parameter must be the last one and has no default value",
            );
          }
          for id in find_pat_ids::<_, Ident>(pat) {
            let is_new = this.scopes.last_mut().is_some_and(|scope| {
              let known = scope.names.insert(id.sym.clone(), Declaration::Var);
              known.is_none()
            });
            if !is_new && is_unique {
              this.add(id.span, format!("Another parameter has the name '{}'", id.sym));
            } else if !is_new {
              this.sloppy(id.span, format!("Another parameter '{}'", id.sym));
            }
          }
          pat.visit_with(this);
        }
      });
      this.with_context(context, visit_body);
    });
    self.labels = labels;
  }

  /// The rules of a function that has nothing from the code around it but its strictness and its names.
  fn function_context(&self, is_async: bool, is_generator: bool, strictness: Strictness) -> Context {
    Context {
      await_name: self.await_name(is_async),
      can_await: is_async,
      can_yield: is_generator,
      can_break: false,
      can_continue: false,
      can_return: true,
      has_arguments: true,
      has_new_target: true,
      in_generator: is_generator,
      in_static_field: false,
      strictness,
      super_call: false,
      super_member: false,
    }
  }

  fn strictness_of(&self, stmts: &[Stmt]) -> Strictness {
    match self.context.strictness {
      Strictness::Sloppy if has_use_strict(stmts) => Strictness::Strict,
      strictness => strictness,
    }
  }

  fn plain_function(&mut self, function: &Function, is_method: bool) {
    function.decorators.visit_with(self);
    let stmts = function.body.as_ref().map_or(&[][..], |body| &body.stmts);
    let context = Context {
      super_member: is_method,
      ..self.function_context(function.is_async, function.is_generator, self.strictness_of(stmts))
    };
    let params = function.params.iter().map(|param| &param.pat).collect();
    self.function(context, params, is_method, stmts);
  }

  /// The directives of a function also apply to its name. The code around a declaration and the function itself tell
  /// whether an expression can have a name such as `await`.
  fn named_function(&mut self, id: &Ident, function: &Function, context: Context) {
    let stmts = function.body.as_ref().map_or(&[][..], |body| &body.stmts);
    let context = Context {
      strictness: self.strictness_of(stmts),
      ..context
    };
    self.with_context(context, |this| {
      this.target(id);
      id.visit_with(this);
    });
    self.plain_function(function, false);
  }

  /// Something at this position waits.
  fn awaits(&mut self, span: Span) {
    if !self.context.can_await {
      self.add(span, "'await' is not possible here");
    }
    self.has_await |= self.context.await_name == AwaitName::TopLevel;
  }

  /// The rule for `await` in a function.
  fn await_name(&self, is_async: bool) -> AwaitName {
    if is_async || self.is_module {
      AwaitName::Reserved
    } else {
      AwaitName::Allowed
    }
  }

  /// All code of a class is strict, including its name.
  fn class_context(&self) -> Context {
    let strictness = match self.context.strictness {
      Strictness::Sloppy => Strictness::Strict,
      strictness => strictness,
    };
    Context {
      strictness,
      ..self.context
    }
  }

  fn class_name(&mut self, id: &Ident) {
    self.with_context(self.class_context(), |this| {
      this.target(id);
      id.visit_with(this);
    });
  }

  /// The value of a field runs like a method.
  fn initializer(&mut self, value: &Option<Box<Expr>>, is_static: bool) {
    let context = Context {
      has_arguments: false,
      in_static_field: is_static,
      super_member: true,
      ..self.function_context(false, false, self.context.strictness)
    };
    self.with_context(context, |this| this.with_scope(true, |this| value.visit_with(this)));
  }

  /// A loop, a branch or a label takes a statement, such as `var`, but no declaration, and no labeled one either.
  fn single_statement(&mut self, stmt: &Stmt) {
    if let Stmt::Decl(decl) = unlabeled(stmt)
      && !decl.as_var().is_some_and(|var| var.kind == VarDeclKind::Var)
    {
      self.add(decl.span(), "A declaration needs a block here");
    }
  }

  fn loop_body(&mut self, stmt: &Stmt) {
    self.single_statement(stmt);
    let context = Context {
      can_break: true,
      can_continue: true,
      ..self.context
    };
    self.with_context(context, |this| stmt.visit_with(this));
  }

  /// The private names that a class declares. Only a getter and a setter can share one.
  fn private_names(&mut self, class: &Class) -> HashSet<Atom> {
    let mut names: HashMap<&Atom, (MethodKind, bool)> = HashMap::new();
    for member in &class.body {
      let (name, kind, is_static) = match member {
        ClassMember::AutoAccessor(AutoAccessor {
          key: Key::Private(name),
          is_static,
          ..
        }) => (name, MethodKind::Method, *is_static),
        ClassMember::PrivateMethod(method) => (&method.key, method.kind, method.is_static),
        ClassMember::PrivateProp(prop) => (&prop.key, MethodKind::Method, prop.is_static),
        _ => continue,
      };
      self.check_name(&name.name, name.span);
      let is_pair = |known: MethodKind| {
        matches!(
          (known, kind),
          (MethodKind::Getter, MethodKind::Setter) | (MethodKind::Setter, MethodKind::Getter)
        )
      };
      if let Some((known, known_static)) = names.insert(&name.name, (kind, is_static)) {
        if !is_pair(known) || known_static != is_static {
          self.add(
            name.span,
            format!("Private name '#{}' has already been declared", name.name),
          );
        }
        // Nothing can follow a pair.
        names.insert(&name.name, (MethodKind::Method, is_static));
      }
    }
    names.into_keys().cloned().collect()
  }

  /// The names that a member of a class cannot have. `is_method` excludes fields.
  fn member_name(&mut self, key: &PropName, is_static: bool, is_method: bool) {
    let has_name = |name: &str| match key {
      PropName::Ident(id) => id.sym == name,
      PropName::Str(value) => value.value == name,
      _ => false,
    };
    if has_name("constructor") && !(is_static && is_method) {
      // The parser reads an ordinary constructor as one.
      self.add(
        key.span(),
        if is_method {
          "A constructor cannot be a getter, a setter, a generator or an async function"
        } else {
          "A class cannot have a field with the name 'constructor'"
        },
      );
    }
    if is_static && has_name("prototype") {
      self.add(
        key.span(),
        "A class cannot have a static member with the name 'prototype'",
      );
    }
  }
}

impl Visit for Syntax<'_> {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    let stmts = match &*arrow.body {
      ArrowFunctionBody::Expr(_) => &[][..],
      ArrowFunctionBody::FunctionBody(body) => &body.stmts,
    };
    let context = Context {
      await_name: self.await_name(arrow.is_async),
      can_await: arrow.is_async,
      can_yield: false,
      can_break: false,
      can_continue: false,
      can_return: true,
      in_generator: false,
      in_static_field: false,
      strictness: self.strictness_of(stmts),
      ..self.context
    };
    let param_context = Context {
      await_name: if arrow.is_async {
        AwaitName::Reserved
      } else {
        self.context.await_name
      },
      in_generator: self.context.in_generator,
      in_static_field: self.context.in_static_field,
      ..context
    };
    let params = arrow.params.iter().collect();
    self.function_with_params(context, param_context, params, true, |this| match &*arrow.body {
      ArrowFunctionBody::Expr(expr) => expr.visit_with(this),
      ArrowFunctionBody::FunctionBody(body) => body.stmts.visit_with(this),
    });
  }

  fn visit_assign_pat_prop(&mut self, prop: &AssignPatProp) {
    self.target(&prop.key);
    prop.visit_children_with(self);
  }

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    accessor.decorators.visit_with(self);
    if let Key::Public(key) = &accessor.key {
      self.member_name(key, accessor.is_static, false);
      key.visit_with(self);
    }
    self.initializer(&accessor.value, accessor.is_static);
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    self.awaits(expr.span);
    expr.visit_children_with(self);
  }

  /// A private name is only an operand on the left of `in`.
  fn visit_bin_expr(&mut self, bin: &BinExpr) {
    match &*bin.left {
      Expr::PrivateName(name) if bin.op == BinaryOp::In => name.visit_with(self),
      left => left.visit_with(self),
    }
    bin.right.visit_with(self);
  }

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.target(id);
    id.visit_children_with(self);
  }

  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.with_scope(false, |this| block.visit_children_with(this));
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    match &call.callee {
      Callee::Import(import) if !has_import_arguments(import, &call.args) => {
        let span = call
          .args
          .iter()
          .find(|arg| arg.spread.is_some())
          .map_or(call.span, Spanned::span);
        let message = match import.phase {
          ImportPhase::Source => "import.source() takes one argument and no import attributes",
          _ => "import() takes one or two arguments, and none of them can be a spread element",
        };
        self.add(span, message);
      }
      Callee::Super(callee) if !self.context.super_call => {
        self.add(
          callee.span,
          "super() is only possible in the constructor of a derived class",
        );
      }
      _ => {}
    }
    call.visit_children_with(self);
  }

  fn visit_break_stmt(&mut self, stmt: &BreakStmt) {
    let is_valid = match &stmt.label {
      Some(label) => self.labels.iter().any(|(known, _)| *known == label.sym),
      None => self.context.can_break,
    };
    if !is_valid {
      self.add(stmt.span, "A 'break' statement has nothing to leave here");
    }
  }

  fn visit_catch_clause(&mut self, clause: &CatchClause) {
    self.with_scope(false, |this| {
      if let Some(pat) = &clause.param {
        let declaration = if pat.is_ident() {
          Declaration::CatchParameter
        } else {
          Declaration::Lexical
        };
        this.declare_pat(pat, declaration);
        pat.visit_with(this);
      }
      clause.body.stmts.visit_with(this);
    });
  }

  fn visit_class(&mut self, class: &Class) {
    if is_lowered(class) && self.visit_part(Part::Classes, |this| this.visit_class(class)) {
      return;
    }
    self.repairs.base_classes |= class.super_class.as_deref().is_some_and(is_bare_base);
    self.with_context(self.class_context(), |this| {
      class.decorators.visit_with(this);
      class.super_class.visit_with(this);
      let names = this.private_names(class);
      this.privates.push(names);
      for member in &class.body {
        if let ClassMember::Constructor(constructor) = member {
          let stmts = constructor.body.as_ref().map_or(&[][..], |body| &body.stmts);
          let context = Context {
            super_call: class.super_class.is_some(),
            super_member: true,
            ..this.function_context(false, false, this.context.strictness)
          };
          let params = constructor.params.iter().filter_map(|param| match param {
            ParamOrTsParamProp::Param(param) => Some(&param.pat),
            ParamOrTsParamProp::TsParamProp(_) => None,
          });
          this.function(context, params.collect(), true, stmts);
        } else {
          member.visit_with(this);
        }
      }
      this.privates.pop();
    });
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.declare(&class.ident, Declaration::Lexical);
    self.class_name(&class.ident);
    class.class.visit_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    class.ident.iter().for_each(|id| self.class_name(id));
    class.class.visit_with(self);
  }

  fn visit_class_method(&mut self, method: &ClassMethod) {
    self.member_name(&method.key, method.is_static, true);
    method.key.visit_with(self);
    self.plain_function(&method.function, true);
  }

  fn visit_class_prop(&mut self, prop: &ClassProp) {
    prop.decorators.visit_with(self);
    self.member_name(&prop.key, prop.is_static, false);
    prop.key.visit_with(self);
    self.initializer(&prop.value, prop.is_static);
  }

  fn visit_continue_stmt(&mut self, stmt: &ContinueStmt) {
    let is_valid = match &stmt.label {
      Some(label) => self
        .labels
        .iter()
        .any(|(known, is_loop)| *known == label.sym && *is_loop),
      None => self.context.can_continue,
    };
    if !is_valid {
      self.add(stmt.span, "A 'continue' statement needs a loop around it");
    }
  }

  fn visit_decorator(&mut self, decorator: &Decorator) {
    if self.has_es_decorators && !is_es_decorator(decorator, self.text) {
      self.add(
        decorator.span,
        "A decorator needs parentheses, unless it is a name, a member such as 'a.b', or a call of one of them",
      );
    }
    decorator.visit_children_with(self);
  }

  fn visit_do_while_stmt(&mut self, stmt: &DoWhileStmt) {
    self.loop_body(&stmt.body);
    stmt.test.visit_with(self);
  }

  fn visit_export_all(&mut self, export: &ExportAll) {
    export.src.visit_with(self);
    self.attributes(export.with.as_deref());
  }

  fn visit_export_default_decl(&mut self, export: &ExportDefaultDecl) {
    match &export.decl {
      DefaultDecl::Class(ClassExpr { ident: Some(id), .. }) | DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => {
        self.declare(id, Declaration::Lexical);
      }
      _ => {}
    }
    export.visit_children_with(self);
  }

  fn visit_expr(&mut self, expr: &Expr) {
    if let Expr::PrivateName(name) = expr {
      self.add(name.span, "A private name can only be on the left of 'in'");
    }
    expr.visit_children_with(self);
  }

  /// `let [` starts a declaration.
  fn visit_expr_stmt(&mut self, stmt: &ExprStmt) {
    self.repairs.variables |= starts_with_let(&stmt.expr, true);
    stmt.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    let is_function_scope = self.scopes.last().is_some_and(|scope| scope.is_function);
    let declaration = if is_function_scope {
      Declaration::Var
    } else if self.scopes.len() == 1 {
      Declaration::ModuleFunction
    } else if function.function.is_async || function.function.is_generator {
      Declaration::Lexical
    } else {
      Declaration::Function
    };
    self.declare(&function.ident, declaration);
    self.named_function(&function.ident, &function.function, self.context);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    let Some(id) = &function.ident else {
      return self.plain_function(&function.function, false);
    };
    // The name is only visible in the function.
    let context = Context {
      await_name: self.await_name(function.function.is_async),
      in_generator: function.function.is_generator,
      ..self.context
    };
    self.named_function(id, &function.function, context);
  }

  fn visit_for_in_stmt(&mut self, stmt: &ForInStmt) {
    if let ForHead::VarDecl(var) = &stmt.left
      && let Some(decl) = var.decls.iter().find(|decl| decl.init.is_some())
    {
      let feature = "An initial value in a for-in loop";
      if decl.name.is_ident() {
        self.sloppy(decl.init.span(), feature);
      } else {
        self.add(decl.init.span(), format!("{feature} is not allowed after a pattern"));
      }
    }
    self.repairs.variables |= head_starts_with_let(&stmt.left, true);
    self.with_scope(false, |this| {
      stmt.left.visit_with(this);
      stmt.right.visit_with(this);
      this.loop_body(&stmt.body);
    });
  }

  fn visit_for_of_stmt(&mut self, stmt: &ForOfStmt) {
    self.repairs.variables |= head_starts_with_let(&stmt.left, false);
    if stmt.is_await {
      self.awaits(stmt.span);
    }
    self.with_scope(false, |this| {
      stmt.left.visit_with(this);
      stmt.right.visit_with(this);
      this.loop_body(&stmt.body);
    });
  }

  fn visit_for_stmt(&mut self, stmt: &ForStmt) {
    if let Some(VarDeclOrExpr::Expr(init)) = &stmt.init {
      self.repairs.variables |= starts_with_let(init, true);
    }
    self.with_scope(false, |this| {
      stmt.init.visit_with(this);
      stmt.test.visit_with(this);
      stmt.update.visit_with(this);
      this.loop_body(&stmt.body);
    });
  }

  fn visit_getter_prop(&mut self, getter: &GetterProp) {
    getter.key.visit_with(self);
    self.plain_function(&getter.function, true);
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.check_name(&id.sym, id.span);
    match id.sym.as_str() {
      "arguments" if !self.context.has_arguments => self.add(id.span, "A field and a static block have no 'arguments'"),
      "await" => match self.context.await_name {
        // V8 does not allow this variable, although it is valid in a script.
        AwaitName::Allowed => self.repairs.static_awaits |= self.context.in_static_field,
        AwaitName::Reserved if self.is_module => self.reserved_name(id),
        AwaitName::Reserved => self.add(id.span, "The name 'await' is not allowed here"),
        AwaitName::TopLevel => self.await_names.push(id.clone()),
      },
      "yield" if self.context.in_generator => self.add(id.span, "The name 'yield' is not allowed here"),
      "implements" | "interface" | "let" | "package" | "private" | "protected" | "public" | "static" | "yield" => {
        self.sloppy(id.span, format!("The name '{}'", id.sym));
      }
      // Only an escape sequence can turn a keyword into a name.
      _ if id.is_reserved() => self.add(id.span, format!("The keyword '{}' cannot be a name", id.sym)),
      _ => {}
    }
  }

  fn visit_ident_name(&mut self, id: &IdentName) {
    self.check_name(&id.sym, id.span);
  }

  fn visit_if_stmt(&mut self, stmt: &IfStmt) {
    stmt.test.visit_with(self);
    for branch in std::iter::once(&stmt.cons).chain(&stmt.alt) {
      match &**branch {
        Stmt::Decl(Decl::Fn(function)) if !function.function.is_async && !function.function.is_generator => {
          self.sloppy(function.ident.span, "A function without a block around it");
        }
        branch => self.single_statement(branch),
      }
      // `if (a) function f() {}` has a block of its own.
      self.with_scope(false, |this| branch.visit_with(this));
    }
  }

  fn visit_import_decl(&mut self, import: &ImportDecl) {
    import.src.visit_with(self);
    self.attributes(import.with.as_deref());
    for specifier in &import.specifiers {
      if let ImportSpecifier::Named(ImportNamedSpecifier {
        imported: Some(name), ..
      }) = specifier
      {
        self.export_name(name);
      }
      let id = specifier.local();
      self.target(id);
      self.declare(id, Declaration::Lexical);
      id.visit_with(self);
    }
  }

  /// The parser recovers from a missing expression.
  fn visit_invalid(&mut self, invalid: &swc_ecma_ast::Invalid) {
    self.errors.push((invalid.span, Invalid::Expression));
  }

  /// A name in JSX can have hyphens.
  fn visit_jsx_attr_name(&mut self, _: &JSXAttrName) {}

  /// A string in JSX has no escape sequences.
  fn visit_jsx_attr_value(&mut self, value: &JSXAttrValue) {
    if !matches!(value, JSXAttrValue::Str(_)) {
      value.visit_children_with(self);
    }
  }

  fn visit_jsx_expr(&mut self, expr: &JSXExpr) {
    let is_literal = |expr: &Expr| match expr.unwrap_parens() {
      Expr::Unary(unary) => unary.arg.is_lit(),
      expr => expr.is_lit(),
    };
    if !(matches!(expr, JSXExpr::Expr(expr) if is_literal(expr))
      && self.visit_part(Part::JsxValues, |this| expr.visit_children_with(this)))
    {
      expr.visit_children_with(self);
    }
  }

  /// The name of an element is a string or was already checked.
  fn visit_jsx_element_name(&mut self, _: &JSXElementName) {}

  fn visit_labeled_stmt(&mut self, stmt: &LabeledStmt) {
    match &*stmt.body {
      Stmt::Decl(Decl::Fn(function)) if !function.function.is_async && !function.function.is_generator => {
        self.sloppy(function.ident.span, "A label of a function");
      }
      Stmt::Labeled(_) => {}
      body => self.single_statement(body),
    }
    let label = &stmt.label;
    if self.labels.iter().any(|(known, _)| *known == label.sym) {
      self.add(label.span, format!("Label '{}' has already been declared", label.sym));
    }
    let is_loop = matches!(
      unlabeled(&stmt.body),
      Stmt::DoWhile(_) | Stmt::For(_) | Stmt::ForIn(_) | Stmt::ForOf(_) | Stmt::While(_)
    );
    self.labels.push((label.sym.clone(), is_loop));
    label.visit_with(self);
    stmt.body.visit_with(self);
    self.labels.pop();
  }

  fn visit_meta_prop_expr(&mut self, expr: &MetaPropExpr) {
    if expr.kind == MetaPropKind::NewTarget && !self.context.has_new_target {
      let feature = "'new.target' outside of a function";
      self.errors.push((expr.span, Invalid::InModule(feature.into())));
    }
  }

  fn visit_method_prop(&mut self, method: &MethodProp) {
    method.key.visit_with(self);
    self.plain_function(&method.function, true);
  }

  /// Any word can be the name of an export.
  fn visit_named_export(&mut self, export: &NamedExport) {
    export.src.visit_with(self);
    self.attributes(export.with.as_deref());
    for specifier in &export.specifiers {
      match specifier {
        ExportSpecifier::Default(specifier) => self.check_name(&specifier.exported.sym, specifier.exported.span),
        ExportSpecifier::Named(ExportNamedSpecifier { orig, exported, .. }) => {
          if let ModuleExportName::Ident(id) = orig
            && export.src.is_none()
          {
            id.visit_with(self);
          }
          self.export_name(orig);
          exported.iter().for_each(|name| self.export_name(name));
        }
        ExportSpecifier::Namespace(specifier) => self.export_name(&specifier.name),
      }
    }
  }

  fn visit_new_expr(&mut self, new: &NewExpr) {
    if let Some(import) = constructed_import(new, self.text) {
      self.add(import, "'new' cannot be used with import()");
    }
    new.visit_children_with(self);
  }

  fn visit_number(&mut self, number: &Number) {
    if let Some(raw) = &number.raw
      && raw.len() > 1
      && raw.starts_with('0')
      && raw[1..].starts_with(|c: char| c.is_ascii_digit())
    {
      self.sloppy(number.span, "A number with a leading zero");
    }
  }

  fn visit_object_lit(&mut self, object: &ObjectLit) {
    let mut has_prototype = false;
    for prop in &object.props {
      let PropOrSpread::Prop(prop) = prop else { continue };
      match &**prop {
        Prop::Assign(assign) => self.add(
          assign.span,
          "A shorthand property can only have a default value in a destructuring pattern",
        ),
        Prop::KeyValue(pair) if is_prototype(&pair.key) && std::mem::replace(&mut has_prototype, true) => {
          self.add(pair.key.span(), "An object literal can only have one '__proto__' field");
        }
        _ => {}
      }
    }
    object.visit_children_with(self);
  }

  fn visit_pat(&mut self, pat: &Pat) {
    if let Pat::Expr(expr) = pat {
      self.target_expr(expr);
    }
    pat.visit_children_with(self);
  }

  fn visit_private_method(&mut self, method: &PrivateMethod) {
    self.plain_function(&method.function, true);
  }

  fn visit_private_name(&mut self, name: &PrivateName) {
    self.check_name(&name.name, name.span);
    if !self.privates.iter().any(|names| names.contains(&name.name)) {
      self.add(
        name.span,
        format!("Private name '#{}' must be declared in an enclosing class", name.name),
      );
    }
  }

  fn visit_private_prop(&mut self, prop: &PrivateProp) {
    prop.decorators.visit_with(self);
    self.initializer(&prop.value, prop.is_static);
  }

  fn visit_return_stmt(&mut self, stmt: &ReturnStmt) {
    if !self.context.can_return {
      let feature = "A 'return' statement outside of a function";
      if self.context.has_new_target {
        self.add(stmt.span, "A static block has no 'return' statement");
      } else {
        self.errors.push((stmt.span, Invalid::InModule(feature.into())));
      }
    }
    stmt.visit_children_with(self);
  }

  fn visit_setter_prop(&mut self, setter: &SetterProp) {
    setter.key.visit_with(self);
    self.plain_function(&setter.function, true);
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    let context = Context {
      await_name: AwaitName::Reserved,
      can_return: false,
      has_arguments: false,
      super_member: true,
      ..self.function_context(false, false, self.context.strictness)
    };
    self.function(context, vec![], true, &block.body.stmts);
  }

  fn visit_str(&mut self, value: &Str) {
    let Some(raw) = &value.raw else { return };
    if has_legacy_escape(raw) {
      self.sloppy(value.span, "An octal escape sequence, \\8 or \\9");
    }
    if has_invalid_escape(raw) {
      self.add(value.span, INVALID_ESCAPE);
    }
  }

  fn visit_super_prop_expr(&mut self, member: &SuperPropExpr) {
    if !self.context.super_member {
      self.add(member.obj.span, "'super' is only possible in a method");
    }
    member.visit_children_with(self);
  }

  fn visit_switch_stmt(&mut self, stmt: &SwitchStmt) {
    stmt.discriminant.visit_with(self);
    for case in &stmt.cases {
      if let Some(using) = case.cons.iter().find_map(|stmt| stmt.as_decl()?.as_using()) {
        self.add(using.span, "A 'using' declaration needs a block here");
      }
    }
    let context = Context {
      can_break: true,
      ..self.context
    };
    self.with_context(context, |this| {
      this.with_scope(false, |this| stmt.cases.visit_with(this))
    });
  }

  fn visit_tpl(&mut self, template: &Tpl) {
    // Only a tag can receive an invalid escape sequence.
    if let Some(quasi) = template.quasis.iter().find(|quasi| has_legacy_escape(&quasi.raw)) {
      self.add(
        quasi.span,
        "A template cannot have an octal escape sequence, \\8 or \\9",
      );
    }
    if let Some(quasi) = template.quasis.iter().find(|quasi| has_invalid_escape(&quasi.raw)) {
      self.add(quasi.span, INVALID_ESCAPE);
    }
    template.visit_children_with(self);
  }

  fn visit_tagged_tpl(&mut self, template: &TaggedTpl) {
    template.tag.visit_with(self);
    template.tpl.exprs.visit_with(self);
  }

  fn visit_unary_expr(&mut self, unary: &UnaryExpr) {
    if unary.op == UnaryOp::Delete {
      let arg = unary.arg.unwrap_parens();
      let member = match arg {
        Expr::Member(member) => Some(member),
        Expr::OptChain(chain) => chain.base.as_member(),
        _ => None,
      };
      if arg.is_ident() {
        self.sloppy(unary.span, "Deleting a variable");
      } else if member.is_some_and(|member| member.prop.is_private_name()) {
        self.add(unary.span, "A private member cannot be deleted");
      }
    }
    unary.visit_children_with(self);
  }

  fn visit_update_expr(&mut self, update: &UpdateExpr) {
    self.target_expr(&update.arg);
    update.visit_children_with(self);
  }

  fn visit_using_decl(&mut self, using: &UsingDecl) {
    if using.is_await {
      self.awaits(using.span);
    }
    for decl in &using.decls {
      self.declare_lexical(&decl.name);
    }
    using.visit_children_with(self);
  }

  fn visit_var_decl(&mut self, var: &VarDecl) {
    for decl in &var.decls {
      if var.kind == VarDeclKind::Var {
        self.declare_pat(&decl.name, Declaration::Var);
      } else {
        self.declare_lexical(&decl.name);
      }
    }
    var.visit_children_with(self);
  }

  fn visit_while_stmt(&mut self, stmt: &WhileStmt) {
    stmt.test.visit_with(self);
    self.loop_body(&stmt.body);
  }

  fn visit_with_stmt(&mut self, stmt: &WithStmt) {
    self.sloppy(stmt.span, "A 'with' statement");
    self.single_statement(&stmt.body);
    stmt.visit_children_with(self);
  }

  fn visit_yield_expr(&mut self, expr: &YieldExpr) {
    if !self.context.can_yield {
      self.add(expr.span, "'yield' is not possible here");
    }
    expr.visit_children_with(self);
  }
}

/// Whether ES allows a decorator: `@a.b.c`, `@a.b.c(x)` or `@(x)`. The parser drops the parentheses.
pub(super) fn is_es_decorator(decorator: &Decorator, text: &str) -> bool {
  let Some(rest) = text.get(span_to_range(decorator.span).start + "@".len()..) else {
    return true;
  };
  let mut expr = &*decorator.expr;
  let call = expr.as_call().filter(|call| call.span.hi == decorator.span.hi);
  if call.is_none() && decorator.span.is_dummy() {
    return true;
  }
  if !decorator.span.is_dummy() && rest[skip_space(rest, 0)..].starts_with('(') {
    return call.is_none();
  }
  if let Some(callee) = call.and_then(|call| call.callee.as_expr()) {
    expr = callee;
  }
  while let Expr::Member(MemberExpr {
    obj,
    prop: MemberProp::Ident(_) | MemberProp::PrivateName(_),
    ..
  }) = expr
  {
    expr = obj;
  }
  expr.is_ident()
}

/// The statement after all of its labels.
fn unlabeled(mut stmt: &Stmt) -> &Stmt {
  while let Stmt::Labeled(labeled) = stmt {
    stmt = &labeled.body;
  }
  stmt
}

/// Whether a key such as `__proto__: value` sets the prototype.
pub(super) fn is_prototype(key: &PropName) -> bool {
  match key {
    PropName::Ident(id) => id.sym == "__proto__",
    PropName::Str(value) => value.value == "__proto__",
    _ => false,
  }
}
