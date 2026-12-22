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

//! Checks that the final program is valid JavaScript, where neither the
//! parser nor the transforms do.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::{Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::parse::ParsedSourceInner;
use crate::type_only::HoistedVars;

/// Fails if the program has syntax that no JavaScript engine accepts. `needs_module` tells that a script got an import, so that the stricter rules of modules apply to all of its code.
pub(super) fn check(
  program: &Program,
  source: &ParsedSourceInner,
  needs_module: bool,
) -> Result<(), ParseDiagnosticsError> {
  let mut syntax = InvalidSyntax(vec![]);
  program.visit_with(&mut syntax);
  let mut errors = syntax.0;
  if let Some((span, DiagnosticKind::Syntax(SyntaxError::TS1109))) = errors.first() {
    // The parser reported why it recovered.
    let start = span_to_range(*span).start;
    let mut known: Vec<_> = source
      .diagnostics
      .iter()
      .filter(|known| known.range().start >= start)
      .collect();
    known.sort_by_key(|known| known.range().start);
    if let Some(known) = known.first() {
      return Err(ParseDiagnosticsError(vec![(*known).clone()]));
    }
  }
  if needs_module && has_module_declaration(program) {
    let mut syntax = ScriptSyntax::default();
    syntax.top_level(program);
    program.visit_with(&mut syntax);
    let errors_of_scripts = syntax.errors.into_iter();
    errors.extend(errors_of_scripts.map(|(span, feature)| (span, DiagnosticKind::ScriptOnly(feature))));
  }
  let first = errors.into_iter().min_by_key(|(span, _)| span.lo);
  first.map_or(Ok(()), |(span, kind)| {
    let error = ParseDiagnostic::new(kind, span_to_range(span), &source.specifier, &source.text);
    let error = if span.is_dummy() {
      error.without_location()
    } else {
      error
    };
    Err(ParseDiagnosticsError(vec![error]))
  })
}

fn has_module_declaration(program: &Program) -> bool {
  matches!(program, Program::Module(module) if module.body.iter().any(ModuleItem::is_module_decl))
}

struct InvalidSyntax(Vec<(Span, DiagnosticKind)>);

impl Visit for InvalidSyntax {
  noop_visit_type!();

  fn visit_call_expr(&mut self, call: &CallExpr) {
    if call.callee.is_import()
      && let Some(arg) = call.args.iter().find(|arg| arg.spread.is_some())
    {
      self.0.push((
        arg.span(),
        DiagnosticKind::InvalidLiteral("An argument of import() cannot be a spread element"),
      ));
    }
    call.visit_children_with(self);
  }

  /// The parser recovers from a missing expression, e.g. in `!()`.
  fn visit_invalid(&mut self, invalid: &Invalid) {
    self.0.push((invalid.span, DiagnosticKind::Syntax(SyntaxError::TS1109)));
  }
}

/// Finds what only scripts allow. The code of classes is strict anyway.
#[derive(Default)]
struct ScriptSyntax {
  errors: Vec<(Span, String)>,
  in_function: bool,
}

impl ScriptSyntax {
  fn add(&mut self, span: Span, feature: impl Into<String>) {
    self.errors.push((span, feature.into()));
  }

  /// A declared or assigned name.
  fn target(&mut self, id: &Ident) {
    if matches!(id.sym.as_str(), "arguments" | "eval") {
      self.add(id.span, format!("Another value for '{}'", id.sym));
    }
  }

  /// A function in a block is a lexical declaration.
  fn block<'a>(&mut self, stmts: impl Iterator<Item = &'a Stmt>) {
    let mut names = HashSet::new();
    for stmt in stmts {
      if let Stmt::Decl(Decl::Fn(function)) = stmt
        && !names.insert(&function.ident.sym)
      {
        self.redeclare(&function.ident);
      }
    }
  }

  fn redeclare(&mut self, id: &Ident) {
    self.add(id.span, format!("Another declaration of '{}'", id.sym));
  }

  /// A function of a module shares its name with no other function or `var`.
  fn top_level(&mut self, program: &Program) {
    let Program::Module(module) = program else { return };
    let mut vars = HoistedVars(vec![]);
    module.visit_with(&mut vars);
    let vars: HashSet<Atom> = vars.0.into_iter().map(|id| id.sym).collect();
    let stmts = || module.body.iter().filter_map(ModuleItem::as_stmt);
    self.block(stmts());
    for stmt in stmts() {
      if let Stmt::Decl(Decl::Fn(function)) = stmt
        && vars.contains(&function.ident.sym)
      {
        self.redeclare(&function.ident);
      }
    }
  }

  /// The first name of an expression such as `await (x)` or `await [x]`. A script calls the function `await` or reads its member. The same text at the top level of a module awaits, which was probably the idea.
  fn is_top_level_await(&self, expr: &Expr) -> bool {
    let first = match expr {
      Expr::Bin(BinExpr {
        op: BinaryOp::Add | BinaryOp::Sub,
        left,
        ..
      }) => left,
      Expr::Call(CallExpr {
        callee: Callee::Expr(callee),
        args,
        ..
      }) if !args.is_empty() && args.iter().all(|arg| arg.spread.is_none()) => callee,
      Expr::Member(MemberExpr {
        obj,
        prop: MemberProp::Computed(_),
        ..
      }) => obj,
      Expr::TaggedTpl(template) => &template.tag,
      _ => return false,
    };
    !self.in_function && matches!(&**first, Expr::Ident(id) if id.sym == "await")
  }

  fn in_function(&mut self, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_function, true);
    visit(self);
    self.in_function = parent;
  }

  fn params(&mut self, params: Vec<Ident>) {
    let mut names = HashSet::new();
    for id in params {
      if !names.insert(id.sym.clone()) {
        self.add(id.span, format!("Another parameter '{}'", id.sym));
      }
    }
  }
}

impl Visit for ScriptSyntax {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.params(find_pat_ids(&arrow.params));
    self.in_function(|this| arrow.visit_children_with(this));
  }

  fn visit_assign_pat_prop(&mut self, prop: &AssignPatProp) {
    self.target(&prop.key);
    prop.visit_children_with(self);
  }

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.target(id);
    id.visit_children_with(self);
  }

  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.block(block.stmts.iter());
    block.visit_children_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    self.in_function(|this| class.visit_children_with(this));
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.target(&class.ident);
    class.visit_children_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    class.ident.iter().for_each(|id| self.target(id));
    class.visit_children_with(self);
  }

  fn visit_expr(&mut self, expr: &Expr) {
    if !self.is_top_level_await(expr) {
      return expr.visit_children_with(self);
    }
    match expr {
      Expr::Bin(bin) => bin.right.visit_with(self),
      Expr::Call(call) => call.args.visit_with(self),
      Expr::Member(member) => member.prop.visit_with(self),
      Expr::TaggedTpl(template) => template.tpl.visit_with(self),
      _ => {}
    }
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    self.target(&function.ident);
    function.visit_children_with(self);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    function.ident.iter().for_each(|id| self.target(id));
    function.visit_children_with(self);
  }

  fn visit_for_in_stmt(&mut self, stmt: &ForInStmt) {
    if let ForHead::VarDecl(var) = &stmt.left
      && let Some(init) = var.decls.iter().find_map(|decl| decl.init.as_ref())
    {
      self.add(init.span(), "An initial value in a for-in loop");
    }
    stmt.visit_children_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    self.params(
      function
        .params
        .iter()
        .flat_map(|param| find_pat_ids(&param.pat))
        .collect(),
    );
    self.in_function(|this| function.visit_children_with(this));
  }

  fn visit_ident(&mut self, id: &Ident) {
    if matches!(
      id.sym.as_str(),
      "await"
        | "implements"
        | "interface"
        | "let"
        | "package"
        | "private"
        | "protected"
        | "public"
        | "static"
        | "yield"
    ) {
      self.add(id.span, format!("The name '{}'", id.sym));
    }
  }

  fn visit_labeled_stmt(&mut self, stmt: &LabeledStmt) {
    if let Stmt::Decl(Decl::Fn(function)) = &*stmt.body {
      self.add(function.ident.span, "A label of a function");
    }
    stmt.visit_children_with(self);
  }

  fn visit_pat(&mut self, pat: &Pat) {
    if let Pat::Expr(expr) = pat
      && let Expr::Ident(id) = expr.unwrap_parens()
    {
      self.target(id);
    }
    pat.visit_children_with(self);
  }

  fn visit_str(&mut self, value: &Str) {
    let Some(raw) = &value.raw else { return };
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
      // The parser reports octal escapes itself.
      if c == '\\' && matches!(chars.next(), Some('8' | '9')) {
        self.add(value.span, "The escape sequence \\8 or \\9");
        return;
      }
    }
  }

  fn visit_switch_stmt(&mut self, stmt: &SwitchStmt) {
    self.block(stmt.cases.iter().flat_map(|case| &case.cons));
    stmt.visit_children_with(self);
  }

  fn visit_unary_expr(&mut self, unary: &UnaryExpr) {
    if unary.op == UnaryOp::Delete && unary.arg.unwrap_parens().is_ident() {
      self.add(unary.span, "Deleting a variable");
    }
    unary.visit_children_with(self);
  }

  fn visit_update_expr(&mut self, update: &UpdateExpr) {
    if let Expr::Ident(id) = update.arg.unwrap_parens() {
      self.target(id);
    }
    update.visit_children_with(self);
  }

  fn visit_with_stmt(&mut self, stmt: &WithStmt) {
    self.add(stmt.span, "A 'with' statement");
    stmt.visit_children_with(self);
  }
}
