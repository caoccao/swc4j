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

use std::collections::{HashMap, HashSet};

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
  let mut aliases = vec![];
  let mut members = HashMap::<Atom, (HashSet<Atom>, HashSet<Atom>)>::new();
  let mut hoisted = HoistedVars(vec![]);
  body.visit_with(&mut hoisted);
  values.extend(hoisted.0.into_iter().map(|id| id.sym));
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
    // Declarations of one namespace may be split across multiple blocks.
    // A runtime namespace can still contain exported interfaces and aliases.
    if let ModuleItem::Stmt(Stmt::Decl(Decl::TsModule(namespace)))
    | ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
      decl: Decl::TsModule(namespace),
      ..
    })) = item
      && let TsModuleName::Ident(id) = &namespace.id
      && let Some(TsNamespaceBody::TsModuleBlock(block)) = &namespace.body
    {
      let (member_types, member_values) = members.entry(id.sym.clone()).or_default();
      for child in &block.body {
        if let ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) = child {
          add_decl(&export.decl, member_types, member_values);
        }
      }
    }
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
        if import.is_type_only {
          types.insert(import.id.sym.clone());
        } else if let TsModuleRef::TsEntityName(name) = &import.module_ref {
          aliases.push((&import.id.sym, name));
        } else {
          values.insert(import.id.sym.clone());
        }
      }
      _ => {}
    }
  }
  types.retain(|name| !values.contains(name));
  // An alias of an erased namespace (or of another erased alias) has
  // no runtime initializer. A merged value declaration wins.
  loop {
    let count = types.len();
    for &(alias, name) in &aliases {
      let root = &entity_root(name).sym;
      let erased_member = matches!(name, TsEntityName::TsQualifiedName(q)
        if q.left.is_ident() && members.get(root).is_some_and(|(types, values)|
          types.contains(&q.right.sym) && !values.contains(&q.right.sym)));
      if (types.contains(root) || erased_member) && !values.contains(alias) {
        types.insert(alias.clone());
      }
    }
    if count == types.len() {
      return types;
    }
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
