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

/// Namespace blocks merge by qualified name. Keep aliases separate so a
/// type declaration cannot hide a value supplied by a later alias.
#[derive(Default)]
struct Symbols {
  types: HashSet<Vec<Atom>>,
  values: HashSet<Vec<Atom>>,
  aliases: HashMap<Vec<Atom>, Vec<Atom>>,
}

fn path(scope: &[Atom], name: &Atom) -> Vec<Atom> {
  let mut result = scope.to_vec();
  result.push(name.clone());
  result
}

impl Symbols {
  fn collect(&mut self, body: &[ModuleItem], scope: &[Atom], ambient: bool) {
    for item in body {
      let decl = match item {
        ModuleItem::Stmt(Stmt::Decl(decl)) if ambient || scope.is_empty() => decl,
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => &export.decl,
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => {
          match &export.decl {
            DefaultDecl::TsInterfaceDecl(interface) => {
              self.types.insert(path(scope, &interface.id.sym));
            }
            DefaultDecl::Class(ClassExpr { ident: Some(id), .. }) | DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => {
              self.values.insert(path(scope, &id.sym));
            }
            _ => {}
          }
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => {
          for specifier in &import.specifiers {
            let type_only =
              import.type_only || matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only);
            let names = if type_only { &mut self.types } else { &mut self.values };
            names.insert(path(scope, &specifier.local().sym));
          }
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import))
          if scope.is_empty() || ambient || import.is_export =>
        {
          let key = path(scope, &import.id.sym);
          if import.is_type_only {
            self.types.insert(key);
          } else if let TsModuleRef::TsEntityName(name) = &import.module_ref {
            let mut target = vec![];
            let mut name = name;
            while let TsEntityName::TsQualifiedName(q) = name {
              target.push(q.right.sym.clone());
              name = &q.left;
            }
            target.push(entity_root(name).sym.clone());
            target.reverse();
            self.aliases.insert(key, target);
          } else {
            self.values.insert(key);
          }
          continue;
        }
        _ => continue,
      };
      match decl {
        Decl::TsInterface(interface) => {
          self.types.insert(path(scope, &interface.id.sym));
        }
        Decl::TsTypeAlias(alias) => {
          self.types.insert(path(scope, &alias.id.sym));
        }
        Decl::TsModule(namespace) => {
          if let TsModuleName::Ident(id) = &namespace.id {
            self.namespace(
              path(scope, &id.sym),
              namespace.body.as_ref(),
              ambient || namespace.declare,
            );
          }
        }
        Decl::Class(class) => {
          self.values.insert(path(scope, &class.ident.sym));
        }
        Decl::Fn(function) => {
          self.values.insert(path(scope, &function.ident.sym));
        }
        Decl::TsEnum(enumeration) => {
          self.values.insert(path(scope, &enumeration.id.sym));
        }
        Decl::Var(var) => self.bindings(scope, &var.decls),
        Decl::Using(using) => self.bindings(scope, &using.decls),
      }
    }
  }

  fn bindings(&mut self, scope: &[Atom], decls: &[VarDeclarator]) {
    for declarator in decls {
      for id in find_pat_ids::<_, Ident>(&declarator.name) {
        self.values.insert(path(scope, &id.sym));
      }
    }
  }

  fn namespace(&mut self, name: Vec<Atom>, body: Option<&TsNamespaceBody>, ambient: bool) {
    // An ambient namespace emits no initializer, but may describe a real
    // external object. Its members are implicitly exported.
    if body.is_some_and(is_instantiated_namespace_body) {
      self.values.insert(name.clone());
    } else {
      self.types.insert(name.clone());
    }
    match body {
      Some(TsNamespaceBody::TsModuleBlock(block)) => self.collect(&block.body, &name, ambient),
      Some(TsNamespaceBody::TsNamespaceDecl(child)) => {
        self.namespace(path(&name, &child.id.sym), Some(&child.body), ambient || child.declare);
      }
      None => {}
    }
  }

  /// Follow aliases at any segment, including aliases of whole namespaces.
  /// Only erase proven types. Unknown external members and cycles are not
  /// evidence that a name has no value.
  fn is_type(&self, name: &Atom) -> bool {
    let mut pending = vec![name.clone()];
    let mut prefix = vec![];
    let mut seen = HashSet::new();
    while let Some(part) = pending.pop() {
      prefix.push(part);
      if self.values.contains(&prefix) {
        continue;
      }
      if let Some(target) = self.aliases.get(&prefix) {
        if !seen.insert(prefix.clone()) {
          return false;
        }
        prefix.pop();
        while !prefix.is_empty() {
          let root = path(&prefix, &target[0]);
          if self.types.contains(&root) || self.values.contains(&root) || self.aliases.contains_key(&root) {
            break;
          }
          prefix.pop();
        }
        pending.extend(target.iter().rev().cloned());
      } else {
        return self.types.contains(&prefix);
      }
    }
    false
  }
}

/// Top-level names that have no runtime representation after merging.
pub(crate) fn type_only_names(body: &[ModuleItem]) -> HashSet<Atom> {
  let mut symbols = Symbols::default();
  symbols.collect(body, &[], false);
  let mut hoisted = HoistedVars(vec![]);
  body.visit_with(&mut hoisted);
  symbols.values.extend(hoisted.0.into_iter().map(|id| vec![id.sym]));
  symbols
    .types
    .iter()
    .chain(symbols.aliases.keys())
    .filter(|key| key.len() == 1 && symbols.is_type(&key[0]))
    .map(|key| key[0].clone())
    .collect()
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
