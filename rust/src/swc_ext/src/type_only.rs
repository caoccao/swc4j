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

//! Module declarations and names that only declare types, which transpiling
//! removes. See `symbols` for the names of a whole program.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

/// Whether a module declaration only declares types, so that transpiling
/// removes it, e.g. `import type { T } from "m"`, `import { type T } from "m"`,
/// `export type { T }`, `export interface I {}`, `export default interface I {}`,
/// a namespace with only types or `export as namespace N`.
pub(crate) fn is_type_only_declaration(declaration: &ModuleDecl) -> bool {
  match declaration {
    ModuleDecl::Import(import) => import.type_only || has_only_type_specifiers(import),
    ModuleDecl::ExportNamed(export) => export.type_only || re_exports_only_types(export),
    ModuleDecl::ExportAll(export) => export.type_only,
    ModuleDecl::ExportDecl(export) => is_type_only_decl(&export.decl),
    ModuleDecl::ExportDefaultDecl(export) => matches!(export.decl, DefaultDecl::TsInterfaceDecl(_)),
    ModuleDecl::TsImportEquals(import) => import.is_type_only,
    ModuleDecl::TsNamespaceExport(_) => true,
    ModuleDecl::ExportDefaultExpr(_) | ModuleDecl::TsExportAssignment(_) => false,
  }
}

/// Whether a declaration has no code at runtime: a type, an ambient
/// declaration with `declare`, or a namespace without values.
pub(crate) fn is_type_only_decl(decl: &Decl) -> bool {
  match decl {
    Decl::TsInterface(_) | Decl::TsTypeAlias(_) => true,
    Decl::Class(class) => class.declare,
    Decl::Fn(function) => function.declare,
    Decl::Var(var) => var.declare,
    Decl::TsEnum(ts_enum) => ts_enum.declare,
    Decl::TsModule(ts_module) => !is_instantiated_namespace(ts_module),
    Decl::Using(_) => false,
  }
}

/// Whether an import has specifiers, all of which are types, e.g.
/// `import { type T } from "m"`. Transpiling removes it, or keeps it to load
/// the module.
pub(crate) fn has_only_type_specifiers(import: &ImportDecl) -> bool {
  !import.specifiers.is_empty()
    && import
      .specifiers
      .iter()
      .all(|specifier| matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only))
}

/// Whether an export has specifiers, all of which are types, e.g.
/// `export { type T } from "m"`.
pub(crate) fn re_exports_only_types(export: &NamedExport) -> bool {
  !export.specifiers.is_empty()
    && export
      .specifiers
      .iter()
      .all(|specifier| matches!(specifier, ExportSpecifier::Named(named) if named.is_type_only))
}

/// Whether a namespace has code at runtime, as in TypeScript. It has none if
/// it is ambient or contains only types and private aliases. A declared
/// value emits no statement itself but still instantiates its container.
pub(crate) fn is_instantiated_namespace(ts_module: &TsModuleDecl) -> bool {
  !ts_module.declare && ts_module.body.as_ref().is_some_and(is_instantiated_namespace_body)
}

fn declares_value(decl: &Decl) -> bool {
  match decl {
    Decl::TsInterface(_) | Decl::TsTypeAlias(_) => false,
    Decl::TsEnum(enumeration) => !enumeration.is_const,
    Decl::TsModule(namespace) => namespace.body.as_ref().is_some_and(is_instantiated_namespace_body),
    _ => true,
  }
}

pub(crate) fn instantiates_namespace(item: &ModuleItem) -> bool {
  match item {
    ModuleItem::Stmt(Stmt::Decl(decl)) => declares_value(decl),
    ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => declares_value(&export.decl),
    ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => import.is_export && !import.is_type_only,
    _ => true,
  }
}

pub(crate) fn is_instantiated_namespace_body(body: &TsNamespaceBody) -> bool {
  match body {
    TsNamespaceBody::TsModuleBlock(block) => block.body.iter().any(instantiates_namespace),
    TsNamespaceBody::TsNamespaceDecl(namespace) => is_instantiated_namespace_body(&namespace.body),
  }
}

/// Parentheses and assertions do not change the variable that an assignment writes.
pub(crate) fn value_expr(mut expr: &Expr) -> &Expr {
  loop {
    expr = match expr {
      Expr::Paren(e) => &e.expr,
      Expr::TsAs(e) => &e.expr,
      Expr::TsConstAssertion(e) => &e.expr,
      Expr::TsInstantiation(e) => &e.expr,
      Expr::TsNonNull(e) => &e.expr,
      Expr::TsSatisfies(e) => &e.expr,
      Expr::TsTypeAssertion(e) => &e.expr,
      _ => return expr,
    };
  }
}

/// Whether an expression is a name that is only a type, or a member of one,
/// e.g. `T` or `N.T`, so that TypeScript removes an export of it.
pub(crate) fn refers_to_type_only(expr: &Expr, type_only_names: &HashSet<Atom>) -> bool {
  match expr {
    Expr::Ident(ident) => type_only_names.contains(&ident.sym),
    Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(_),
      ..
    }) => refers_to_type_only(obj, type_only_names),
    _ => false,
  }
}

pub(crate) fn entity_root(mut name: &TsEntityName) -> &Ident {
  loop {
    match name {
      TsEntityName::Ident(id) => return id,
      TsEntityName::TsQualifiedName(qualified) => name = &qualified.left,
    }
  }
}

/// The names that `var` declares in the scope of a statement, which includes
/// blocks, loops, `switch` and `try`, but not functions and classes.
pub(crate) struct HoistedVars(pub Vec<Ident>);

impl Visit for HoistedVars {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}

  fn visit_class(&mut self, _: &Class) {}

  fn visit_function(&mut self, _: &Function) {}

  fn visit_getter_prop(&mut self, _: &GetterProp) {}

  fn visit_setter_prop(&mut self, _: &SetterProp) {}

  fn visit_ts_module_decl(&mut self, _: &TsModuleDecl) {}

  fn visit_var_decl(&mut self, var: &VarDecl) {
    if var.kind == VarDeclKind::Var && !var.declare {
      for declarator in &var.decls {
        self.0.extend(find_pat_ids::<_, Ident>(&declarator.name));
      }
    }
    var.visit_children_with(self);
  }
}
