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
//! removes.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;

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
fn is_type_only_decl(decl: &Decl) -> bool {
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
/// it is ambient, or if it has only types, ambient declarations, namespaces
/// without code and aliases that are not exported.
fn is_instantiated_namespace(ts_module: &TsModuleDecl) -> bool {
  !ts_module.declare && ts_module.body.as_ref().is_some_and(is_instantiated_namespace_body)
}

fn is_instantiated_namespace_body(body: &TsNamespaceBody) -> bool {
  match body {
    TsNamespaceBody::TsModuleBlock(block) => block.body.iter().any(|item| match item {
      ModuleItem::Stmt(Stmt::Empty(_)) => false,
      ModuleItem::Stmt(Stmt::Decl(decl)) => !is_type_only_decl(decl),
      ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => !is_type_only_decl(&export.decl),
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => import.is_export && !import.is_type_only,
      _ => true,
    }),
    TsNamespaceBody::TsNamespaceDecl(namespace) => {
      !namespace.declare && is_instantiated_namespace_body(&namespace.body)
    }
  }
}

/// The names that a module declares at the top level only as types, e.g. by an
/// interface, a type alias, a namespace without values or an import of types,
/// and not also as values. An export of such a name has no value, so
/// transpiling removes it.
pub(crate) fn type_only_names(body: &[ModuleItem]) -> HashSet<Atom> {
  let mut types = HashSet::new();
  let mut values = HashSet::new();
  let add_decl = |decl: &Decl, types: &mut HashSet<Atom>, values: &mut HashSet<Atom>| match decl {
    Decl::TsInterface(interface) => {
      types.insert(interface.id.sym.clone());
    }
    Decl::TsTypeAlias(alias) => {
      types.insert(alias.id.sym.clone());
    }
    // An ambient namespace is a value, which is declared elsewhere.
    Decl::TsModule(ts_module) => {
      if let TsModuleName::Ident(ident) = &ts_module.id {
        if ts_module.declare || is_instantiated_namespace(ts_module) {
          values.insert(ident.sym.clone());
        } else {
          types.insert(ident.sym.clone());
        }
      }
    }
    Decl::Class(class) => {
      values.insert(class.ident.sym.clone());
    }
    Decl::Fn(function) => {
      values.insert(function.ident.sym.clone());
    }
    Decl::TsEnum(ts_enum) => {
      values.insert(ts_enum.id.sym.clone());
    }
    Decl::Var(var) => values.extend(
      var
        .decls
        .iter()
        .flat_map(|declarator| find_pat_ids::<_, Ident>(&declarator.name))
        .map(|ident| ident.sym),
    ),
    Decl::Using(using) => values.extend(
      using
        .decls
        .iter()
        .flat_map(|declarator| find_pat_ids::<_, Ident>(&declarator.name))
        .map(|ident| ident.sym),
    ),
  };
  for item in body {
    match item {
      ModuleItem::Stmt(Stmt::Decl(decl)) => add_decl(decl, &mut types, &mut values),
      ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => add_decl(&export.decl, &mut types, &mut values),
      ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => match &export.decl {
        DefaultDecl::TsInterfaceDecl(interface) => {
          types.insert(interface.id.sym.clone());
        }
        DefaultDecl::Class(ClassExpr { ident: Some(ident), .. })
        | DefaultDecl::Fn(FnExpr { ident: Some(ident), .. }) => {
          values.insert(ident.sym.clone());
        }
        _ => {}
      },
      ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => {
        for specifier in &import.specifiers {
          let is_type_only =
            import.type_only || matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only);
          let names = if is_type_only { &mut types } else { &mut values };
          names.insert(specifier.local().sym.clone());
        }
      }
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
        let names = if import.is_type_only { &mut types } else { &mut values };
        names.insert(import.id.sym.clone());
      }
      _ => {}
    }
  }
  types.retain(|name| !values.contains(name));
  types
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
