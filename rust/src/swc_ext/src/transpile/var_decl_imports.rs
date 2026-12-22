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
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, find_pat_ids, is_maybe_branch_directive};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::cjs::EmptiedDeclarations;
use crate::type_only::{HoistedVars, entity_root, is_instantiated_namespace_body, refers_to_type_only};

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
pub(crate) struct StripExports;

impl VisitMut for StripExports {
  fn visit_mut_module(&mut self, module: &mut Module) {
    module.body = mem::take(&mut module.body)
      .into_iter()
      .filter_map(|item| match item {
        ModuleItem::ModuleDecl(declaration) => strip_export(declaration),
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
  pub emptied: EmptiedDeclarations,
  pub error: &'a Expr,
  pub types: &'a HashSet<Atom>,
  pub type_uses: HashSet<Id>,
  pub directives: usize,
}

impl VisitMut for ImportsToVarDecls<'_> {
  fn visit_mut_module(&mut self, module: &mut Module) {
    let directives = self.directives.min(module.body.len());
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
            // Only a re-export starts with the validation call. An import already has a mapped declaration before its initializer.
            let mut load = check_exports(value, names, self.error, span);
            if let Expr::Call(call) = &mut *load {
              call.span = span.shrink_to_lo();
            }
            loads.push(expression_statement(load, span));
          }
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(export))
          if refers_to_type_only(&export.expr, self.types) => {}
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

  fn remove_import(&self, import: &ImportDecl) -> bool {
    import.type_only || (!self.emptied.keep_imports && is_emptied(&import.specifiers, |s| self.remove_specifier(s)))
  }

  fn remove_specifier(&self, specifier: &ImportSpecifier) -> bool {
    matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only)
      || self.type_uses.contains(&specifier.local().to_id())
  }
}

/// Choose a host reference that cannot rename a user binding in any scope.
pub(crate) fn syntax_error(names: &HashSet<Atom>, unresolved: SyntaxContext) -> Expr {
  let bound = |name: &str| names.contains(&Atom::from(name));
  let host = |name: &str| Expr::Ident(Ident::new(name.into(), DUMMY_SP, unresolved));
  if !bound("SyntaxError") {
    return host("SyntaxError");
  }
  if !bound("globalThis") {
    return host("globalThis").make_member("SyntaxError".into()).into();
  }
  // An isolated realm need not have browser or Node host aliases.
  intrinsic_syntax_error()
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
pub(crate) fn imports_to_remove(body: &[ModuleItem], types: &HashSet<Atom>, repl: bool) -> HashSet<Id> {
  let mut all_uses = Uses::default();
  let mut values = ValueUses::default();
  for item in body {
    match item {
      ModuleItem::ModuleDecl(ModuleDecl::Import(_)) => continue,
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
        if !repl {
          all_uses.ids.insert(import.id.to_id());
        }
        if let TsModuleRef::TsEntityName(name) = &import.module_ref {
          let root = entity_root(name).to_id();
          all_uses.ids.insert(root.clone());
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
  let mut live: Vec<_> = values
    .aliases
    .keys()
    .filter(|id| !all_uses.ids.contains(*id) || values.ids.contains(*id))
    .cloned()
    .collect();
  while let Some(alias) = live.pop() {
    if let Some(root) = values.aliases.remove(&alias)
      && values.ids.insert(root.clone())
    {
      live.push(root);
    }
  }
  all_uses.ids.retain(|id| !values.ids.contains(id));
  all_uses.ids.extend(declared_values(body));
  all_uses.ids
}

/// The names of the values that a file declares, including the ones that it expects to exist. An import can only share
/// its name with one of them if it is a type.
pub(crate) fn declared_values(body: &[ModuleItem]) -> HashSet<Id> {
  let mut vars = HoistedVars(vec![]);
  body.visit_with(&mut vars);
  let mut names: HashSet<_> = vars.0.iter().map(Ident::to_id).collect();
  for item in body {
    match item {
      ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => names.extend(values_of(&export.decl)),
      ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => match &export.decl {
        DefaultDecl::Class(ClassExpr { ident: Some(id), .. }) | DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => {
          names.insert(id.to_id());
        }
        _ => {}
      },
      ModuleItem::Stmt(Stmt::Decl(decl)) => names.extend(values_of(decl)),
      _ => {}
    }
  }
  names
}

fn values_of(decl: &Decl) -> Vec<Id> {
  match decl {
    Decl::Class(class) => vec![class.ident.to_id()],
    Decl::Fn(function) => vec![function.ident.to_id()],
    Decl::TsEnum(enumeration) => vec![enumeration.id.to_id()],
    Decl::TsModule(namespace) if namespace.body.as_ref().is_some_and(is_instantiated_namespace_body) => {
      namespace.id.as_ident().map(Ident::to_id).into_iter().collect()
    }
    Decl::Using(using) => find_pat_ids(&using.decls),
    Decl::Var(var) => find_pat_ids(&var.decls),
    Decl::TsInterface(_) | Decl::TsModule(_) | Decl::TsTypeAlias(_) => vec![],
  }
}

/// Removes the imports of types whose names belong to values of the file. SWC only sees the values that a module
/// declares at its top level, not a `var` in a block.
pub(crate) fn remove_shadowed_imports(module: &mut Module, emptied: EmptiedDeclarations) {
  let has_imports = module.body.iter().any(|item| {
    matches!(item, ModuleItem::ModuleDecl(ModuleDecl::Import(import)) if !import.type_only && !import.specifiers.is_empty())
  });
  if !has_imports {
    return;
  }
  let names = declared_values(&module.body);
  if names.is_empty() {
    return;
  }
  module.body.retain_mut(|item| match item {
    ModuleItem::ModuleDecl(ModuleDecl::Import(import)) if !import.type_only && !import.specifiers.is_empty() => {
      import
        .specifiers
        .retain(|specifier| !names.contains(&specifier.local().to_id()));
      !import.specifiers.is_empty() || emptied.keep_imports
    }
    _ => true,
  });
}

/// The names in the code, including in types.
#[derive(Default)]
struct Uses {
  ids: HashSet<Id>,
  inferred: Vec<Atom>,
}

/// An infer binding belongs only to its own conditional, even when the constraint contains nested conditional types.
struct InferredNames<'a>(&'a mut Vec<Atom>);

impl Visit for InferredNames<'_> {
  fn visit_ts_conditional_type(&mut self, _: &TsConditionalType) {}

  fn visit_ts_infer_type(&mut self, infer: &TsInferType) {
    self.0.push(infer.type_param.name.sym.clone());
    infer.type_param.constraint.visit_with(self);
  }
}

impl Visit for Uses {
  fn visit_expr(&mut self, expr: &Expr) {
    // Computed property names in types resolve their expressions in the value namespace.
    let inferred = mem::take(&mut self.inferred);
    expr.visit_children_with(self);
    self.inferred = inferred;
  }

  fn visit_ident(&mut self, ident: &Ident) {
    if !self.inferred.contains(&ident.sym) {
      self.ids.insert(ident.to_id());
    }
  }

  fn visit_named_export(&mut self, export: &NamedExport) {
    if export.src.is_none() {
      for specifier in &export.specifiers {
        if let ExportSpecifier::Named(named) = specifier {
          named.orig.visit_with(self);
        }
      }
    }
  }

  fn visit_ts_conditional_type(&mut self, conditional: &TsConditionalType) {
    conditional.check_type.visit_with(self);
    conditional.extends_type.visit_with(self);
    let outer = self.inferred.len();
    conditional
      .extends_type
      .visit_with(&mut InferredNames(&mut self.inferred));
    conditional.true_type.visit_with(self);
    self.inferred.truncate(outer);
    conditional.false_type.visit_with(self);
  }

  fn visit_ts_infer_type(&mut self, infer: &TsInferType) {
    infer.type_param.constraint.visit_with(self);
  }

  fn visit_ts_type_query(&mut self, query: &TsTypeQuery) {
    // An inferred type does not bind a value referenced by typeof.
    let inferred = mem::take(&mut self.inferred);
    query.expr_name.visit_with(self);
    self.inferred = inferred;
    query.type_args.visit_with(self);
  }
}

pub(super) fn erased_member(member: &ClassMember) -> bool {
  match member {
    ClassMember::ClassProp(prop) => prop.declare || prop.is_abstract,
    ClassMember::Constructor(constructor) => constructor.body.is_none(),
    ClassMember::TsIndexSignature(_) => true,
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

/// Marks the fields without runtime code, whose computed keys the ES decorator transform would evaluate.
#[derive(Default)]
pub(crate) struct MarkErasedFields {
  ambient: bool,
}

impl VisitMut for MarkErasedFields {
  noop_visit_mut_type!();

  fn visit_mut_class(&mut self, class: &mut Class) {
    for member in &mut class.body {
      if !self.ambient && !erased_member(member) {
        continue;
      }
      match member {
        ClassMember::AutoAccessor(AutoAccessor {
          key: Key::Public(key),
          is_abstract,
          is_static,
          span,
          type_ann,
          ..
        }) => {
          *member = ClassMember::ClassProp(ClassProp {
            declare: true,
            is_abstract: *is_abstract,
            is_static: *is_static,
            key: key.take(),
            span: *span,
            type_ann: type_ann.take(),
            ..Default::default()
          });
        }
        ClassMember::ClassProp(prop) => prop.declare = true,
        _ => {}
      }
    }
    let ambient = mem::replace(&mut self.ambient, false);
    class.visit_mut_children_with(self);
    self.ambient = ambient;
  }

  fn visit_mut_class_decl(&mut self, class: &mut ClassDecl) {
    let ambient = mem::replace(&mut self.ambient, class.declare);
    class.visit_mut_children_with(self);
    self.ambient = ambient;
  }
}

/// Runtime references after excluding ambient declarations and type exports.
#[derive(Default)]
struct ValueUses {
  aliases: HashMap<Id, Id>,
  ids: HashSet<Id>,
}

impl Visit for ValueUses {
  noop_visit_type!();

  fn visit_class_member(&mut self, member: &ClassMember) {
    if !erased_member(member) {
      member.visit_children_with(self);
    }
  }

  fn visit_decl(&mut self, decl: &Decl) {
    if !crate::type_only::is_type_only_decl(decl) {
      decl.visit_children_with(self);
    }
  }

  fn visit_ident(&mut self, ident: &Ident) {
    self.ids.insert(ident.to_id());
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
    // The check maps to the start of the specifier. Its end is left for the comments of the binding.
    let span = if span.is_dummy() { declaration } else { span }.shrink_to_lo();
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
