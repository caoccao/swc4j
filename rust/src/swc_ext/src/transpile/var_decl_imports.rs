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

use std::collections::{HashMap, HashSet};
use std::mem;

use swc_atoms::{Atom, Wtf8Atom};
use swc_common::comments::{Comment, Comments, SingleThreadedComments};
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, is_maybe_branch_directive};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_type};

use super::cjs::EmptiedDeclarations;
use crate::type_only::{entity_root, refers_to_type_only, resolve_names};

/// Removes the local exports of a module, so that its code runs as a script.
/// Only the top-level items change:
///
/// - `export { x }` is removed.
/// - `export const x = 1` and named default declarations keep the declaration.
/// - `export default expression` keeps the expression, unless it is a name that
///   is only a type, such as an interface, which TypeScript removes.
/// - `export default class {}` keeps the class as an expression, because
///   evaluating it may have effects, such as static blocks. It becomes
///   `({ default: class {} })`, so that its name is still `default`.
/// - Other anonymous default declarations are removed.
///
/// Re-exports from other modules are left to `ImportsToVarDecls`, which loads
/// them in order with the imports. A string that becomes the first statement
/// after the directives is wrapped in parentheses, so that it does not become a
/// directive.
pub(crate) struct StripExports<'a>(pub &'a SingleThreadedComments);

impl VisitMut for StripExports<'_> {
  fn visit_mut_module(&mut self, module: &mut Module) {
    module.body = mem::take(&mut module.body)
      .into_iter()
      .filter_map(|item| match item {
        ModuleItem::ModuleDecl(declaration) => {
          let span = declaration.span();
          let item = strip_export(declaration)?;
          // Leading comments can include a banner from an erased import.
          // Keep them on the declaration when its export keyword disappears.
          let target = item.span();
          if !target.is_dummy() && span.lo != target.lo {
            self.0.move_leading(span.lo, target.lo);
          }
          Some(item)
        }
        item => Some(item),
      })
      .collect();
  }
}

/// The number of directives, such as `"use client"`, at the start of a module.
pub(crate) fn count_directives(body: &[ModuleItem]) -> usize {
  body
    .iter()
    .take_while(|item| item.as_stmt().is_some_and(is_maybe_branch_directive))
    .count()
}

/// Wraps a string statement right after the directives in parentheses, so that
/// it does not become a directive after the items before it were removed.
pub(crate) fn guard_directive(first: Option<&mut Stmt>) {
  if let Some(Stmt::Expr(statement)) = first
    && let Expr::Lit(Lit::Str(_)) = &*statement.expr
  {
    let expr = statement.expr.take();
    *statement.expr = Expr::Paren(ParenExpr {
      span: expr.span(),
      expr,
    });
  }
}

fn strip_export(declaration: ModuleDecl) -> Option<ModuleItem> {
  let statement = match declaration {
    ModuleDecl::ExportNamed(NamedExport { src: None, .. }) => return None,
    ModuleDecl::ExportDefaultExpr(ExportDefaultExpr { span, expr }) => match *expr {
      // `export default (class {})` names the class `default` as well.
      expr if matches!(expr.unwrap_parens(), Expr::Class(ClassExpr { ident: None, .. })) => {
        default_class_statement(expr, span)
      }
      expr => expression_statement(Box::new(expr), span),
    },
    ModuleDecl::ExportDecl(export) => Stmt::Decl(export.decl),
    ModuleDecl::ExportDefaultDecl(export) => match export.decl {
      DefaultDecl::Fn(FnExpr {
        ident: Some(ident),
        function,
      }) => Stmt::Decl(Decl::Fn(FnDecl {
        ident,
        declare: false,
        function,
      })),
      DefaultDecl::Class(ClassExpr {
        ident: Some(ident),
        class,
      }) => Stmt::Decl(Decl::Class(ClassDecl {
        ident,
        declare: false,
        class,
      })),
      DefaultDecl::Class(class) => default_class_statement(Expr::Class(class), export.span),
      DefaultDecl::Fn(_) | DefaultDecl::TsInterfaceDecl(_) => return None,
    },
    declaration => return Some(ModuleItem::ModuleDecl(declaration)),
  };
  Some(ModuleItem::Stmt(statement))
}

/// `({ default: class {} });`, where the anonymous class is named `default`
/// before its static blocks and fields run, as it is in the export.
fn default_class_statement(class: Expr, span: Span) -> Stmt {
  let object = Expr::Object(ObjectLit {
    span,
    props: vec![PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
      key: PropName::Ident(IdentName::new("default".into(), DUMMY_SP)),
      value: Box::new(class),
    })))],
  });
  expression_statement(Box::new(object), span)
}

/// Turns the imports and re-exports of a module into `await import()`, so
/// that the code runs as a script. Only the top-level items change:
///
/// - Side-effect and star loads await the module once. Named imports and
///   re-exports validate each requested runtime name on that namespace.
/// - Namespace bindings keep the whole namespace. Named and default bindings
///   destructure the validated namespace, including when both forms occur.
/// - `import defer * as ns from "m"` becomes `const ns = await import.defer("m")`,
///   and `import source s from "m"` becomes `const s = await import.source("m")`.
/// - `import type`, `export type` and the specifiers of types, such as `type T`
///   in `import { type T, a } from "m"`, are removed.
/// - Unless `verbatim_module_syntax` is set, a specifier that the code uses
///   only in types, e.g. `Foo` in `let x: Foo`, is removed too, as the
///   TypeScript transform removes it. A specifier that the code does not use
///   at all is kept, so that a REPL can use it later. Preserved phase imports keep their required binding.
/// - An import or re-export with only specifiers of types is removed as well,
///   unless `emptied` keeps it, which keeps `await import("m")` as the
///   TypeScript transform keeps it.
///
/// A module loads its imports before it runs, so the loads go before the other
/// statements, after the directives, in their order. The variables hold the
/// values at the time of loading, not live bindings. A string that becomes the
/// first statement after the directives is wrapped in parentheses, so that it
/// does not become a directive.
pub(crate) struct ImportsToVarDecls<'a> {
  pub comments: Option<(&'a SingleThreadedComments, &'a mut Vec<Comment>)>,
  pub emptied: EmptiedDeclarations,
  pub error: &'a Expr,
  pub type_uses: HashSet<Id>,
  pub directives: usize,
}

impl VisitMut for ImportsToVarDecls<'_> {
  fn visit_mut_module(&mut self, module: &mut Module) {
    let directives = self.directives.min(module.body.len());
    // An explicit type import disappears here, before SWC can use it
    // to recognize an erased default export.
    let (types, _) = resolve_names(&module.body);
    if let Some((comments, pending)) = self.comments.take() {
      self.move_import_comments(module, comments, pending);
    }
    let mut loads = vec![];
    let mut body = Vec::with_capacity(module.body.len());
    for item in mem::take(&mut module.body) {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => loads.extend(self.import_to_statement(import)),
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(alias)) => {
          // Liveness has already been decided for the REPL. Keep the initializer at its original position.
          if let TsModuleRef::TsEntityName(name) = alias.module_ref {
            let init = super::cjs::entity_name_to_expr(name);
            body.push(const_declaration(vec![declarator(alias.id.into(), Box::new(init))], alias.span).into());
          } else {
            body.push(ModuleDecl::TsImportEquals(alias).into());
          }
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportAll(export)) => {
          if !export.type_only {
            loads.push(expression_statement(
              await_import(*export.src, export.with, ImportPhase::Evaluation, export.span),
              export.span,
            ));
          }
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(NamedExport {
          span,
          src: Some(src),
          specifiers,
          type_only,
          with,
        })) => {
          let is_type_only =
            |specifier: &ExportSpecifier| matches!(specifier, ExportSpecifier::Named(named) if named.is_type_only);
          if !type_only && (!is_emptied(&specifiers, is_type_only) || self.emptied.keep_exports) {
            let names = specifiers.iter().filter_map(|specifier| match specifier {
              ExportSpecifier::Named(named) if !named.is_type_only => {
                Some((named.orig.atom().into_owned(), named.span))
              }
              ExportSpecifier::Default(default) => Some(("default".into(), default.exported.span)),
              _ => None,
            });
            let value = await_import(*src, with, ImportPhase::Evaluation, span);
            loads.push(expression_statement(
              check_exports(value, names, self.error, span),
              span,
            ));
          }
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(export)) if refers_to_type_only(&export.expr, &types) => {}
        item => body.push(item),
      }
    }
    body.splice(directives..directives, loads.into_iter().map(ModuleItem::Stmt));
    module.body = body;
  }
}

impl ImportsToVarDecls<'_> {
  fn import_to_statement(&self, mut import: ImportDecl) -> Option<Stmt> {
    if self.remove_import(&import) {
      return None;
    }
    if import.phase == ImportPhase::Evaluation || !self.emptied.keep_imports {
      import.specifiers.retain(|specifier| !self.remove_specifier(specifier));
    }
    Some(import_to_statement(import, self.error))
  }

  /// Keep detached comments until TypeScript has removed declarations such as inlined const enums.
  fn move_import_comments(&self, module: &Module, comments: &SingleThreadedComments, pending: &mut Vec<Comment>) {
    let mut positions = {
      let (leading, trailing) = comments.borrow_all();
      leading.keys().chain(trailing.keys()).copied().collect::<Vec<_>>()
    };
    if positions.is_empty() {
      return;
    }
    positions.sort_unstable();
    positions.dedup();
    for item in &module.body {
      let span = item.span();
      if span.is_dummy() {
        continue;
      }
      let (src, remove, import) = match item {
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => {
          (import.src.span, self.remove_import(import), Some(import))
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) => {
          let Some(src) = &export.src else { continue };
          (
            src.span,
            export.type_only || (!self.emptied.keep_exports && crate::type_only::re_exports_only_types(export)),
            None,
          )
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportAll(export)) => (export.src.span, export.type_only, None),
        _ => continue,
      };
      let start = positions.partition_point(|pos| *pos < span.lo);
      if positions.get(start).is_none_or(|pos| *pos > span.hi) {
        continue;
      }
      // A plugin can reorder specifiers. Walk their source ranges and the sorted comment positions together.
      let mut ranges: Vec<_> = import
        .into_iter()
        .flat_map(|i| &i.specifiers)
        .filter(|s| !remove && !self.remove_specifier(s))
        .map(|s| (s.span(), s.local().span.lo))
        .collect();
      ranges.sort_by_key(|(span, _)| span.lo);
      let mut ranges = ranges.into_iter().peekable();
      let mut leading = Vec::new();
      for &pos in positions[start..].iter().take_while(|pos| **pos <= span.hi) {
        if !remove && (pos == span.lo || pos == span.hi || pos >= src.lo) {
          continue;
        }
        let mut attached = comments.take_leading(pos).unwrap_or_default();
        attached.extend(comments.take_trailing(pos).unwrap_or_default());
        while ranges.peek().is_some_and(|(span, _)| span.hi < pos) {
          ranges.next();
        }
        if remove {
          pending.extend(attached);
        } else if let Some(&(range, local)) = ranges.peek()
          && range.lo <= pos
        {
          comments.add_leading_comments(local, attached);
        } else {
          leading.extend(attached);
        }
      }
      attach_leading(comments, span, leading);
    }
  }

  fn remove_import(&self, import: &ImportDecl) -> bool {
    import.type_only || (!self.emptied.keep_imports && is_emptied(&import.specifiers, |s| self.remove_specifier(s)))
  }

  fn remove_specifier(&self, specifier: &ImportSpecifier) -> bool {
    matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only)
      || self.type_uses.contains(&specifier.local().to_id())
  }
}

fn attach_leading(comments: &SingleThreadedComments, span: Span, mut leading: Vec<Comment>) {
  if !leading.is_empty() {
    leading.extend(comments.take_leading(span.lo).unwrap_or_default());
    leading.sort_by_key(|c| c.span.lo);
    comments.add_leading_comments(span.lo, leading);
  }
}

/// Record the original declaration ranges before filtering assignments and stripping types. Leave comments attached until we know which declarations survived.
pub(crate) fn declaration_spans(module: &Module, comments: &SingleThreadedComments) -> Vec<Span> {
  let (leading, trailing) = comments.borrow_all();
  if leading.is_empty() && trailing.is_empty() {
    return vec![];
  }
  module
    .body
    .iter()
    .filter_map(|item| match item {
      ModuleItem::ModuleDecl(decl) if !decl.span().is_dummy() => Some(decl.span()),
      _ => None,
    })
    .collect()
}

pub(crate) fn restore_comments(
  program: &Program,
  comments: &SingleThreadedComments,
  declarations: Vec<Span>,
  mut pending: Vec<Comment>,
) {
  if declarations.is_empty() && pending.is_empty() {
    return;
  }
  // Generated loads precede other statements, so recover the source order.
  let mut spans: Vec<_> = match program {
    Program::Module(module) => module.body.iter().map(Spanned::span).collect(),
    Program::Script(script) => script.body.iter().map(Spanned::span).collect(),
  };
  spans.retain(|span| !span.is_dummy());
  spans.sort_by_key(|s| s.lo);
  let surviving: HashSet<_> = spans.iter().map(|s| s.lo).collect();
  let mut erased: Vec<_> = declarations
    .into_iter()
    .filter(|s| !surviving.contains(&s.lo))
    .collect();
  if !erased.is_empty() {
    erased.sort_by_key(|s| s.lo);
    let (mut leading, mut trailing) = comments.borrow_all_mut();
    for map in [&mut leading, &mut trailing] {
      map.retain(|&pos, list| {
        let i = erased.partition_point(|span| span.lo <= pos);
        let j = spans.partition_point(|span| span.lo <= pos);
        if i > 0 && pos <= erased[i - 1].hi && (j == 0 || pos > spans[j - 1].hi) {
          pending.append(list);
          false
        } else {
          true
        }
      });
    }
  }
  if pending.is_empty() {
    return;
  }
  pending.sort_by_key(|c| c.span.lo);
  let mut pending = pending.into_iter().peekable();
  for &span in &spans {
    let mut leading = vec![];
    while pending.peek().is_some_and(|c| c.span.lo < span.lo) {
      leading.push(pending.next().unwrap());
    }
    attach_leading(comments, span, leading);
  }
  if pending.peek().is_some() {
    comments.add_trailing_comments(spans.last().unwrap_or(&program.span()).hi, pending.collect());
  }
}

/// Choose a host reference that cannot rename a user binding in any scope.
pub(crate) fn syntax_error(names: &HashSet<Atom>, unresolved: SyntaxContext) -> Expr {
  let bound = |name: &str| names.contains(&Atom::from(name));
  let host = |name: &str| Expr::Ident(Ident::new(name.into(), DUMMY_SP, unresolved));
  if !bound("SyntaxError") {
    return host("SyntaxError");
  }
  let global = if !bound("globalThis") {
    host("globalThis")
  } else if bound("self") || bound("global") {
    // No portable global name is available. Obtain the intrinsic SyntaxError only on the missing-export path, without evaluating source or accessing a shadowed binding.
    return intrinsic_syntax_error();
  } else {
    // When both standard names are local, use the browser/worker or Node host object.
    Expr::Cond(CondExpr {
      span: DUMMY_SP,
      test: Box::new(
        Expr::Unary(UnaryExpr {
          span: DUMMY_SP,
          op: UnaryOp::TypeOf,
          arg: Box::new(host("self")),
        })
        .make_bin(BinaryOp::EqEqEq, Str::from("undefined")),
      ),
      cons: Box::new(host("global")),
      alt: Box::new(host("self")),
    })
  };
  global.make_member("SyntaxError".into()).into()
}

fn intrinsic_syntax_error() -> Expr {
  // Constructing a RegExp from an unterminated character class throws a native SyntaxError in the current realm.
  let error = Ident::new_private("error".into(), DUMMY_SP);
  let invalid = Regex {
    span: DUMMY_SP,
    exp: ".".into(),
    flags: Default::default(),
  }
  .make_member("constructor".into())
  .as_call(DUMMY_SP, vec![Str::from("[").as_arg()]);
  let attempt = TryStmt {
    block: BlockStmt {
      stmts: vec![expression_statement(Box::new(invalid), DUMMY_SP)],
      ..Default::default()
    },
    handler: Some(CatchClause {
      span: DUMMY_SP,
      param: Some(error.clone().into()),
      body: BlockStmt {
        stmts: vec![Stmt::Return(error.make_member("constructor".into()).into_return_stmt())],
        ..Default::default()
      },
    }),
    ..Default::default()
  };
  ArrowExpr {
    body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody {
      span: DUMMY_SP,
      stmts: vec![attempt.into()],
    })),
    ..Default::default()
  }
  .as_call(DUMMY_SP, vec![])
  .wrap_with_paren()
}

/// Remove type references and, outside the REPL, unused assignments before
/// selecting the module kind. Only a live alias keeps its target alive.
pub(crate) fn imports_to_remove(
  body: &[ModuleItem],
  jsx_roots: &[Atom],
  types: &HashSet<Atom>,
  repl: bool,
) -> HashSet<Id> {
  let mut all_uses = Uses::default();
  let mut values = ValueUses::default();
  for item in body {
    match item {
      ModuleItem::ModuleDecl(ModuleDecl::Import(_)) => continue,
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
        if !repl {
          all_uses.0.insert(import.id.to_id());
        }
        if let TsModuleRef::TsEntityName(name) = &import.module_ref {
          let root = entity_root(name).to_id();
          all_uses.0.insert(root.clone());
          if !import.is_type_only && !types.contains(&import.id.sym) {
            values.aliases.insert(import.id.to_id(), root);
          }
        }
        if import.is_export && !import.is_type_only {
          values.ids.insert(import.id.to_id());
        }
      }
      _ => {
        item.visit_with(&mut all_uses);
        item.visit_with(&mut values);
      }
    }
  }
  // An unused alias kept as a REPL binding needs its initializer, whereas
  // a type-only chain must not pull in the module at its root.
  let is_factory = |id: &Id| {
    (values.has_jsx && jsx_roots.first() == Some(&id.0)) || (values.has_fragment && jsx_roots.get(1) == Some(&id.0))
  };
  let mut live: Vec<_> = values
    .aliases
    .keys()
    .filter(|id| !all_uses.0.contains(*id) || values.ids.contains(*id) || is_factory(id))
    .cloned()
    .collect();
  while let Some(alias) = live.pop() {
    if let Some(root) = values.aliases.remove(&alias)
      && values.ids.insert(root.clone())
    {
      live.push(root);
    }
  }
  all_uses.0.retain(|id| !values.ids.contains(id) && !is_factory(id));
  all_uses.0
}

/// The names in the code, including in types.
#[derive(Default)]
struct Uses(HashSet<Id>);

impl Visit for Uses {
  fn visit_ident(&mut self, ident: &Ident) {
    self.0.insert(ident.to_id());
  }
}

fn erased_member(member: &ClassMember) -> bool {
  match member {
    ClassMember::ClassProp(prop) => prop.declare || prop.is_abstract,
    ClassMember::Method(method) => method.is_abstract || method.function.body.is_none(),
    ClassMember::AutoAccessor(accessor) => accessor.is_abstract,
    _ => false,
  }
}

/// Let SWC see the same runtime keys when it decides which ES imports to keep.
pub(crate) struct RemoveErasedMembers;

impl VisitMut for RemoveErasedMembers {
  fn visit_mut_class(&mut self, class: &mut Class) {
    class.body.retain(|member| !erased_member(member));
    class.visit_mut_children_with(self);
  }
}

/// Runtime references after excluding ambient declarations and type exports.
#[derive(Default)]
struct ValueUses {
  aliases: HashMap<Id, Id>,
  ids: HashSet<Id>,
  has_jsx: bool,
  has_fragment: bool,
}

impl Visit for ValueUses {
  noop_visit_type!();

  fn visit_ident(&mut self, ident: &Ident) {
    self.ids.insert(ident.to_id());
  }

  fn visit_jsx_element(&mut self, element: &JSXElement) {
    self.has_jsx = true;
    element.visit_children_with(self);
  }

  fn visit_jsx_fragment(&mut self, fragment: &JSXFragment) {
    self.has_jsx = true;
    self.has_fragment = true;
    fragment.visit_children_with(self);
  }

  fn visit_decl(&mut self, decl: &Decl) {
    if !crate::type_only::is_type_only_decl(decl) {
      decl.visit_children_with(self);
    }
  }

  fn visit_class_member(&mut self, member: &ClassMember) {
    if !erased_member(member) {
      member.visit_children_with(self);
    }
  }

  fn visit_named_export(&mut self, export: &NamedExport) {
    if !export.type_only && export.src.is_none() {
      for specifier in &export.specifiers {
        if let ExportSpecifier::Named(named) = specifier
          && !named.is_type_only
        {
          named.orig.visit_with(self);
        }
      }
    }
  }

  fn visit_ts_import_equals_decl(&mut self, import: &TsImportEqualsDecl) {
    if !import.is_type_only
      && let TsModuleRef::TsEntityName(name) = &import.module_ref
    {
      // Namespace-local assignments are edges too. Their declarations
      // alone do not evaluate a property of the imported module.
      self.aliases.insert(import.id.to_id(), entity_root(name).to_id());
      if import.is_export {
        self.ids.insert(import.id.to_id());
      }
    }
  }
}

/// Whether a list of specifiers has only specifiers of types, which
/// TypeScript removes.
fn is_emptied<T>(specifiers: &[T], is_type_only: impl Fn(&T) -> bool) -> bool {
  !specifiers.is_empty() && specifiers.iter().all(is_type_only)
}

/// Check membership before destructuring, since a present export can be
/// undefined. A synchronous arrow keeps the namespace private and evaluates
/// the load exactly once, including for a default plus namespace import.
fn check_exports(
  value: Box<Expr>,
  names: impl Iterator<Item = (Atom, Span)>,
  error: &Expr,
  declaration: Span,
) -> Box<Expr> {
  let mut names = names.peekable();
  if names.peek().is_none() {
    return value;
  }
  let ns = Ident::new_private("ns".into(), DUMMY_SP);
  let mut stmts = vec![];
  for (name, span) in names {
    let span = if span.is_dummy() { declaration } else { span };
    let present = Str::from(name.clone()).make_bin(BinaryOp::In, ns.clone());
    let error = error
      .clone()
      .into_new_expr(span, Some(vec![Str::from(format!("Missing export '{name}'")).as_arg()]));
    stmts.push(Stmt::If(IfStmt {
      span,
      test: Box::new(Expr::Unary(UnaryExpr {
        span,
        op: UnaryOp::Bang,
        arg: Box::new(present),
      })),
      cons: Box::new(Stmt::Throw(ThrowStmt {
        span,
        arg: error.into(),
      })),
      alt: None,
    }));
  }
  stmts.push(Stmt::Return(ns.clone().into_return_stmt()));
  let check = ArrowExpr {
    params: vec![ns.into()],
    body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
    ..Default::default()
  };
  Box::new(check.as_call(DUMMY_SP, vec![value.as_arg()]))
}

fn import_to_statement(import: ImportDecl, error: &Expr) -> Stmt {
  let span = import.span;
  let value = await_import(*import.src, import.with, import.phase, span);
  if import.specifiers.is_empty() {
    return expression_statement(value, span);
  }
  if import.phase != ImportPhase::Evaluation {
    // A deferred namespace or a module source is bound as a whole.
    let declarators = import
      .specifiers
      .iter()
      .map(|specifier| declarator(Pat::Ident(binding(specifier.local())), value.clone()))
      .collect();
    return const_declaration(declarators, span);
  }
  let names = import.specifiers.iter().filter_map(|specifier| match specifier {
    ImportSpecifier::Default(default) => Some(("default".into(), default.span)),
    ImportSpecifier::Named(named) => Some((
      named
        .imported
        .as_ref()
        .map_or_else(|| named.local.sym.clone(), |name| name.atom().into_owned()),
      named.span,
    )),
    ImportSpecifier::Namespace(_) => None,
  });
  let value = check_exports(value, names, error, span);
  let mut properties = Vec::new();
  let mut namespace = None;
  for specifier in &import.specifiers {
    match specifier {
      ImportSpecifier::Default(default) => properties.push(string_key_property("default".into(), &default.local)),
      ImportSpecifier::Named(named) => match &named.imported {
        Some(ModuleExportName::Ident(imported)) => {
          properties.push(string_key_property(imported.sym.clone().into(), &named.local))
        }
        Some(ModuleExportName::Str(imported)) => {
          properties.push(string_key_property(imported.value.clone(), &named.local))
        }
        None => properties.push(ObjectPatProp::Assign(AssignPatProp {
          span: DUMMY_SP,
          key: binding(&named.local),
          value: None,
        })),
      },
      ImportSpecifier::Namespace(namespace_specifier) => {
        if namespace.is_none() {
          namespace = Some(binding(&namespace_specifier.local));
        }
      }
    }
  }
  let object = |properties| {
    Pat::Object(ObjectPat {
      span: DUMMY_SP,
      props: properties,
      optional: false,
      type_ann: None,
    })
  };
  let mut declarators = Vec::new();
  match namespace {
    // The module is imported once, and the default export is read from the namespace.
    Some(namespace) => {
      let namespace_value = Box::new(Expr::Ident(namespace.id.clone()));
      declarators.push(declarator(Pat::Ident(namespace), value));
      if !properties.is_empty() {
        declarators.push(declarator(object(properties), namespace_value));
      }
    }
    None => declarators.push(declarator(object(properties), value)),
  }
  const_declaration(declarators, span)
}

/// `await import("specifier")`, or `await import("specifier", { with: attributes })`.
/// A phase other than evaluation calls `import.defer()` or `import.source()`.
///
/// The call spans the declaration from its start to the end of the specifier,
/// and the statement gets the span of the whole declaration, so that the load
/// maps to the declaration and a comment after it stays after the statement.
fn await_import(
  specifier: Str,
  attributes: Option<Box<ObjectLit>>,
  phase: ImportPhase,
  declaration: Span,
) -> Box<Expr> {
  // Without a semicolon the literal and the declaration share an end.
  // Reserve that position for the outer statement's trailing comments.
  let shared_end = declaration.hi == specifier.span.hi;
  let span = if declaration.is_dummy() || specifier.span.is_dummy() {
    DUMMY_SP
  } else {
    Span::new(
      declaration.lo,
      if shared_end {
        specifier.span.lo
      } else {
        specifier.span.hi
      },
    )
  };
  let mut args = vec![ExprOrSpread {
    spread: None,
    expr: Box::new(Expr::Lit(Lit::Str(Str {
      span: if shared_end {
        specifier.span.shrink_to_lo()
      } else {
        specifier.span
      },
      value: specifier.value,
      raw: None,
    }))),
  }];
  if let Some(mut attributes) = attributes {
    // A colon-form __proto__ would set the prototype instead of passing
    // an own property to the host's import attribute validation.
    for property in &mut attributes.props {
      if let PropOrSpread::Prop(prop) = property
        && let Prop::KeyValue(pair) = &mut **prop
      {
        let span = pair.key.span();
        let key = match &pair.key {
          PropName::Ident(id) if id.sym == "__proto__" => Str {
            span,
            .."__proto__".into()
          },
          PropName::Str(string) if string.value == "__proto__" => string.clone(),
          _ => continue,
        };
        pair.key = PropName::Computed(ComputedPropName { span, expr: key.into() });
      }
    }
    if attributes.span.hi == declaration.hi {
      attributes.span = attributes.span.shrink_to_lo();
    }
    args.push(ExprOrSpread {
      spread: None,
      expr: Box::new(Expr::Object(ObjectLit {
        span: DUMMY_SP,
        props: vec![PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
          key: PropName::Ident(IdentName::new("with".into(), DUMMY_SP)),
          value: Box::new(Expr::Object(*attributes)),
        })))],
      })),
    });
  }
  Box::new(Expr::Await(AwaitExpr {
    span,
    arg: Box::new(Expr::Call(CallExpr {
      span,
      ctxt: SyntaxContext::default(),
      callee: Callee::Import(Import { span: DUMMY_SP, phase }),
      args,
      type_args: None,
    })),
  }))
}

/// `"key": local`. A string works for every key, even one that is not an identifier.
fn string_key_property(key: Wtf8Atom, local: &Ident) -> ObjectPatProp {
  ObjectPatProp::KeyValue(KeyValuePatProp {
    key: PropName::Str(Str {
      span: DUMMY_SP,
      value: key,
      raw: None,
    }),
    value: Box::new(Pat::Ident(binding(local))),
  })
}

fn binding(ident: &Ident) -> BindingIdent {
  BindingIdent {
    id: ident.clone(),
    type_ann: None,
  }
}

fn declarator(name: Pat, init: Box<Expr>) -> VarDeclarator {
  VarDeclarator {
    span: DUMMY_SP,
    name,
    init: Some(init),
    definite: false,
  }
}

fn const_declaration(declarators: Vec<VarDeclarator>, span: Span) -> Stmt {
  Stmt::Decl(Decl::Var(Box::new(VarDecl {
    span,
    ctxt: SyntaxContext::default(),
    kind: VarDeclKind::Const,
    declare: false,
    decls: declarators,
  })))
}

fn expression_statement(expr: Box<Expr>, span: Span) -> Stmt {
  Stmt::Expr(ExprStmt { span, expr })
}
