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

use std::mem;

use swc_atoms::Wtf8Atom;
use swc_common::{DUMMY_SP, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::is_maybe_branch_directive;
use swc_ecma_visit::VisitMut;

/// Removes the local exports of a module, so that its code runs as a script.
/// Only the top-level items change:
///
/// - `export { x }` is removed.
/// - `export const x = 1` and named default declarations keep the declaration.
/// - `export default expression` keeps the expression.
/// - `export default class {}` keeps the class as an expression, because
///   evaluating it may have effects, such as static blocks.
/// - Other anonymous default declarations are removed.
///
/// Re-exports from other modules are left to `ImportsToVarDecls`, which loads
/// them in order with the imports.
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

fn strip_export(declaration: ModuleDecl) -> Option<ModuleItem> {
  let statement = match declaration {
    ModuleDecl::ExportNamed(NamedExport { src: None, .. }) => return None,
    ModuleDecl::ExportDefaultExpr(export) => expression_statement(export.expr),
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
      DefaultDecl::Class(class) => expression_statement(Box::new(Expr::Class(class))),
      DefaultDecl::Fn(_) | DefaultDecl::TsInterfaceDecl(_) => return None,
    },
    declaration => return Some(ModuleItem::ModuleDecl(declaration)),
  };
  Some(ModuleItem::Stmt(statement))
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
/// - An import or re-export with only specifiers of types is removed as well,
///   unless `keep_emptied_imports` or `keep_emptied_exports` is set, which
///   keeps `await import("m")` as the TypeScript transform keeps it.
///
/// A module loads its imports before it runs, so the loads go before the other
/// statements, after the directives, in their order. The variables hold the
/// values at the time of loading, not live bindings.
pub(crate) struct ImportsToVarDecls {
  /// Whether to keep imports with only types, as `importsNotUsedAsValues` set
  /// to preserve and `verbatimModuleSyntax` do.
  pub keep_emptied_imports: bool,
  /// Whether to keep re-exports with only types, as `verbatimModuleSyntax` does.
  pub keep_emptied_exports: bool,
}

impl VisitMut for ImportsToVarDecls {
  fn visit_mut_module(&mut self, module: &mut Module) {
    let mut loads = vec![];
    let mut body = Vec::with_capacity(module.body.len());
    for item in mem::take(&mut module.body) {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => loads.extend(self.import_to_statement(import)),
        ModuleItem::ModuleDecl(ModuleDecl::ExportAll(export)) => {
          if !export.type_only {
            loads.push(expression_statement(await_import(
              &export.src.value,
              export.with,
              ImportPhase::Evaluation,
            )));
          }
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(NamedExport {
          src: Some(src),
          specifiers,
          type_only,
          with,
          ..
        })) => {
          let is_type_only =
            |specifier: &ExportSpecifier| matches!(specifier, ExportSpecifier::Named(named) if named.is_type_only);
          if !type_only && (!is_emptied(&specifiers, is_type_only) || self.keep_emptied_exports) {
            loads.push(expression_statement(await_import(
              &src.value,
              with,
              ImportPhase::Evaluation,
            )));
          }
        }
        item => body.push(item),
      }
    }
    let directives = body
      .iter()
      .take_while(|item| item.as_stmt().is_some_and(is_maybe_branch_directive))
      .count();
    body.splice(directives..directives, loads.into_iter().map(ModuleItem::Stmt));
    module.body = body;
  }
}

impl ImportsToVarDecls {
  fn import_to_statement(&self, mut import: ImportDecl) -> Option<Stmt> {
    let is_type_only =
      |specifier: &ImportSpecifier| matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only);
    if import.type_only || (is_emptied(&import.specifiers, is_type_only) && !self.keep_emptied_imports) {
      return None;
    }
    import.specifiers.retain(|specifier| !is_type_only(specifier));
    Some(import_to_statement(import))
  }
}

/// Whether a list of specifiers has only specifiers of types, which
/// TypeScript removes.
fn is_emptied<T>(specifiers: &[T], is_type_only: impl Fn(&T) -> bool) -> bool {
  !specifiers.is_empty() && specifiers.iter().all(is_type_only)
}

fn import_to_statement(import: ImportDecl) -> Stmt {
  let value = await_import(&import.src.value, import.with, import.phase);
  if import.specifiers.is_empty() {
    return expression_statement(value);
  }
  if import.phase != ImportPhase::Evaluation {
    // A deferred namespace or a module source is bound as a whole.
    let declarators = import
      .specifiers
      .iter()
      .map(|specifier| declarator(Pat::Ident(binding(specifier.local())), value.clone()))
      .collect();
    return const_declaration(declarators);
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
  const_declaration(declarators)
}

/// `await import("specifier")`, or `await import("specifier", { with: attributes })`.
/// A phase other than evaluation calls `import.defer()` or `import.source()`.
fn await_import(specifier: &Wtf8Atom, attributes: Option<Box<ObjectLit>>, phase: ImportPhase) -> Box<Expr> {
  let mut args = vec![ExprOrSpread {
    spread: None,
    expr: Box::new(Expr::Lit(Lit::Str(Str {
      span: DUMMY_SP,
      value: specifier.clone(),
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
    span: DUMMY_SP,
    arg: Box::new(Expr::Call(CallExpr {
      span: DUMMY_SP,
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

fn const_declaration(declarators: Vec<VarDeclarator>) -> Stmt {
  Stmt::Decl(Decl::Var(Box::new(VarDecl {
    span: DUMMY_SP,
    ctxt: SyntaxContext::default(),
    kind: VarDeclKind::Const,
    declare: false,
    decls: declarators,
  })))
}

fn expression_statement(expr: Box<Expr>) -> Stmt {
  Stmt::Expr(ExprStmt { span: DUMMY_SP, expr })
}
