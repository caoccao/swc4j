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
use swc_common::{Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{find_pat_ids, number::ToJsString};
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

#[derive(Clone)]
enum PropertyKey {
  String(Atom),
  Symbol,
}

#[derive(Default)]
pub(crate) struct ResolvedNames {
  pub types: HashSet<Atom>,
  pub merged_types: HashSet<Span>,
  pub properties: NamespaceProperties,
}

/// Associate each physical block with the shared receiver of its namespace, including dotted declarations.
#[derive(Default)]
pub(crate) struct NamespaceProperties {
  blocks: HashMap<Span, usize>,
  constructors: HashSet<usize>,
  inherited_accessors: HashSet<Key>,
}

impl NamespaceProperties {
  pub fn needs_descriptor(&self, block: Span, name: &Atom) -> bool {
    name == "__proto__"
      || self.blocks.get(&block).is_some_and(|&scope| {
        (self.constructors.contains(&scope) && matches!(name.as_str(), "name" | "length" | "caller" | "arguments"))
          || self.inherited_accessors.contains(&(scope, name.clone()))
      })
  }
}

#[derive(Default)]
struct Symbols {
  unresolved: SyntaxContext,
  types: HashSet<Key>,
  type_imports: HashSet<Key>,
  classes: HashMap<Key, usize>,
  bases: HashMap<usize, usize>,
  accessors: HashSet<Key>,
  accessor_names: HashSet<Atom>,
  unknown_bases: HashSet<usize>,
  member_constants: HashMap<Key, PropertyKey>,
  receivers: HashSet<Id>,
  block_scopes: HashMap<Span, usize>,
  properties: NamespaceProperties,
  constants: HashMap<Id, PropertyKey>,
  functions: HashSet<usize>,
  static_members: HashSet<Key>,
  member_types: Vec<(Key, Span)>,
  unknown_statics: HashSet<usize>,
  values: HashSet<Key>,
  aliases: HashMap<Key, (usize, Vec<Atom>, Span)>,
  namespaces: HashMap<Key, usize>,
  blocks: HashMap<usize, Block>,
  next_scope: usize,
}

/// TypeScript's transparent wrappers never change the runtime receiver or key.
fn value_expr(mut expr: &Expr) -> &Expr {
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

/// Inspect writes after collecting declarations, without crossing into a deferred execution scope.
struct Writes<'a> {
  symbols: &'a mut Symbols,
  block: usize,
}

impl Visit for Writes<'_> {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}

  fn visit_assign_expr(&mut self, assign: &AssignExpr) {
    if let AssignTarget::Simple(SimpleAssignTarget::Member(member)) = &assign.left
      && let Some((id, receiver)) = self.symbols.expression_key(self.block, &member.obj)
      // A block-local declaration may have the same spelling as a namespace receiver.
      && (self.symbols.receivers.contains(&id.to_id()) || id.ctxt == self.symbols.unresolved)
      && let Some(&scope) = self.symbols.namespaces.get(&receiver)
      && self.symbols.functions.contains(&scope)
      && let Some(name) = self.symbols.member_name(self.block, &member.prop)
    {
      self.symbols.static_members.insert((scope, name));
    }
    assign.visit_children_with(self);
  }

  fn visit_class(&mut self, _: &Class) {}

  fn visit_function(&mut self, _: &Function) {}

  fn visit_getter_prop(&mut self, _: &GetterProp) {}

  fn visit_setter_prop(&mut self, _: &SetterProp) {}

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    if let Some(&block) = self.symbols.block_scopes.get(&body.span) {
      let parent = std::mem::replace(&mut self.block, block);
      body.visit_children_with(self);
      self.block = parent;
    }
  }
}

impl Symbols {
  fn bindings(&mut self, scope: usize, decls: &[VarDeclarator]) {
    for declarator in decls {
      for id in find_pat_ids::<_, Ident>(&declarator.name) {
        self.values.insert((scope, id.sym));
      }
    }
  }

  /// A class and a merged namespace share the same runtime object.
  fn class(&mut self, block: usize, scope: usize, id: &Ident, class: &Class) {
    let exports = self.value_scope(scope, id);
    self.properties.constructors.insert(exports);
    self.classes.insert((scope, id.sym.clone()), exports);
    self.static_members.insert((exports, "prototype".into()));
    if let Some(base) = class.super_class.as_deref()
      && !matches!(value_expr(base), Expr::Lit(Lit::Null(_)))
    {
      if let Some((_, key)) = self.expression_key(block, base)
        && let Some(&parent) = self.classes.get(&key)
      {
        self.bases.insert(exports, parent);
        if self.unknown_bases.contains(&parent) {
          self.unknown_bases.insert(exports);
        }
      } else {
        self.unknown_bases.insert(exports);
        self.unknown_statics.insert(exports);
      }
    }
    for member in &class.body {
      let key = match member {
        ClassMember::ClassProp(p) if p.is_static && !p.declare && !p.is_abstract => &p.key,
        ClassMember::Method(m) if m.is_static && m.function.body.is_some() => &m.key,
        ClassMember::AutoAccessor(a) if a.is_static => match &a.key {
          swc_ecma_ast::Key::Public(key) => key,
          _ => continue,
        },
        _ => continue,
      };
      let name = match key {
        PropName::Ident(id) => id.sym.clone(),
        PropName::Str(s) => s.value.to_atom_lossy().into_owned(),
        PropName::Computed(computed) => match self.property_name(block, &computed.expr) {
          Some(PropertyKey::String(name)) => name,
          Some(PropertyKey::Symbol) => continue,
          None => {
            self.unknown_statics.insert(exports);
            continue;
          }
        },
        PropName::Num(n) => n.value.to_js_string().into(),
        PropName::BigInt(n) => n.value.to_string().into(),
      };
      let key = (exports, name);
      if matches!(member, ClassMember::Method(m) if m.kind != MethodKind::Method)
        || matches!(member, ClassMember::AutoAccessor(_))
      {
        self.accessor_names.insert(key.1.clone());
        self.accessors.insert(key.clone());
      } else if let ClassMember::ClassProp(prop) = member
        && prop.readonly
        && let Some(value) = prop.value.as_deref().and_then(|expr| self.property_name(block, expr))
      {
        self.member_constants.insert(key.clone(), value);
      }
      self.static_members.insert(key);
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
            DefaultDecl::Class(ClassExpr { ident: Some(id), class }) => self.class(block, scope, id, class),
            DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => {
              self.function(scope, id);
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
            // Capture the class identity now, without following forward references or cyclic aliases.
            if let Some(base) = self.path_key(block, &target[0], target[1..].iter().cloned())
              && let Some(&class) = self.classes.get(&base)
            {
              self.classes.insert(key.clone(), class);
            }
            self.aliases.insert(key, (block, target, import.id.span));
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
            self.receivers.insert(id.to_id());
            if scope != 0 && !namespace.declare && !is_instantiated_namespace(namespace) {
              self.member_types.push(((scope, id.sym.clone()), id.span));
            }
            self.namespace(
              block,
              (scope, id.sym.clone()),
              namespace.body.as_ref(),
              ambient || namespace.declare,
            );
          }
        }
        Decl::Class(class) => self.class(block, scope, &class.ident, &class.class),
        Decl::Fn(function) => {
          self.function(scope, &function.ident);
        }
        Decl::TsEnum(enumeration) => {
          let owner = self.value_scope(scope, &enumeration.id);
          for member in &enumeration.members {
            if let Some(key) = member.init.as_deref().and_then(|expr| self.property_name(block, expr)) {
              let name = match &member.id {
                TsEnumMemberId::Ident(id) => id.sym.clone(),
                TsEnumMemberId::Str(s) => s.value.to_atom_lossy().into_owned(),
              };
              self.member_constants.insert((owner, name), key);
            }
          }
        }
        Decl::Var(var) => {
          self.bindings(scope, &var.decls);
          for decl in &var.decls {
            let (Pat::Ident(id), Some(init)) = (&decl.name, decl.init.as_deref()) else {
              continue;
            };
            if matches!(value_expr(init), Expr::Fn(_) | Expr::Arrow(_)) {
              self.function(scope, id);
            } else if var.kind == VarDeclKind::Const {
              if let Some(name) = self.property_name(block, init) {
                self.member_constants.insert((scope, id.sym.clone()), name.clone());
                self.constants.insert(id.to_id(), name);
              } else if let Expr::Class(expr) = value_expr(init) {
                self.class(block, scope, id, &expr.class);
              } else if let Expr::TsConstAssertion(assertion) = init.unwrap_parens()
                && let Expr::Object(object) = value_expr(&assertion.expr)
              {
                self.readonly_object(block, scope, id, object);
              } else if let Some((_, key)) = self.expression_key(block, init)
                && let Some(&class) = self.classes.get(&key)
              {
                self.classes.insert((scope, id.sym.clone()), class);
              }
            }
          }
        }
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

  fn expression_key<'a>(&self, block: usize, expr: &'a Expr) -> Option<(&'a Ident, Key)> {
    let mut expr = value_expr(expr);
    let mut path = vec![];
    while let Expr::Member(member) = expr {
      path.push(self.member_name(block, &member.prop)?);
      expr = value_expr(&member.obj);
    }
    let id = expr.as_ident()?;
    let key = self.path_key(block, &id.sym, path.into_iter().rev())?;
    Some((id, key))
  }

  fn function(&mut self, scope: usize, id: &Ident) {
    self.receivers.insert(id.to_id());
    let exports = self.value_scope(scope, id);
    self.functions.insert(exports);
    self.properties.constructors.insert(exports);
  }

  /// Only a concrete class member can block a base accessor throughout execution. A namespace export may be ambient or initialized later.
  fn inherited_accessor(&self, key: &Key, cache: &mut HashMap<Key, bool>) -> bool {
    if self.static_members.contains(key) {
      return false;
    }
    if self.unknown_bases.contains(&key.0) {
      return true;
    }
    if !self.accessor_names.contains(&key.1) {
      return false;
    }
    let mut scope = key.0;
    let mut path = vec![];
    let result = loop {
      let Some(&base) = self.bases.get(&scope) else {
        break false;
      };
      let base_key = (base, key.1.clone());
      if self.static_members.contains(&base_key) {
        break self.accessors.contains(&base_key);
      }
      if let Some(&found) = cache.get(&base_key) {
        break found;
      }
      // A provisional entry also bounds cycles in malformed input.
      cache.insert(base_key.clone(), false);
      path.push(base_key);
      scope = base;
    };
    for key in path {
      cache.insert(key, result);
    }
    result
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

  fn member_name(&self, block: usize, prop: &MemberProp) -> Option<Atom> {
    match prop {
      MemberProp::Ident(name) => Some(name.sym.clone()),
      MemberProp::Computed(key) => match self.property_name(block, &key.expr)? {
        PropertyKey::String(name) => Some(name),
        PropertyKey::Symbol => None,
      },
      _ => None,
    }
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
      Some(TsNamespaceBody::TsModuleBlock(body)) => {
        self.properties.blocks.insert(body.span, exports);
        self.block_scopes.insert(body.span, block);
        self.collect(&body.body, block, exports, ambient);
      }
      Some(TsNamespaceBody::TsNamespaceDecl(child)) => {
        if !child.declare && !is_instantiated_namespace_body(&child.body) {
          self.member_types.push(((exports, child.id.sym.clone()), child.id.span));
        }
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

  fn path_key(&self, block: usize, root: &Atom, path: impl Iterator<Item = Atom>) -> Option<Key> {
    let mut key = self.lookup(block, root, true);
    for name in path {
      key = (*self.namespaces.get(&key)?, name);
    }
    Some(key)
  }

  fn property_name(&self, block: usize, expr: &Expr) -> Option<PropertyKey> {
    let global = |expr: &Expr, name: &str| matches!(value_expr(expr), Expr::Ident(id) if id.sym == name && id.ctxt == self.unresolved);
    let symbol = |expr: &Expr| {
      global(expr, "Symbol")
        || matches!(value_expr(expr), Expr::Member(m) if global(&m.obj, "globalThis") && m.prop.as_ident().is_some_and(|id| id.sym == "Symbol"))
    };
    let name = match value_expr(expr) {
      Expr::Lit(Lit::Str(key)) => key.value.to_atom_lossy().into_owned(),
      Expr::Lit(Lit::Num(key)) => key.value.to_js_string().into(),
      Expr::Lit(Lit::BigInt(key)) => key.value.to_string().into(),
      Expr::Unary(unary) => match (unary.op, value_expr(&unary.arg)) {
        (UnaryOp::Minus, Expr::Lit(Lit::Num(key))) => (-key.value).to_js_string().into(),
        (UnaryOp::Minus, Expr::Lit(Lit::BigInt(key))) => (-&*key.value).to_string().into(),
        (UnaryOp::Plus, Expr::Lit(Lit::Num(key))) => key.value.to_js_string().into(),
        _ => return None,
      },
      Expr::Tpl(tpl) if tpl.exprs.is_empty() => tpl.quasis.first()?.cooked.as_ref()?.to_atom_lossy().into_owned(),
      Expr::Call(call) => {
        let callee = value_expr(call.callee.as_expr()?);
        let registered = matches!(callee, Expr::Member(member) if symbol(&member.obj) && member.prop.as_ident().is_some_and(|id| id.sym == "for"));
        return (symbol(callee) || registered).then_some(PropertyKey::Symbol);
      }
      Expr::Member(member)
        if symbol(&member.obj)
          && matches!(
            member.prop.as_ident()?.sym.as_str(),
            "asyncDispose"
              | "asyncIterator"
              | "dispose"
              | "hasInstance"
              | "isConcatSpreadable"
              | "iterator"
              | "match"
              | "matchAll"
              | "replace"
              | "search"
              | "species"
              | "split"
              | "toPrimitive"
              | "toStringTag"
              | "unscopables"
          ) =>
      {
        return Some(PropertyKey::Symbol);
      }
      Expr::Ident(id) => return self.constants.get(&id.to_id()).cloned(),
      Expr::Member(_) => {
        let (_, key) = self.expression_key(block, expr)?;
        return self.member_constants.get(&key).cloned();
      }
      _ => return None,
    };
    Some(PropertyKey::String(name))
  }

  fn readonly_object(&mut self, block: usize, scope: usize, id: &Ident, object: &ObjectLit) {
    // Read only literal data properties. A spread, computed override or accessor can change the value.
    let mut entries = HashMap::new();
    for prop in &object.props {
      let PropOrSpread::Prop(prop) = prop else { return };
      let Prop::KeyValue(pair) = &**prop else { return };
      let name = match &pair.key {
        PropName::Ident(id) => id.sym.clone(),
        PropName::Str(s) => s.value.to_atom_lossy().into_owned(),
        _ => return,
      };
      entries.insert(name, self.property_name(block, &pair.value));
    }
    let owner = self.exports((scope, id.sym.clone()));
    for (name, value) in entries {
      if let Some(value) = value {
        self.member_constants.insert((owner, name), value);
      }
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
          } else if let Some((block, path, _)) = self.aliases.get(&key) {
            cache.insert(key.clone(), Target::Value);
            steps.push(Step::Finish(key));
            steps.extend(path[1..].iter().rev().cloned().map(Step::Member));
            steps.push(Step::Lookup(self.lookup(*block, &path[0], path.len() > 1)));
            continue;
          } else if self.types.contains(&key) {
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

  fn value_scope(&mut self, scope: usize, id: &Ident) -> usize {
    let name = (scope, id.sym.clone());
    self.values.insert(name.clone());
    self.exports(name)
  }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
  Type,
  Value,
  Namespace(usize),
}

/// Top-level type names and the type declarations which overlap runtime members in a merged namespace.
pub(crate) fn resolve_names(body: &[ModuleItem], unresolved: SyntaxContext) -> ResolvedNames {
  let mut symbols = Symbols {
    unresolved,
    ..Default::default()
  };
  symbols.collect(body, 0, 0, false);
  let mut merged = HashSet::new();
  if !symbols.aliases.is_empty() {
    if !symbols.functions.is_empty() {
      body.visit_with(&mut Writes {
        symbols: &mut symbols,
        block: 0,
      });
    }
    for (key, span) in std::mem::take(&mut symbols.member_types) {
      // TypeScript resolves a qualified alias against own declarations. Inherited statics remain accessible through ordinary expressions.
      if symbols.unknown_statics.contains(&key.0) || symbols.static_members.contains(&key) {
        symbols.values.insert(key);
        merged.insert(span);
      }
    }
  }
  let mut hoisted = HoistedVars(vec![]);
  body.visit_with(&mut hoisted);
  symbols.values.extend(hoisted.0.into_iter().map(|id| (0, id.sym)));
  let mut cache = HashMap::new();
  if !symbols.accessors.is_empty() || !symbols.unknown_bases.is_empty() {
    let mut inherited = HashMap::new();
    for key in symbols.values.iter().chain(symbols.aliases.keys()) {
      if symbols.inherited_accessor(key, &mut inherited) && symbols.resolve(key.clone(), &mut cache) != Target::Type {
        symbols.properties.inherited_accessors.insert(key.clone());
      }
    }
  }
  let types = symbols
    .types
    .iter()
    .chain(symbols.aliases.keys())
    .filter(|key| key.0 == 0 && symbols.resolve((*key).clone(), &mut cache) == Target::Type)
    .map(|key| key.1.clone())
    .collect();
  // Erasing an overlapping namespace also hides its nested types from SWC. Keep aliases of those types erased, even alongside a live alias of the namespace itself.
  if !merged.is_empty() {
    for (key, (_, _, span)) in &symbols.aliases {
      if key.0 != 0 && symbols.resolve(key.clone(), &mut cache) == Target::Type {
        merged.insert(*span);
      }
    }
  }
  ResolvedNames {
    types,
    merged_types: merged,
    properties: symbols.properties,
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

#[test]
fn test_accessor_cache() {
  let mut symbols = Symbols::default();
  let name = Atom::from("x");
  symbols.accessor_names.insert(name.clone());
  symbols.accessors.insert((0, name.clone()));
  symbols.static_members.insert((0, name.clone()));
  for n in 1..=4000 {
    symbols.bases.insert(n, n - 1);
  }
  let mut cache = HashMap::new();
  for n in 0..4000 {
    assert!(!symbols.inherited_accessor(&(4000, format!("k{n}").into()), &mut cache));
  }
  // An unrelated name never enters the chain. A matching name visits each intermediate base once.
  assert!(cache.is_empty());
  assert!(symbols.inherited_accessor(&(4000, name.clone()), &mut cache));
  assert_eq!(cache.len(), 3999);
  symbols.bases.remove(&1);
  assert!(symbols.inherited_accessor(&(3000, name.clone()), &mut cache));
  symbols.static_members.insert((2000, name.clone()));
  assert!(!symbols.inherited_accessor(&(4000, name), &mut HashMap::new()));
}

#[test]
fn test_alias_cache() {
  let key = |n: usize| (0, Atom::from(format!("T{n}")));
  for chained in [false, true] {
    let mut symbols = Symbols::default();
    symbols.types.insert(key(0));
    for n in 1..=4000 {
      let target = if chained { n - 1 } else { 0 };
      symbols
        .aliases
        .insert(key(n), (0, vec![key(target).1], swc_common::DUMMY_SP));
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
