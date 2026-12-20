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
use swc_common::{DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_utils::find_pat_ids;

use crate::ModuleSpecifier;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::parse::is_type_only_declaration;

/// Turns a TypeScript module that uses `import x = require()` or `export =`
/// into a CommonJS script:
///
/// - `import x = require("m")` becomes `const x = require("m")`.
/// - `import x = A.B` becomes `const x = A.B`.
/// - `export import x = ...` also assigns `exports.x = x`.
/// - `export = value` becomes `module.exports = value`.
///
/// Declarations of types, such as `import type`, `export type` or
/// `export as namespace`, are dropped. ES imports and exports are an error,
/// because a script cannot contain them. So is a top-level declaration of
/// `require`, `exports` or `module` that the script would refer to, as in
/// TypeScript.
pub(crate) fn to_commonjs_script(
  module: Module,
  specifier: &ModuleSpecifier,
  text: &Arc<str>,
) -> Result<Script, ParseDiagnosticsError> {
  let reserved_names = reserved_names(&module);
  let collisions: Vec<ParseDiagnostic> = top_level_bindings(&module)
    .into_iter()
    .filter(|binding| reserved_names.contains(&binding.sym.as_str()))
    .map(|binding| {
      ParseDiagnostic::new(
        DiagnosticKind::ReservedCommonJsName(binding.sym.clone()),
        span_to_range(binding.span),
        specifier,
        text,
      )
    })
    .collect();
  if !collisions.is_empty() {
    return Err(ParseDiagnosticsError(collisions));
  }
  let mut body = Vec::with_capacity(module.body.len());
  for item in module.body {
    let declaration = match item {
      ModuleItem::Stmt(statement) => {
        body.push(statement);
        continue;
      }
      ModuleItem::ModuleDecl(declaration) => declaration,
    };
    match declaration {
      declaration if is_type_only_declaration(&declaration) => {}
      ModuleDecl::TsImportEquals(import) => push_import_equals(*import, &mut body),
      ModuleDecl::TsExportAssignment(export) => {
        let module_exports = member(
          ident("module", DUMMY_SP, SyntaxContext::empty()),
          "exports".into(),
          DUMMY_SP,
        );
        body.push(assign(module_exports, export.expr));
      }
      declaration => {
        let diagnostic = ParseDiagnostic::new(
          DiagnosticKind::Syntax(SyntaxError::ImportExportInScript),
          span_to_range(declaration.span()),
          specifier,
          text,
        );
        return Err(ParseDiagnosticsError(vec![diagnostic]));
      }
    }
  }
  Ok(Script {
    span: module.span,
    body,
    shebang: module.shebang,
  })
}

/// The names that the script refers to: `require` for `import x = require()`,
/// `exports` for `export import x = ...`, and `module` for `export =`.
fn reserved_names(module: &Module) -> Vec<&'static str> {
  let mut names = vec![];
  for declaration in module.body.iter().filter_map(ModuleItem::as_module_decl) {
    match declaration {
      ModuleDecl::TsImportEquals(import) if !import.is_type_only => {
        if matches!(import.module_ref, TsModuleRef::TsExternalModuleRef(_)) {
          names.push("require");
        }
        if import.is_export {
          names.push("exports");
        }
      }
      ModuleDecl::TsExportAssignment(_) => names.push("module"),
      _ => {}
    }
  }
  names
}

/// The values that a module declares at the top level, in their order.
/// Declarations with `declare` and of types declare no value.
fn top_level_bindings(module: &Module) -> Vec<Ident> {
  let mut bindings = vec![];
  for item in &module.body {
    match item {
      ModuleItem::Stmt(Stmt::Decl(declaration)) => match declaration {
        Decl::Class(class) if !class.declare => bindings.push(class.ident.clone()),
        Decl::Fn(function) if !function.declare => bindings.push(function.ident.clone()),
        Decl::Var(var) if !var.declare => {
          for declarator in &var.decls {
            bindings.extend(find_pat_ids::<_, Ident>(&declarator.name));
          }
        }
        Decl::Using(using) => {
          for declarator in &using.decls {
            bindings.extend(find_pat_ids::<_, Ident>(&declarator.name));
          }
        }
        Decl::TsEnum(ts_enum) if !ts_enum.declare => bindings.push(ts_enum.id.clone()),
        Decl::TsModule(ts_module) if !ts_module.declare => {
          if let TsModuleName::Ident(ident) = &ts_module.id {
            bindings.push(ident.clone());
          }
        }
        _ => {}
      },
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if !import.is_type_only => {
        bindings.push(import.id.clone())
      }
      _ => {}
    }
  }
  bindings
}

fn push_import_equals(import: TsImportEqualsDecl, body: &mut Vec<Stmt>) {
  let id = import.id;
  let init = match import.module_ref {
    TsModuleRef::TsEntityName(name) => entity_name_to_expr(name),
    TsModuleRef::TsExternalModuleRef(module_ref) => Expr::Call(CallExpr {
      span: DUMMY_SP,
      ctxt: SyntaxContext::empty(),
      callee: Callee::Expr(Box::new(ident("require", DUMMY_SP, SyntaxContext::empty()))),
      args: vec![ExprOrSpread {
        spread: None,
        expr: Box::new(Expr::Lit(Lit::Str(Str {
          span: module_ref.span,
          value: module_ref.expr.value,
          raw: None,
        }))),
      }],
      type_args: None,
    }),
  };
  body.push(Stmt::Decl(Decl::Var(Box::new(VarDecl {
    span: import.span,
    ctxt: id.ctxt,
    kind: VarDeclKind::Const,
    declare: false,
    decls: vec![VarDeclarator {
      span: import.span,
      name: Pat::Ident(BindingIdent {
        id: id.clone(),
        type_ann: None,
      }),
      init: Some(Box::new(init)),
      definite: false,
    }],
  }))));
  if import.is_export {
    let exports = member(ident("exports", DUMMY_SP, id.ctxt), id.sym.clone(), id.span);
    let value = Box::new(ident(id.sym.as_str(), id.span, id.ctxt));
    body.push(assign(exports, value));
  }
}

/// `A.B.C` as an expression.
fn entity_name_to_expr(name: TsEntityName) -> Expr {
  match name {
    TsEntityName::Ident(ident) => Expr::Ident(ident),
    TsEntityName::TsQualifiedName(qualified) => {
      let TsQualifiedName { left, right, .. } = *qualified;
      Expr::Member(MemberExpr {
        span: DUMMY_SP,
        obj: Box::new(entity_name_to_expr(left)),
        prop: MemberProp::Ident(IdentName::new(right.sym, right.span)),
      })
    }
  }
}

fn ident(name: &str, span: Span, ctxt: SyntaxContext) -> Expr {
  Expr::Ident(Ident::new(name.into(), span, ctxt))
}

fn member(object: Expr, property: Atom, span: Span) -> MemberExpr {
  MemberExpr {
    span: DUMMY_SP,
    obj: Box::new(object),
    prop: MemberProp::Ident(IdentName::new(property, span)),
  }
}

/// `target = value;`
fn assign(target: MemberExpr, value: Box<Expr>) -> Stmt {
  Stmt::Expr(ExprStmt {
    span: DUMMY_SP,
    expr: Box::new(Expr::Assign(AssignExpr {
      span: DUMMY_SP,
      op: AssignOp::Assign,
      left: AssignTarget::Simple(SimpleAssignTarget::Member(target)),
      right: value,
    })),
  })
}
