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
use swc_ecma_visit::VisitMut;

/// Removes the exports of a module, so that its code runs as a script.
/// Only the top-level items change:
///
/// - `export * from "m"` and `export { x } from "m"` become `await import("m")`.
/// - `export { x }` and `export type { T }` are removed.
/// - `export const x = 1` and named default declarations keep the declaration.
/// - `export default expression` keeps the expression.
/// - Anonymous default declarations are removed.
pub(crate) struct StripExports;

impl VisitMut for StripExports {
  fn visit_mut_module(&mut self, module: &mut Module) {
    module.body = mem::take(&mut module.body)
      .into_iter()
      .map(|item| match item {
        ModuleItem::ModuleDecl(declaration) => strip_export(declaration),
        item => item,
      })
      .collect();
  }
}

fn strip_export(declaration: ModuleDecl) -> ModuleItem {
  let statement = match declaration {
    ModuleDecl::ExportAll(export) => expression_statement(await_import(&export.src.value, export.with)),
    ModuleDecl::ExportNamed(export) => match export.src {
      Some(src) => expression_statement(await_import(&src.value, export.with)),
      None => empty_statement(),
    },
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
      _ => empty_statement(),
    },
    declaration => return ModuleItem::ModuleDecl(declaration),
  };
  ModuleItem::Stmt(statement)
}

/// Turns the imports of a module into variables that hold `await import()`,
/// so that the code runs as a script. Only the top-level imports change:
///
/// - `import "m"` becomes `await import("m")`.
/// - `import d, { a, b as c } from "m"` becomes
///   `const { "default": d, a, "b": c } = await import("m")`.
/// - `import * as ns from "m"` becomes `const ns = await import("m")`.
/// - `import type` is removed.
pub(crate) struct ImportsToVarDecls;

impl VisitMut for ImportsToVarDecls {
  fn visit_mut_module(&mut self, module: &mut Module) {
    for item in &mut module.body {
      if let ModuleItem::ModuleDecl(ModuleDecl::Import(import)) = item {
        *item = ModuleItem::Stmt(import_to_statement(import));
      }
    }
  }
}

fn import_to_statement(import: &mut ImportDecl) -> Stmt {
  if import.type_only {
    return empty_statement();
  }
  let value = await_import(&import.src.value, import.with.take());
  if import.specifiers.is_empty() {
    return expression_statement(value);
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
  let mut declarators = Vec::new();
  if !properties.is_empty() {
    declarators.push(declarator(
      Pat::Object(ObjectPat {
        span: DUMMY_SP,
        props: properties,
        optional: false,
        type_ann: None,
      }),
      value.clone(),
    ));
  }
  if let Some(namespace) = namespace {
    declarators.push(declarator(Pat::Ident(namespace), value));
  }
  Stmt::Decl(Decl::Var(Box::new(VarDecl {
    span: DUMMY_SP,
    ctxt: SyntaxContext::default(),
    kind: VarDeclKind::Const,
    declare: false,
    decls: declarators,
  })))
}

/// `await import("specifier")`, or `await import("specifier", { with: attributes })`.
fn await_import(specifier: &Wtf8Atom, attributes: Option<Box<ObjectLit>>) -> Box<Expr> {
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
      callee: Callee::Expr(Box::new(Expr::Ident(Ident::new(
        "import".into(),
        DUMMY_SP,
        SyntaxContext::default(),
      )))),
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

fn expression_statement(expr: Box<Expr>) -> Stmt {
  Stmt::Expr(ExprStmt { span: DUMMY_SP, expr })
}

fn empty_statement() -> Stmt {
  Stmt::Empty(EmptyStmt { span: DUMMY_SP })
}
