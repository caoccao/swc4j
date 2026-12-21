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
use swc_common::Span;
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
fn is_instantiated_namespace(ts_module: &TsModuleDecl) -> bool {
  !ts_module.declare && ts_module.body.as_ref().is_some_and(is_instantiated_namespace_body)
}

fn declares_value(decl: &Decl) -> bool {
  match decl {
    Decl::TsInterface(_) | Decl::TsTypeAlias(_) => false,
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

fn is_instantiated_namespace_body(body: &TsNamespaceBody) -> bool {
  match body {
    TsNamespaceBody::TsModuleBlock(block) => block.body.iter().any(instantiates_namespace),
    TsNamespaceBody::TsNamespaceDecl(namespace) => is_instantiated_namespace_body(&namespace.body),
  }
}

type Key = (usize, Atom);

/// A namespace shares its exported members across declarations. Each block
/// also has private bindings and its own enclosing lexical scope.
struct Block {
  parent: usize,
  exports: usize,
}

#[derive(Default)]
struct Symbols {
  types: HashSet<Key>,
  type_imports: HashSet<Key>,
  class_scopes: HashSet<usize>,
  member_types: Vec<(Key, Span)>,
  unknown_statics: HashSet<usize>,
  values: HashSet<Key>,
  aliases: HashMap<Key, (usize, Vec<Atom>)>,
  namespaces: HashMap<Key, usize>,
  blocks: HashMap<usize, Block>,
  next_scope: usize,
}

impl Symbols {
  fn bindings(&mut self, scope: usize, decls: &[VarDeclarator]) {
    for declarator in decls {
      for id in find_pat_ids::<_, Ident>(&declarator.name) {
        self.values.insert((scope, id.sym));
      }
    }
  }

  /// A class and a merged namespace share the same runtime object. Only known static names can rule out a type-only member.
  fn class(&mut self, scope: usize, id: &Ident, class: &Class) {
    let name = (scope, id.sym.clone());
    self.values.insert(name.clone());
    let exports = self.exports(name);
    self.class_scopes.insert(exports);
    if class.super_class.is_some() {
      self.unknown_statics.insert(exports);
    }
    for member in &class.body {
      let key = match member {
        ClassMember::ClassProp(p) if p.is_static => &p.key,
        ClassMember::Method(m) if m.is_static => &m.key,
        ClassMember::AutoAccessor(a) if a.is_static => match &a.key {
          swc_ecma_ast::Key::Public(key) => key,
          _ => continue,
        },
        _ => continue,
      };
      let name = match key {
        PropName::Ident(id) => id.sym.clone(),
        PropName::Str(s) => s.value.to_atom_lossy().into_owned(),
        PropName::Computed(computed) => {
          if let Expr::Lit(Lit::Str(key)) = computed.expr.unwrap_parens() {
            self.values.insert((exports, key.value.to_atom_lossy().into_owned()));
            continue;
          }
          self.unknown_statics.insert(exports);
          continue;
        }
        _ => continue,
      };
      self.values.insert((exports, name));
    }
  }

  fn collect(&mut self, body: &[ModuleItem], block: usize, exports: usize, ambient: bool) {
    for item in body {
      let scope = match item {
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(_)) => exports,
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if import.is_export => exports,
        _ if ambient => exports,
        _ => block,
      };
      let decl = match item {
        ModuleItem::Stmt(Stmt::Decl(decl)) => decl,
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => &export.decl,
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => {
          match &export.decl {
            DefaultDecl::TsInterfaceDecl(interface) => {
              self.types.insert((scope, interface.id.sym.clone()));
            }
            DefaultDecl::Class(ClassExpr { ident: Some(id), class }) => self.class(scope, id, class),
            DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => {
              self.values.insert((scope, id.sym.clone()));
            }
            _ => {}
          }
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => {
          for specifier in &import.specifiers {
            let type_only =
              import.type_only || matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only);
            let key = (scope, specifier.local().sym.clone());
            if type_only {
              self.type_imports.insert(key.clone());
              self.types.insert(key);
            } else {
              self.values.insert(key);
            }
          }
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
          let key = (scope, import.id.sym.clone());
          if import.is_type_only {
            self.type_imports.insert(key.clone());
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
            self.aliases.insert(key, (block, target));
          } else {
            self.values.insert(key);
          }
          continue;
        }
        _ => continue,
      };
      match decl {
        Decl::TsInterface(interface) => self.declare_type(scope, &interface.id),
        Decl::TsTypeAlias(alias) => self.declare_type(scope, &alias.id),
        Decl::TsModule(namespace) => {
          if let TsModuleName::Ident(id) = &namespace.id {
            self.namespace(
              block,
              (scope, id.sym.clone()),
              namespace.body.as_ref(),
              ambient || namespace.declare,
            );
          }
        }
        Decl::Class(class) => self.class(scope, &class.ident, &class.class),
        Decl::Fn(function) => {
          self.values.insert((scope, function.ident.sym.clone()));
        }
        Decl::TsEnum(enumeration) => {
          self.values.insert((scope, enumeration.id.sym.clone()));
        }
        Decl::Var(var) => self.bindings(scope, &var.decls),
        Decl::Using(using) => self.bindings(scope, &using.decls),
      }
    }
  }

  fn declare_type(&mut self, scope: usize, id: &Ident) {
    let key = (scope, id.sym.clone());
    if scope != 0 {
      self.member_types.push((key.clone(), id.span));
    }
    self.types.insert(key);
  }

  fn exports(&mut self, name: Key) -> usize {
    *self.namespaces.entry(name).or_insert_with(|| {
      self.next_scope += 1;
      self.next_scope
    })
  }

  /// Only the first name of an alias is a lexical lookup. Subsequent
  /// segments must be exports of the resolved namespace.
  fn lookup(&self, mut block: usize, name: &Atom, qualified: bool) -> Key {
    while let Some(scope) = self.blocks.get(&block) {
      for id in [block, scope.exports] {
        let key = (id, name.clone());
        // Interfaces and type aliases do not shadow the namespace in A.x.
        if self.values.contains(&key)
          || self.aliases.contains_key(&key)
          || self.namespaces.contains_key(&key)
          || self.type_imports.contains(&key)
          || (!qualified && self.types.contains(&key))
        {
          return key;
        }
      }
      block = scope.parent;
    }
    (0, name.clone())
  }

  fn namespace(&mut self, parent: usize, name: Key, body: Option<&TsNamespaceBody>, ambient: bool) {
    // An ambient namespace emits no initializer, but may describe a real
    // external object. Its members are implicitly exported.
    if body.is_some_and(is_instantiated_namespace_body) {
      self.values.insert(name.clone());
    } else {
      self.types.insert(name.clone());
    }
    // Scope zero is the program. Allocate one export scope per merged
    // namespace and a fresh private scope for each declaration.
    let exports = self.exports(name);
    self.next_scope += 1;
    let block = self.next_scope;
    self.blocks.insert(block, Block { parent, exports });
    match body {
      Some(TsNamespaceBody::TsModuleBlock(body)) => self.collect(&body.body, block, exports, ambient),
      Some(TsNamespaceBody::TsNamespaceDecl(child)) => {
        self.namespace(
          block,
          (exports, child.id.sym.clone()),
          Some(&child.body),
          ambient || child.declare,
        );
      }
      None => {}
    }
  }

  /// Resolve an alias before following the caller's remaining members. A provisional value breaks cycles. Completed entries retain the namespace for subsequent lookups.
  fn resolve(&self, key: Key, cache: &mut HashMap<Key, Target>) -> Target {
    enum Step {
      Lookup(Key),
      Member(Atom),
      Finish(Key),
    }
    let mut steps = vec![Step::Lookup(key)];
    let mut result = Target::Value;
    while let Some(step) = steps.pop() {
      match step {
        Step::Lookup(key) => {
          result = if self.values.contains(&key) {
            self
              .namespaces
              .get(&key)
              .copied()
              .map_or(Target::Value, Target::Namespace)
          } else if let Some(&known) = cache.get(&key) {
            known
          } else if let Some((block, path)) = self.aliases.get(&key) {
            cache.insert(key.clone(), Target::Value);
            steps.push(Step::Finish(key));
            steps.extend(path[1..].iter().rev().cloned().map(Step::Member));
            steps.push(Step::Lookup(self.lookup(*block, &path[0], path.len() > 1)));
            continue;
          } else if self.types.contains(&key) && !self.unknown_statics.contains(&key.0) {
            Target::Type
          } else {
            Target::Value
          };
        }
        Step::Member(name) => {
          if let Target::Namespace(exports) = result {
            steps.push(Step::Lookup((exports, name)));
          }
        }
        Step::Finish(key) => {
          cache.insert(key, result);
        }
      }
    }
    result
  }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
  Type,
  Value,
  Namespace(usize),
}

/// Top-level type names and the interface or type alias declarations which overlap static class members in a merged namespace.
pub(crate) fn resolve_names(body: &[ModuleItem]) -> (HashSet<Atom>, HashSet<Span>) {
  let mut symbols = Symbols::default();
  symbols.collect(body, 0, 0, false);
  let mut hoisted = HoistedVars(vec![]);
  body.visit_with(&mut hoisted);
  symbols.values.extend(hoisted.0.into_iter().map(|id| (0, id.sym)));
  let mut cache = HashMap::new();
  let types = symbols
    .types
    .iter()
    .chain(symbols.aliases.keys())
    .filter(|key| key.0 == 0 && symbols.resolve((*key).clone(), &mut cache) == Target::Type)
    .map(|key| key.1.clone())
    .collect();
  if symbols.aliases.is_empty() {
    return (types, HashSet::new());
  }
  let merged = symbols
    .member_types
    .into_iter()
    .filter_map(|(key, span)| {
      (symbols.class_scopes.contains(&key.0)
        && (symbols.values.contains(&key) || symbols.unknown_statics.contains(&key.0)))
      .then_some(span)
    })
    .collect();
  (types, merged)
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

#[test]
fn test_alias_cache() {
  let key = |n: usize| (0, Atom::from(format!("T{n}")));
  for chained in [false, true] {
    let mut symbols = Symbols::default();
    symbols.types.insert(key(0));
    for n in 1..=4000 {
      let target = if chained { n - 1 } else { 0 };
      symbols.aliases.insert(key(n), (0, vec![key(target).1]));
    }
    let mut cache = HashMap::new();
    for n in (1..=4000).rev() {
      assert!(symbols.resolve(key(n), &mut cache) == Target::Type);
      if n == 4000 {
        assert_eq!(cache.len(), if chained { 4000 } else { 1 });
        // A completed target must be reusable without walking the chain again.
        if chained {
          symbols.aliases.clear();
        }
      }
    }
    assert_eq!(cache.len(), 4000);
  }
}
