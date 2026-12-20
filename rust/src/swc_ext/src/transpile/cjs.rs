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
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::ModuleSpecifier;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::type_only::{
  has_only_type_specifiers, is_type_only_declaration, re_exports_only_types, refers_to_type_only, type_only_names,
};

/// What an import or a re-export with only types, e.g.
/// `import { type T } from "m"`, becomes: nothing, or a load of the module for
/// its side effects, as in the TypeScript transform.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EmptiedDeclarations {
  /// Whether to keep imports with only types, as `importsNotUsedAsValues` set
  /// to preserve and `verbatimModuleSyntax` do.
  pub keep_imports: bool,
  /// Whether to keep re-exports with only types, as `verbatimModuleSyntax` does.
  pub keep_exports: bool,
}

/// Turns a TypeScript module that uses `import x = require()` or `export =`,
/// or that has only declarations of types, into a CommonJS script:
///
/// - `import x = require("m")` becomes `const x = require("m")`.
/// - `import x = A.B` becomes `const x = A.B`.
/// - `export import x = ...` also assigns `exports.x = x`.
/// - `export = value` becomes `module.exports = value` at the end, after the
///   declarations that the value may refer to, as in TypeScript. An export of
///   a name that is only a type, e.g. an interface, is removed.
///
/// Declarations of types, such as `import type`, `export type` or
/// `export as namespace`, are removed. An import or a re-export with only
/// specifiers of types, e.g. `import { type T } from "m"`, becomes
/// `require("m")` if `emptied` keeps it. Other ES imports and exports are an
/// error, because a script cannot contain them.
///
/// As in TypeScript, these are errors too: several `export =`, a declaration
/// at the top level of `require`, `exports` or `module` that the script refers
/// to, including a `var` in a block, and a top-level `const`, `let` or `class`
/// of one of these names, which Node.js passes to every CommonJS module as
/// parameters.
pub(crate) fn to_commonjs_script(
  module: Module,
  emptied: EmptiedDeclarations,
  specifier: &ModuleSpecifier,
  text: &Arc<str>,
) -> Result<Script, ParseDiagnosticsError> {
  let diagnostic = |kind: DiagnosticKind, span: Span| ParseDiagnostic::new(kind, span_to_range(span), specifier, text);
  let referred_names = referred_names(&module, emptied);
  let mut diagnostics: Vec<ParseDiagnostic> = top_level_bindings(&module)
    .into_iter()
    .filter(|(binding, is_lexical)| {
      referred_names.contains(&binding.sym.as_str()) || (*is_lexical && WRAPPER_NAMES.contains(&binding.sym.as_str()))
    })
    .map(|(binding, _)| diagnostic(DiagnosticKind::ReservedCommonJsName(binding.sym.clone()), binding.span))
    .collect();
  let type_only_names = type_only_names(&module.body);
  let mut body = Vec::with_capacity(module.body.len());
  let mut export_assignment: Option<TsExportAssignment> = None;
  for item in module.body {
    let declaration = match item {
      ModuleItem::Stmt(statement) => {
        body.push(statement);
        continue;
      }
      ModuleItem::ModuleDecl(declaration) => declaration,
    };
    match declaration {
      ModuleDecl::Import(import) if !import.type_only && has_only_type_specifiers(&import) => {
        if emptied.keep_imports {
          body.push(require_statement(*import.src, import.span));
        }
      }
      ModuleDecl::ExportNamed(NamedExport {
        src: Some(src),
        type_only: false,
        span,
        ..
      }) if emptied.keep_exports && re_exports_only_types_declaration(&declaration) => {
        body.push(require_statement(*src, span))
      }
      declaration if is_type_only_declaration(&declaration) => {}
      ModuleDecl::TsImportEquals(import) => push_import_equals(*import, &mut body),
      ModuleDecl::TsExportAssignment(export) => {
        if export_assignment.is_some() {
          diagnostics.push(diagnostic(DiagnosticKind::DuplicateExportAssignment, export.span));
        } else {
          export_assignment = Some(export);
        }
      }
      declaration => {
        diagnostics.push(diagnostic(
          DiagnosticKind::Syntax(SyntaxError::ImportExportInScript),
          declaration.span(),
        ));
      }
    }
  }
  if !diagnostics.is_empty() {
    diagnostics.sort_by_key(|diagnostic| diagnostic.range().start);
    return Err(ParseDiagnosticsError(diagnostics));
  }
  if let Some(TsExportAssignment { span, expr }) = export_assignment
    && !refers_to_type_only(&expr, &type_only_names)
  {
    let module_exports = member(
      ident("module", DUMMY_SP, SyntaxContext::empty()),
      "exports".into(),
      DUMMY_SP,
    );
    body.push(assign(module_exports, expr, span));
  }
  Ok(Script {
    span: module.span,
    body,
    shebang: module.shebang,
  })
}

/// The parameters of the function that Node.js runs a CommonJS module in, of
/// which a script cannot declare a lexical binding at its top level. These
/// are the ones that the generated code refers to.
const WRAPPER_NAMES: &[&str] = &["exports", "module", "require"];

/// The names that the script refers to: `require` for `import x = require()`
/// and for kept imports and re-exports with only types, `exports` for
/// `export import x = ...`, and `module` for `export =`.
fn referred_names(module: &Module, emptied: EmptiedDeclarations) -> Vec<&'static str> {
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
      ModuleDecl::Import(import) if emptied.keep_imports && !import.type_only && has_only_type_specifiers(import) => {
        names.push("require")
      }
      ModuleDecl::ExportNamed(export)
        if emptied.keep_exports && export.src.is_some() && !export.type_only && re_exports_only_types(export) =>
      {
        names.push("require")
      }
      _ => {}
    }
  }
  names
}

/// Whether a declaration is a re-export with only specifiers of types.
fn re_exports_only_types_declaration(declaration: &ModuleDecl) -> bool {
  matches!(declaration, ModuleDecl::ExportNamed(export) if re_exports_only_types(export))
}

/// The values that a module declares in the scope of the script, in their
/// order, each with whether it is lexical, as `const` or `class` are. This
/// includes `var` in blocks and loops, but not in functions. Declarations with
/// `declare` and of types declare no value. `import x = ...` becomes a
/// `const`.
fn top_level_bindings(module: &Module) -> Vec<(Ident, bool)> {
  let mut bindings = vec![];
  for item in &module.body {
    match item {
      ModuleItem::Stmt(statement) => {
        if let Stmt::Decl(declaration) = statement {
          match declaration {
            Decl::Class(class) if !class.declare => bindings.push((class.ident.clone(), true)),
            Decl::Fn(function) if !function.declare => bindings.push((function.ident.clone(), false)),
            Decl::Var(var) if !var.declare && var.kind != VarDeclKind::Var => {
              for declarator in &var.decls {
                bindings.extend(
                  find_pat_ids::<_, Ident>(&declarator.name)
                    .into_iter()
                    .map(|id| (id, true)),
                );
              }
            }
            Decl::Using(using) => {
              for declarator in &using.decls {
                bindings.extend(
                  find_pat_ids::<_, Ident>(&declarator.name)
                    .into_iter()
                    .map(|id| (id, true)),
                );
              }
            }
            Decl::TsEnum(ts_enum) if !ts_enum.declare => bindings.push((ts_enum.id.clone(), false)),
            Decl::TsModule(ts_module) if !ts_module.declare => {
              if let TsModuleName::Ident(ident) = &ts_module.id {
                bindings.push((ident.clone(), false));
              }
            }
            _ => {}
          }
        }
        let mut vars = HoistedVars(vec![]);
        statement.visit_with(&mut vars);
        bindings.extend(vars.0.into_iter().map(|id| (id, false)));
      }
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if !import.is_type_only => {
        bindings.push((import.id.clone(), true))
      }
      _ => {}
    }
  }
  bindings
}

/// The names that `var` declares in the scope of a statement, which includes
/// blocks, loops, `switch` and `try`, but not functions and classes.
struct HoistedVars(Vec<Ident>);

impl Visit for HoistedVars {
  noop_visit_type!();

  fn visit_var_decl(&mut self, var: &VarDecl) {
    if var.kind == VarDeclKind::Var && !var.declare {
      for declarator in &var.decls {
        self.0.extend(find_pat_ids::<_, Ident>(&declarator.name));
      }
    }
    var.visit_children_with(self);
  }

  fn visit_function(&mut self, _: &Function) {}

  fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}

  fn visit_class(&mut self, _: &Class) {}

  fn visit_getter_prop(&mut self, _: &GetterProp) {}

  fn visit_setter_prop(&mut self, _: &SetterProp) {}

  fn visit_ts_module_decl(&mut self, _: &TsModuleDecl) {}
}

/// `require("m");`
fn require_statement(src: Str, span: Span) -> Stmt {
  Stmt::Expr(ExprStmt {
    span,
    expr: Box::new(require_call(src)),
  })
}

fn require_call(src: Str) -> Expr {
  Expr::Call(CallExpr {
    span: DUMMY_SP,
    ctxt: SyntaxContext::empty(),
    callee: Callee::Expr(Box::new(ident("require", DUMMY_SP, SyntaxContext::empty()))),
    args: vec![ExprOrSpread {
      spread: None,
      expr: Box::new(Expr::Lit(Lit::Str(Str {
        span: src.span,
        value: src.value,
        raw: None,
      }))),
    }],
    type_args: None,
  })
}

fn push_import_equals(import: TsImportEqualsDecl, body: &mut Vec<Stmt>) {
  let id = import.id;
  let init = match import.module_ref {
    TsModuleRef::TsEntityName(name) => entity_name_to_expr(name),
    TsModuleRef::TsExternalModuleRef(module_ref) => require_call(Str {
      span: module_ref.span,
      ..module_ref.expr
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
    body.push(assign(exports, value, DUMMY_SP));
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
fn assign(target: MemberExpr, value: Box<Expr>, span: Span) -> Stmt {
  Stmt::Expr(ExprStmt {
    span,
    expr: Box::new(Expr::Assign(AssignExpr {
      span: DUMMY_SP,
      op: AssignOp::Assign,
      left: AssignTarget::Simple(SimpleAssignTarget::Member(target)),
      right: value,
    })),
  })
}
