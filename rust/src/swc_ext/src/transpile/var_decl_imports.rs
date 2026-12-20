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
use swc_ecma_utils::is_maybe_branch_directive;
use swc_ecma_visit::{Visit, VisitMut, VisitWith, noop_visit_type};

use super::cjs::EmptiedDeclarations;
use crate::type_only::{entity_root, refers_to_type_only, type_only_names};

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
/// - `import "m"`, `export * from "m"` and `export { x } from "m"` become
///   `await import("m")`.
/// - `import d, { a, b as c } from "m"` becomes
///   `const { "default": d, a, "b": c } = await import("m")`.
/// - `import * as ns from "m"` becomes `const ns = await import("m")`, and
///   `import d, * as ns from "m"` becomes
///   `const ns = await import("m"), { "default": d } = ns`.
/// - `import defer * as ns from "m"` becomes `const ns = await import.defer("m")`,
///   and `import source s from "m"` becomes `const s = await import.source("m")`.
/// - `import type`, `export type` and the specifiers of types, such as `type T`
///   in `import { type T, a } from "m"`, are removed.
/// - Unless `verbatim_module_syntax` is set, a specifier that the code uses
///   only in types, e.g. `Foo` in `let x: Foo`, is removed too, as the
///   TypeScript transform removes it. A specifier that the code does not use
///   at all is kept, so that a REPL can use it later.
/// - An import or re-export with only specifiers of types is removed as well,
///   unless `emptied` keeps it, which keeps `await import("m")` as the
///   TypeScript transform keeps it.
///
/// A module loads its imports before it runs, so the loads go before the other
/// statements, after the directives, in their order. The variables hold the
/// values at the time of loading, not live bindings. A string that becomes the
/// first statement after the directives is wrapped in parentheses, so that it
/// does not become a directive.
pub(crate) struct ImportsToVarDecls {
  pub emptied: EmptiedDeclarations,
  pub type_uses: HashSet<Id>,
  pub directives: usize,
}

impl VisitMut for ImportsToVarDecls {
  fn visit_mut_module(&mut self, module: &mut Module) {
    let directives = self.directives.min(module.body.len());
    // An explicit type import disappears here, before SWC can use it
    // to recognize an erased default export.
    let types = type_only_names(&module.body);
    let mut loads = vec![];
    let mut body = Vec::with_capacity(module.body.len());
    for item in mem::take(&mut module.body) {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => loads.extend(self.import_to_statement(import)),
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
            loads.push(expression_statement(
              await_import(*src, with, ImportPhase::Evaluation, span),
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

impl ImportsToVarDecls {
  fn import_to_statement(&self, mut import: ImportDecl) -> Option<Stmt> {
    let is_type_only = |specifier: &ImportSpecifier| {
      matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only)
        || self.type_uses.contains(&specifier.local().to_id())
    };
    if import.type_only || (is_emptied(&import.specifiers, is_type_only) && !self.emptied.keep_imports) {
      return None;
    }
    import.specifiers.retain(|specifier| !is_type_only(specifier));
    Some(import_to_statement(import))
  }
}

/// The names that the code uses in types, e.g. `Foo` in `let x: Foo`, but not
/// as values. The declarations of imports are not uses.
pub(crate) fn names_used_only_in_types(body: &[ModuleItem], jsx_roots: &[Atom]) -> HashSet<Id> {
  let mut all_uses = Uses::default();
  let mut values = ValueUses::default();
  let mut aliases = HashMap::new();
  for item in body {
    match item {
      ModuleItem::ModuleDecl(ModuleDecl::Import(_)) => continue,
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
        if let TsModuleRef::TsEntityName(name) = &import.module_ref {
          let root = entity_root(name).to_id();
          all_uses.0.insert(root.clone());
          if !import.is_type_only {
            aliases.insert(import.id.to_id(), root);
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
  let mut live: Vec<_> = aliases
    .keys()
    .filter(|id| !all_uses.0.contains(*id) || values.ids.contains(*id) || is_factory(id))
    .cloned()
    .collect();
  while let Some(alias) = live.pop() {
    if let Some(root) = aliases.remove(&alias)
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

/// Runtime references after excluding ambient declarations and type exports.
#[derive(Default)]
struct ValueUses {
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
      self.visit_ident(entity_root(name));
    }
  }
}

/// Whether a list of specifiers has only specifiers of types, which
/// TypeScript removes.
fn is_emptied<T>(specifiers: &[T], is_type_only: impl Fn(&T) -> bool) -> bool {
  !specifiers.is_empty() && specifiers.iter().all(is_type_only)
}

fn import_to_statement(import: ImportDecl) -> Stmt {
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
  if let Some(attributes) = attributes {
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
