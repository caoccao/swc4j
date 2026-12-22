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
use swc_ecma_utils::{
  find_pat_ids,
  number::{JsNumber, ToJsString},
};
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

/// What is known about the value of an expression without running it. Anything
/// else is unknown.
#[derive(Clone, PartialEq)]
enum Constant {
  /// A global that leads to well-known symbols or freezes an object.
  Global(Atom),
  /// A literal is fixed if a mutable binding keeps its type, as after `as const`.
  Literal {
    value: Literal,
    fixed: bool,
  },
  /// The scope with the members of a namespace, an enum, a class, a function or an object literal.
  Object(usize),
  Symbol,
}

#[derive(Clone, PartialEq)]
enum Literal {
  BigInt(Atom),
  Number(f64),
  String(Atom),
}

impl Literal {
  fn text(&self) -> Atom {
    match self {
      Literal::BigInt(value) | Literal::String(value) => value.clone(),
      Literal::Number(value) => value.to_js_string().into(),
    }
  }
}

enum PropertyKey {
  String(Atom),
  Symbol,
}

/// The members of an object or array literal, or of their types. It is open if it can have others.
#[derive(Clone, Default)]
struct Members {
  names: HashMap<Atom, Option<Constant>>,
  open: bool,
}

impl Members {
  /// An unknown name or spread can replace every earlier member.
  fn invalidate(&mut self) {
    self.names.values_mut().for_each(|value| *value = None);
    self.open = true;
  }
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
  derived: HashSet<usize>,
  /// The static members, and whether they exist at runtime. The others only declare a type.
  statics: HashMap<Key, bool>,
}

impl NamespaceProperties {
  /// Whether an assignment might not create an own property. A base class can
  /// have a setter or a read-only property, also one installed at runtime.
  pub fn needs_descriptor(&self, block: Span, name: &Atom) -> bool {
    name == "__proto__"
      || self.blocks.get(&block).is_some_and(|&scope| {
        (self.constructors.contains(&scope) && matches!(name.as_str(), "name" | "length" | "caller" | "arguments"))
          || (self.derived.contains(&scope) && self.statics.get(&(scope, name.clone())) != Some(&true))
      })
  }
}

#[derive(Default)]
struct Symbols {
  unresolved: SyntaxContext,
  types: HashSet<Key>,
  type_imports: HashSet<Key>,
  /// The base class of a class, unless it is unknown.
  bases: HashMap<usize, usize>,
  constants: HashMap<Key, Constant>,
  /// The bindings of the program and its namespaces. Another binding of the same name is local to a block.
  declared: HashSet<Id>,
  /// The scope of the enum whose initializers are being read.
  enumeration: Option<usize>,
  locals: HashMap<Id, Constant>,
  objects: HashMap<usize, Members>,
  block_scopes: HashMap<Span, usize>,
  properties: NamespaceProperties,
  functions: HashSet<usize>,
  member_types: Vec<(Key, Span)>,
  unknown_statics: HashSet<usize>,
  values: HashSet<Key>,
  aliases: HashMap<Key, (usize, Vec<Atom>, Span)>,
  namespaces: HashMap<Key, usize>,
  blocks: HashMap<usize, Block>,
  next_scope: usize,
}

/// Longer text cannot be the name of a type, and repeated concatenation grows exponentially.
const MAX_KEY_LENGTH: usize = 1000;
/// A longer chain of base classes and a larger copy of an object are unknown, so that the work stays linear.
const MAX_BASES: usize = 100;
const MAX_COPIED_MEMBERS: usize = 100;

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
      && let Some(Constant::Object(scope)) = self.symbols.constant(self.block, &member.obj, false)
      && self.symbols.functions.contains(&scope)
    {
      let key = match &member.prop {
        MemberProp::Ident(name) => Some(PropertyKey::String(name.sym.clone())),
        MemberProp::Computed(key) => self.symbols.expression_key(self.block, &key.expr),
        MemberProp::PrivateName(_) => Some(PropertyKey::Symbol),
      };
      match key {
        Some(PropertyKey::String(name)) => {
          self.symbols.properties.statics.insert((scope, name), true);
        }
        Some(PropertyKey::Symbol) => {}
        // TypeScript only accepts a literal or a unique symbol here, so an unknown key can be any name.
        None if is_entity_name(&member.obj) => {
          self.symbols.unknown_statics.insert(scope);
        }
        // A cast allows any key, which declares nothing.
        None => {}
      }
    }
    assign.visit_children_with(self);
  }

  fn visit_class(&mut self, _: &Class) {}

  fn visit_decl(&mut self, decl: &Decl) {
    decl.visit_children_with(self);
    // The declarations of the program and its namespaces are already collected.
    match decl {
      Decl::Class(class) if !self.symbols.declared.contains(&class.ident.to_id()) => {
        let scope = self.symbols.new_scope();
        self.symbols.class(self.block, scope, &class.class);
        self.symbols.locals.insert(class.ident.to_id(), Constant::Object(scope));
      }
      Decl::TsEnum(enumeration) if !self.symbols.declared.contains(&enumeration.id.to_id()) => {
        let scope = self.symbols.new_scope();
        self.symbols.enumeration(self.block, scope, enumeration);
        self
          .symbols
          .locals
          .insert(enumeration.id.to_id(), Constant::Object(scope));
      }
      _ => {}
    }
  }

  fn visit_for_of_stmt(&mut self, stmt: &ForOfStmt) {
    stmt.right.visit_with(self);
    if let ForHead::VarDecl(var) = &stmt.left {
      let element = self.symbols.element(self.block, &stmt.right);
      for decl in &var.decls {
        self.symbols.bind(
          self.block,
          None,
          &decl.name,
          element.clone(),
          var.kind == VarDeclKind::Const,
        );
      }
    }
    stmt.body.visit_with(self);
  }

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

  fn visit_var_decl(&mut self, var: &VarDecl) {
    var.visit_children_with(self);
    for decl in &var.decls {
      if !find_pat_ids::<_, Id>(&decl.name)
        .iter()
        .all(|id| self.symbols.declared.contains(id))
      {
        self
          .symbols
          .declarator(self.block, None, decl, var.kind == VarDeclKind::Const);
      }
    }
  }
}

impl Symbols {
  /// The members of an array literal are its indices.
  fn array(&mut self, block: usize, array: &ArrayLit, fixed: bool) -> Option<Constant> {
    let mut members = Members::default();
    for (index, element) in array.elems.iter().enumerate() {
      match element {
        Some(element) if element.spread.is_some() => {
          members.open = true;
          break;
        }
        Some(element) => {
          let value = self.member_value(block, &element.expr, fixed);
          members.names.insert(index.to_string().into(), value);
        }
        None => {}
      }
    }
    self.members(members)
  }

  /// Keep what is known about each name of a pattern. A scope collects the names of a program or a namespace, and other names are local to a block.
  fn bind(&mut self, block: usize, scope: Option<usize>, pat: &Pat, value: Option<Constant>, constant: bool) {
    match pat {
      Pat::Array(array) => {
        for (index, pat) in array.elems.iter().enumerate() {
          let value = value.as_ref();
          match pat {
            Some(Pat::Rest(rest)) => {
              let value = value.and_then(|value| {
                self.copy_members(value, |name| {
                  let position = name.parse::<usize>().ok()?.checked_sub(index)?;
                  Some(position.to_string().into())
                })
              });
              self.bind(block, scope, &rest.arg, value, constant);
            }
            Some(pat) => {
              let value = value.and_then(|value| self.member(value, &index.to_string().into()));
              self.bind(block, scope, pat, value, constant);
            }
            None => {}
          }
        }
      }
      Pat::Assign(assign) => self.bind(block, scope, &assign.left, value, constant),
      Pat::Ident(id) => self.bind_name(block, scope, id, value, constant),
      Pat::Object(object) => {
        let value = value.as_ref();
        let mut names = HashSet::new();
        for prop in &object.props {
          match prop {
            ObjectPatProp::Assign(assign) => {
              let name = &assign.key.sym;
              let value = value.and_then(|value| self.member(value, name));
              names.insert(name.clone());
              self.bind_name(block, scope, &assign.key, value, constant);
            }
            ObjectPatProp::KeyValue(pair) => {
              let name = self.property_key(block, &pair.key);
              let value = match (value, name) {
                (Some(value), Some(PropertyKey::String(name))) => {
                  let value = self.member(value, &name);
                  names.insert(name);
                  value
                }
                _ => None,
              };
              self.bind(block, scope, &pair.value, value, constant);
            }
            ObjectPatProp::Rest(rest) => {
              let value =
                value.and_then(|value| self.copy_members(value, |name| (!names.contains(name)).then(|| name.clone())));
              self.bind(block, scope, &rest.arg, value, constant);
            }
          }
        }
      }
      Pat::Expr(_) | Pat::Invalid(_) | Pat::Rest(_) => {}
    }
  }

  /// A mutable binding can only change to a value of its type.
  fn bind_name(
    &mut self,
    block: usize,
    scope: Option<usize>,
    id: &BindingIdent,
    value: Option<Constant>,
    constant: bool,
  ) {
    let annotation = id.type_ann.as_deref();
    let value = annotation
      .and_then(|annotation| self.type_constant(block, &annotation.type_ann))
      .or_else(|| {
        value.filter(|value| match value {
          Constant::Literal { fixed, .. } => constant || (*fixed && annotation.is_none()),
          _ => annotation.is_none(),
        })
      });
    let Some(value) = value else { return };
    if let Some(scope) = scope {
      self.constants.insert((scope, id.sym.clone()), value);
    } else {
      self.locals.insert(id.to_id(), value);
    }
  }

  fn bindings(&mut self, scope: usize, decls: &[VarDeclarator]) {
    for declarator in decls {
      for id in find_pat_ids::<_, Ident>(&declarator.name) {
        self.declared.insert(id.to_id());
        self.values.insert((scope, id.sym));
      }
    }
  }

  /// A class and a merged namespace share the same runtime object.
  fn class(&mut self, block: usize, scope: usize, class: &Class) {
    self.properties.constructors.insert(scope);
    self.properties.statics.insert((scope, "prototype".into()), true);
    if let Some(base) = class.super_class.as_deref()
      && !matches!(value_expr(base), Expr::Lit(Lit::Null(_)))
    {
      self.properties.derived.insert(scope);
      if let Some(Constant::Object(parent)) = self.constant(block, base, false) {
        self.bases.insert(scope, parent);
      }
    }
    for member in &class.body {
      // A declared property has a value, but emits nothing that hides an inherited one.
      let (key, runtime) = match member {
        ClassMember::AutoAccessor(accessor) if accessor.is_static => match &accessor.key {
          swc_ecma_ast::Key::Public(key) => (key, true),
          swc_ecma_ast::Key::Private(_) => continue,
        },
        ClassMember::ClassProp(prop) if prop.is_static && !prop.is_abstract => (&prop.key, !prop.declare),
        ClassMember::Method(method) if method.is_static => (&method.key, method.function.body.is_some()),
        _ => continue,
      };
      let name = match self.property_key(block, key) {
        Some(PropertyKey::String(name)) => name,
        Some(PropertyKey::Symbol) => continue,
        None => {
          self.unknown_statics.insert(scope);
          continue;
        }
      };
      let (annotation, value, readonly) = match member {
        ClassMember::AutoAccessor(accessor) => (&accessor.type_ann, accessor.value.as_deref(), false),
        ClassMember::ClassProp(prop) => (&prop.type_ann, prop.value.as_deref(), prop.readonly),
        ClassMember::Method(method) if method.kind == MethodKind::Getter => (&method.function.return_type, None, false),
        _ => (&None, None, false),
      };
      let value = match annotation {
        Some(annotation) => self.type_constant(block, &annotation.type_ann).or_else(|| {
          let value = value.filter(|_| readonly)?;
          self
            .constant(block, value, false)
            .filter(|value| matches!(value, Constant::Literal { .. }))
        }),
        None => value.and_then(|value| {
          if readonly {
            self.constant(block, value, false)
          } else {
            self.member_value(block, value, false)
          }
        }),
      };
      let key = (scope, name);
      if let Some(value) = value {
        self.constants.insert(key.clone(), value);
      }
      *self.properties.statics.entry(key).or_default() |= runtime;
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
            DefaultDecl::Class(ClassExpr { ident: Some(id), class }) => {
              let exports = self.value_scope(scope, id);
              self.class(block, exports, class);
            }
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
            self.declared.insert(specifier.local().to_id());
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
          self.declared.insert(import.id.to_id());
          if import.is_type_only {
            self.type_imports.insert(key.clone());
            self.types.insert(key);
          } else if let TsModuleRef::TsEntityName(name) = &import.module_ref {
            // Read the target now, without following forward references or cyclic aliases.
            if let Some(value) = self.entity(block, name) {
              self.constants.insert(key.clone(), value);
            }
            let mut target = vec![];
            let mut name = name;
            while let TsEntityName::TsQualifiedName(q) = name {
              target.push(q.right.sym.clone());
              name = &q.left;
            }
            target.push(entity_root(name).sym.clone());
            target.reverse();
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
            self.declared.insert(id.to_id());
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
        Decl::Class(class) => {
          let exports = self.value_scope(scope, &class.ident);
          self.class(block, exports, &class.class);
        }
        Decl::Fn(function) => {
          self.function(scope, &function.ident);
        }
        Decl::TsEnum(enumeration) => {
          let owner = self.value_scope(scope, &enumeration.id);
          self.enumeration(block, owner, enumeration);
        }
        Decl::Var(var) => {
          self.bindings(scope, &var.decls);
          for decl in &var.decls {
            if let (Pat::Ident(id), Some(init)) = (&decl.name, decl.init.as_deref())
              && matches!(value_expr(init), Expr::Fn(_) | Expr::Arrow(_))
            {
              self.function(scope, id);
            } else {
              self.declarator(block, Some(scope), decl, var.kind == VarDeclKind::Const);
            }
          }
        }
        Decl::Using(using) => self.bindings(scope, &using.decls),
      }
    }
  }

  /// Read an expression without running any code. In a const context, literals keep their types.
  fn constant(&mut self, block: usize, mut expr: &Expr, mut fixed: bool) -> Option<Constant> {
    loop {
      expr = match expr {
        Expr::TsConstAssertion(e) => {
          fixed = true;
          &e.expr
        }
        Expr::TsAs(TsAsExpr { expr, type_ann, .. }) | Expr::TsTypeAssertion(TsTypeAssertion { expr, type_ann, .. }) => {
          if let Some(value) = self.type_constant(block, type_ann) {
            return Some(value);
          }
          expr
        }
        Expr::Paren(e) => &e.expr,
        Expr::TsInstantiation(e) => &e.expr,
        Expr::TsNonNull(e) => &e.expr,
        Expr::TsSatisfies(e) => &e.expr,
        _ => break,
      };
    }
    let value = match expr {
      Expr::Array(array) => return self.array(block, array, fixed),
      Expr::Bin(_) => {
        // A long concatenation nests on the left.
        let mut operands = vec![];
        while let Expr::Bin(BinExpr { op, left, right, .. }) = value_expr(expr) {
          operands.push((*op, right));
          expr = left;
        }
        let mut value = self.literal(block, expr)?;
        for (op, operand) in operands.into_iter().rev() {
          value = binary(op, value, self.literal(block, operand)?)?;
        }
        value
      }
      Expr::Call(call) => {
        let Expr::Member(callee) = value_expr(call.callee.as_expr()?) else {
          return match self.constant(block, call.callee.as_expr()?, false)? {
            Constant::Global(name) if name == "Symbol" => Some(Constant::Symbol),
            _ => None,
          };
        };
        let Constant::Global(object) = self.constant(block, &callee.obj, false)? else {
          return None;
        };
        return match (
          object.as_str(),
          callee.prop.as_ident()?.sym.as_str(),
          call.args.as_slice(),
        ) {
          ("Object", "freeze", [ExprOrSpread { spread: None, expr }]) => self.constant(block, expr, true),
          ("Symbol", "for", _) => Some(Constant::Symbol),
          ("globalThis", "Symbol", _) => Some(Constant::Symbol),
          _ => None,
        };
      }
      Expr::Class(class) => {
        let scope = self.new_scope();
        self.class(block, scope, &class.class);
        return Some(Constant::Object(scope));
      }
      Expr::Ident(id) => {
        return match self.ident(block, id)? {
          Constant::Literal { value, fixed: known } => Some(Constant::Literal {
            value,
            fixed: known || fixed,
          }),
          value => Some(value),
        };
      }
      Expr::Lit(Lit::BigInt(value)) => Literal::BigInt(value.value.to_string().into()),
      Expr::Lit(Lit::Num(value)) => Literal::Number(value.value),
      Expr::Lit(Lit::Str(value)) => Literal::String(value.value.to_atom_lossy().into_owned()),
      Expr::Member(_) => {
        let mut path = vec![];
        while let Expr::Member(member) = value_expr(expr) {
          path.push(&member.prop);
          expr = &member.obj;
        }
        let mut value = self.constant(block, expr, false)?;
        for prop in path.into_iter().rev() {
          let name = match prop {
            MemberProp::Ident(name) => name.sym.clone(),
            MemberProp::Computed(key) => match self.expression_key(block, &key.expr)? {
              PropertyKey::String(name) => name,
              PropertyKey::Symbol => return None,
            },
            MemberProp::PrivateName(_) => return None,
          };
          value = self.member(&value, &name)?;
        }
        return Some(value);
      }
      Expr::Object(object) => return self.object(block, object, fixed),
      Expr::Tpl(template) => {
        let mut parts = vec![];
        for (index, quasi) in template.quasis.iter().enumerate() {
          parts.push(quasi.cooked.as_ref()?.to_atom_lossy().into_owned());
          if let Some(expr) = template.exprs.get(index) {
            parts.push(self.literal(block, expr)?.text());
          }
        }
        concatenate(parts)?
      }
      Expr::Unary(unary) => match (unary.op, self.literal(block, &unary.arg)?) {
        (UnaryOp::Minus, Literal::Number(value)) => Literal::Number(-value),
        (UnaryOp::Minus, Literal::BigInt(value)) => Literal::BigInt(match value.strip_prefix('-') {
          Some(value) => value.into(),
          None if value == "0" => value,
          None => format!("-{value}").into(),
        }),
        (UnaryOp::Plus, value @ Literal::Number(_)) => value,
        (UnaryOp::Tilde, Literal::Number(value)) => Literal::Number(*!JsNumber::from(value)),
        _ => return None,
      },
      _ => return None,
    };
    Some(Constant::Literal { value, fixed })
  }

  /// Copy the members of an object for a spread or a rest element.
  fn copy_members(&mut self, value: &Constant, rename: impl Fn(&Atom) -> Option<Atom>) -> Option<Constant> {
    let Constant::Object(scope) = value else { return None };
    let source = self
      .objects
      .get(scope)
      .filter(|members| members.names.len() <= MAX_COPIED_MEMBERS)?;
    let members = Members {
      names: source
        .names
        .iter()
        .filter_map(|(name, value)| Some((rename(name)?, value.clone())))
        .collect(),
      open: source.open,
    };
    self.members(members)
  }

  fn declarator(&mut self, block: usize, scope: Option<usize>, decl: &VarDeclarator, constant: bool) {
    let value = decl.init.as_deref().and_then(|init| self.constant(block, init, false));
    self.bind(block, scope, &decl.name, value, constant);
  }

  fn declare_type(&mut self, scope: usize, id: &Ident) {
    let key = (scope, id.sym.clone());
    if scope != 0 {
      self.member_types.push((key.clone(), id.span));
    }
    self.types.insert(key);
  }

  /// The value of each iteration over an array whose elements are all the same.
  fn element(&mut self, block: usize, array: &Expr) -> Option<Constant> {
    let Constant::Object(scope) = self.constant(block, array, false)? else {
      return None;
    };
    let members = self.objects.get(&scope).filter(|members| !members.open)?;
    let mut values = members.names.values();
    let first = values.next()?.as_ref()?;
    values
      .all(|value| value.as_ref().is_some_and(|value| self.is_same(value, first)))
      .then(|| first.clone())
  }

  fn entity(&mut self, block: usize, name: &TsEntityName) -> Option<Constant> {
    let mut path = vec![];
    let mut name = name;
    while let TsEntityName::TsQualifiedName(qualified) = name {
      path.push(&qualified.right.sym);
      name = &qualified.left;
    }
    let mut value = self.ident(block, entity_root(name))?;
    for name in path.into_iter().rev() {
      value = self.member(&value, name)?;
    }
    Some(value)
  }

  fn enumeration(&mut self, block: usize, scope: usize, enumeration: &TsEnumDecl) {
    let name = |member: &TsEnumMember| match &member.id {
      TsEnumMemberId::Ident(id) => id.sym.clone(),
      TsEnumMemberId::Str(s) => s.value.to_atom_lossy().into_owned(),
    };
    self
      .values
      .extend(enumeration.members.iter().map(|member| (scope, name(member))));
    let parent = self.enumeration.replace(scope);
    let mut next = Some(0.0);
    for member in &enumeration.members {
      let value = match member.init.as_deref() {
        Some(init) => self.literal(block, init),
        None => next.map(Literal::Number),
      };
      next = match value {
        Some(Literal::Number(value)) => Some(value + 1.0),
        _ => None,
      };
      if let Some(value) = value {
        self
          .constants
          .insert((scope, name(member)), Constant::Literal { value, fixed: false });
      }
    }
    self.enumeration = parent;
  }

  fn exports(&mut self, name: Key) -> usize {
    if let Some(&scope) = self.namespaces.get(&name) {
      return scope;
    }
    let scope = self.new_scope();
    self.namespaces.insert(name, scope);
    scope
  }

  fn expression_key(&mut self, block: usize, expr: &Expr) -> Option<PropertyKey> {
    match self.constant(block, expr, false)? {
      Constant::Literal { value, .. } => Some(PropertyKey::String(value.text())),
      Constant::Symbol => Some(PropertyKey::Symbol),
      _ => None,
    }
  }

  fn function(&mut self, scope: usize, id: &Ident) {
    let exports = self.value_scope(scope, id);
    self.functions.insert(exports);
    self.properties.constructors.insert(exports);
  }

  /// A binding of a block never falls back to another one of the same name. A
  /// name in a namespace can refer to an export of its other declarations,
  /// which SWC does not resolve.
  fn ident(&self, block: usize, id: &Ident) -> Option<Constant> {
    if let Some(scope) = self.enumeration {
      let key = (scope, id.sym.clone());
      if self.values.contains(&key) {
        return self.constants.get(&key).cloned();
      }
    }
    if id.ctxt != self.unresolved && !self.declared.contains(&id.to_id()) {
      return self.locals.get(&id.to_id()).cloned();
    }
    let key = self.lookup(block, &id.sym, true);
    if let Some(value) = self.constants.get(&key) {
      return Some(value.clone());
    }
    if let Some(&scope) = self.namespaces.get(&key) {
      return Some(Constant::Object(scope));
    }
    (matches!(id.sym.as_str(), "Object" | "Symbol" | "globalThis")
      && !self.values.contains(&key)
      && !self.aliases.contains_key(&key)
      && !self.type_imports.contains(&key))
    .then(|| Constant::Global(id.sym.clone()))
  }

  /// Object literals with the same members are interchangeable.
  fn is_same(&self, left: &Constant, right: &Constant) -> bool {
    if let (Constant::Object(left), Constant::Object(right)) = (left, right)
      && let (Some(left), Some(right)) = (self.objects.get(left), self.objects.get(right))
    {
      return left.open == right.open
        && left.names.len() == right.names.len()
        && left
          .names
          .iter()
          .all(|(name, value)| match (value, right.names.get(name)) {
            (Some(left), Some(Some(right))) => self.is_same(left, right),
            _ => false,
          });
    }
    left == right
  }

  fn literal(&mut self, block: usize, expr: &Expr) -> Option<Literal> {
    match self.constant(block, expr, false)? {
      Constant::Literal { value, .. } => Some(value),
      _ => None,
    }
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

  /// An ordinary read follows the prototype chain, unlike a qualified alias.
  fn member(&self, object: &Constant, name: &Atom) -> Option<Constant> {
    let mut scope = match object {
      Constant::Global(global) => {
        return match (global.as_str(), name.as_str()) {
          (
            "Symbol",
            "asyncDispose" | "asyncIterator" | "dispose" | "hasInstance" | "isConcatSpreadable" | "iterator" | "match"
            | "matchAll" | "replace" | "search" | "species" | "split" | "toPrimitive" | "toStringTag" | "unscopables",
          ) => Some(Constant::Symbol),
          ("globalThis", "Object" | "Symbol" | "globalThis") => Some(Constant::Global(name.clone())),
          _ => None,
        };
      }
      Constant::Object(scope) => *scope,
      _ => return None,
    };
    if let Some(members) = self.objects.get(&scope) {
      return members.names.get(name).cloned()?;
    }
    for _ in 0..MAX_BASES {
      let key = (scope, name.clone());
      if let Some(value) = self.constants.get(&key) {
        return Some(value.clone());
      }
      if let Some(&child) = self.namespaces.get(&key) {
        return Some(Constant::Object(child));
      }
      if self.values.contains(&key)
        || self.properties.statics.contains_key(&key)
        || self.unknown_statics.contains(&scope)
      {
        return None;
      }
      scope = *self.bases.get(&scope)?;
    }
    None
  }

  /// The value of a property that another assignment can replace with one of the same type.
  fn member_value(&mut self, block: usize, expr: &Expr, fixed: bool) -> Option<Constant> {
    self
      .constant(block, expr, fixed)
      .filter(|value| !matches!(value, Constant::Literal { fixed: false, .. }))
  }

  /// Most literals have no known member. Do not keep them.
  fn members(&mut self, members: Members) -> Option<Constant> {
    if !members.names.is_empty() && members.names.values().all(Option::is_none) {
      return None;
    }
    let scope = self.new_scope();
    self.objects.insert(scope, members);
    Some(Constant::Object(scope))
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
    let block = self.new_scope();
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

  fn new_scope(&mut self) -> usize {
    self.next_scope += 1;
    self.next_scope
  }

  /// Read the properties in order, because a later one replaces an earlier one.
  fn object(&mut self, block: usize, object: &ObjectLit, fixed: bool) -> Option<Constant> {
    let mut members = Members::default();
    for prop in &object.props {
      let prop = match prop {
        PropOrSpread::Prop(prop) => prop,
        PropOrSpread::Spread(spread) => {
          match self.constant(block, &spread.expr, fixed) {
            Some(Constant::Object(scope))
              if let Some(source) = self
                .objects
                .get(&scope)
                .filter(|source| source.names.len() <= MAX_COPIED_MEMBERS) =>
            {
              if source.open {
                members.invalidate();
              }
              members
                .names
                .extend(source.names.iter().map(|(name, value)| (name.clone(), value.clone())));
            }
            _ => members.invalidate(),
          }
          continue;
        }
      };
      let key = match &**prop {
        Prop::Shorthand(id) => Some(PropertyKey::String(id.sym.clone())),
        // This sets the prototype.
        Prop::KeyValue(KeyValueProp { key, .. }) if is_proto_name(key) => continue,
        Prop::KeyValue(KeyValueProp { key, .. })
        | Prop::Getter(GetterProp { key, .. })
        | Prop::Setter(SetterProp { key, .. })
        | Prop::Method(MethodProp { key, .. }) => self.property_key(block, key),
        Prop::Assign(_) => return None,
      };
      let name = match key {
        Some(PropertyKey::String(name)) => name,
        Some(PropertyKey::Symbol) => continue,
        None => {
          members.invalidate();
          continue;
        }
      };
      let value = match &**prop {
        Prop::Shorthand(id) => self.member_value(block, &Expr::Ident(id.clone()), fixed),
        Prop::KeyValue(pair) => self.member_value(block, &pair.value, fixed),
        // The declared type of a getter is enough. Never run it.
        Prop::Getter(getter) => getter
          .function
          .return_type
          .as_deref()
          .and_then(|annotation| self.type_constant(block, &annotation.type_ann)),
        Prop::Setter(_) => {
          members.names.entry(name).or_default();
          continue;
        }
        _ => None,
      };
      members.names.insert(name, value);
    }
    self.members(members)
  }

  fn property_key(&mut self, block: usize, key: &PropName) -> Option<PropertyKey> {
    Some(PropertyKey::String(match key {
      PropName::BigInt(value) => value.value.to_string().into(),
      PropName::Computed(computed) => return self.expression_key(block, &computed.expr),
      PropName::Ident(id) => id.sym.clone(),
      PropName::Num(value) => value.value.to_js_string().into(),
      PropName::Str(value) => value.value.to_atom_lossy().into_owned(),
    }))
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

  /// Read a type with exactly one value, such as `"x"`, or an object type with such members.
  fn type_constant(&mut self, block: usize, ty: &TsType) -> Option<Constant> {
    let value = match ty {
      TsType::TsKeywordType(keyword) if keyword.kind == TsKeywordTypeKind::TsSymbolKeyword => {
        return Some(Constant::Symbol);
      }
      TsType::TsLitType(literal) => match &literal.lit {
        TsLit::BigInt(value) => Literal::BigInt(value.value.to_string().into()),
        TsLit::Number(value) => Literal::Number(value.value),
        TsLit::Str(value) => Literal::String(value.value.to_atom_lossy().into_owned()),
        TsLit::Tpl(template) if template.types.is_empty() => {
          Literal::String(template.quasis.first()?.cooked.as_ref()?.to_atom_lossy().into_owned())
        }
        _ => return None,
      },
      TsType::TsParenthesizedType(ty) => return self.type_constant(block, &ty.type_ann),
      TsType::TsTupleType(tuple) => {
        let mut members = Members::default();
        for (index, element) in tuple.elem_types.iter().enumerate() {
          if matches!(&*element.ty, TsType::TsOptionalType(_) | TsType::TsRestType(_)) {
            members.open = true;
            break;
          }
          let value = self.type_constant(block, &element.ty);
          members.names.insert(index.to_string().into(), value);
        }
        return self.members(members);
      }
      TsType::TsTypeLit(literal) => {
        let mut members = Members {
          open: true,
          ..Default::default()
        };
        for member in &literal.members {
          let (key, computed, annotation) = match member {
            TsTypeElement::TsGetterSignature(getter) => (&getter.key, getter.computed, &getter.type_ann),
            TsTypeElement::TsPropertySignature(prop) if !prop.optional => (&prop.key, prop.computed, &prop.type_ann),
            _ => continue,
          };
          let name = match &**key {
            Expr::Ident(id) if !computed => id.sym.clone(),
            key => match self.expression_key(block, key) {
              Some(PropertyKey::String(name)) => name,
              _ => continue,
            },
          };
          let value = annotation
            .as_deref()
            .and_then(|annotation| self.type_constant(block, &annotation.type_ann));
          members.names.insert(name, value);
        }
        return self.members(members);
      }
      TsType::TsTypeOperator(operator) => match operator.op {
        TsTypeOperatorOp::ReadOnly => return self.type_constant(block, &operator.type_ann),
        TsTypeOperatorOp::Unique => return Some(Constant::Symbol),
        _ => return None,
      },
      TsType::TsTypeQuery(TsTypeQuery {
        expr_name: TsTypeQueryExpr::TsEntityName(name),
        type_args: None,
        ..
      }) => return self.entity(block, name),
      _ => return None,
    };
    Some(Constant::Literal { value, fixed: true })
  }

  fn value_scope(&mut self, scope: usize, id: &Ident) -> usize {
    let name = (scope, id.sym.clone());
    self.declared.insert(id.to_id());
    self.values.insert(name.clone());
    self.exports(name)
  }
}

fn binary(op: BinaryOp, left: Literal, right: Literal) -> Option<Literal> {
  let (left, right) = match (left, right) {
    (Literal::BigInt(_), _) | (_, Literal::BigInt(_)) => return None,
    (Literal::Number(left), Literal::Number(right)) => (JsNumber::from(left), JsNumber::from(right)),
    (left, right) if op == BinaryOp::Add => return concatenate([left.text(), right.text()]),
    _ => return None,
  };
  let value = match op {
    BinaryOp::Add => left + right,
    BinaryOp::BitAnd => left & right,
    BinaryOp::BitOr => left | right,
    BinaryOp::BitXor => left ^ right,
    BinaryOp::Div => left / right,
    BinaryOp::Exp => left.pow(right),
    BinaryOp::LShift => left << right,
    BinaryOp::Mod => left % right,
    BinaryOp::Mul => left * right,
    BinaryOp::RShift => left >> right,
    BinaryOp::Sub => left - right,
    _ => return None,
  };
  Some(Literal::Number(*value))
}

fn concatenate(parts: impl IntoIterator<Item = Atom>) -> Option<Literal> {
  let mut text = String::new();
  for part in parts {
    text.push_str(&part);
    if text.len() > MAX_KEY_LENGTH {
      return None;
    }
  }
  Some(Literal::String(text.into()))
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

/// `F`, `N.F` or `N["F"]`, whose assigned properties TypeScript adds to a function.
fn is_entity_name(mut expr: &Expr) -> bool {
  loop {
    match expr {
      Expr::Ident(_) => return true,
      Expr::Member(MemberExpr { obj, prop, .. })
        if prop.is_ident()
          || matches!(prop, MemberProp::Computed(key) if matches!(&*key.expr, Expr::Lit(Lit::Str(_)))) =>
      {
        expr = obj;
      }
      _ => return false,
    }
  }
}

fn is_proto_name(key: &PropName) -> bool {
  match key {
    PropName::Ident(id) => id.sym == "__proto__",
    PropName::Str(value) => value.value == "__proto__",
    _ => false,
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
    if symbols
      .member_types
      .iter()
      .any(|(key, _)| symbols.functions.contains(&key.0))
    {
      body.visit_with(&mut Writes {
        symbols: &mut symbols,
        block: 0,
      });
    }
    for (key, span) in std::mem::take(&mut symbols.member_types) {
      // TypeScript resolves a qualified alias against own declarations. Inherited statics remain accessible through ordinary expressions. An unknown own key can declare the name, so keep the alias.
      if symbols.unknown_statics.contains(&key.0) || symbols.properties.statics.contains_key(&key) {
        symbols.values.insert(key);
        merged.insert(span);
      }
    }
  }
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
