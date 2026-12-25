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
//! Members of constant enums that the types do not tell, e.g. of `o.E.A` if the type of `o` is not known.
//!
//! The object `o` can still be a namespace of the program, whose constant enums do not exist at runtime. Such a read stays as
//! it is, so that nothing changes for any other object. Instead, a namespace that can get there keeps the values in a hidden
//! property, `Reflect.defineProperty(N, "E", { value: { A: 42 }, .. })`. See `transpile::enum_constants` for the code.

use std::collections::{BTreeMap, HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::Span;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::symbols::{Symbols, Target, written_name};
use crate::type_only::is_instantiated_namespace_body;

/// The values of a constant enum that a namespace keeps at runtime.
pub(crate) struct HiddenEnum {
  /// The name of the enum, or of its alias in the namespace.
  pub name: Atom,
  pub members: Vec<(Atom, Expr)>,
}

/// The hidden enums by the position of the name in the declaration that creates their namespace.
pub(crate) type HiddenEnums = HashMap<Span, Vec<HiddenEnum>>;

/// The members that objects without a known type can have.
#[derive(Default)]
pub(crate) struct UnknownReads {
  /// The names of the members by the name of the enum.
  named: HashMap<Atom, HashSet<Atom>>,
  /// The names of the members of an enum that only the running program knows.
  unnamed: HashSet<Atom>,
}

impl UnknownReads {
  pub fn add(&mut self, enumeration: Option<Atom>, member: Atom) {
    match enumeration {
      Some(name) => self.named.entry(name).or_default().insert(member),
      None => self.unnamed.insert(member),
    };
  }

  /// The enums that these reads can find.
  pub fn hidden_enums(
    self,
    symbols: &mut Symbols,
    cache: &mut HashMap<(usize, Atom), Target>,
    body: &[ModuleItem],
  ) -> HiddenEnums {
    let mut hidden = HiddenEnums::new();
    if self.named.is_empty() && self.unnamed.is_empty() {
      return hidden;
    }
    let mut enums = symbols.constant_enums_of_namespaces(cache);
    enums.retain(|((_, name), _)| !self.unnamed.is_empty() || self.named.contains_key(name));
    if enums.is_empty() {
      return hidden;
    }
    enums.sort_unstable();
    let owners = owners(symbols, body);
    let mut uses = NamespaceUses {
      block: 0,
      cache,
      called: HashSet::new(),
      has_receivers: false,
      is_everywhere: false,
      is_ignored: false,
      passed: HashSet::new(),
      symbols,
    };
    uses.read(body);
    let passed = uses.into_passed(&owners);
    for ((namespace, name), scope) in enums {
      let Some(owner) = owners.get(&namespace) else {
        continue;
      };
      if passed.as_ref().is_some_and(|passed| !passed.contains(&namespace)) {
        continue;
      }
      let named = self.named.get(&name);
      let is_read = |member: &Atom| self.unnamed.contains(member) || named.is_some_and(|names| names.contains(member));
      let mut members = vec![];
      for member in symbols.enum_member_names(scope) {
        if is_read(&member)
          && let Some(value) = symbols.enum_literal(scope, &member)
        {
          members.push((member, value));
        }
      }
      if !members.is_empty() {
        hidden.entry(owner.name).or_default().push(HiddenEnum { name, members });
      }
    }
    hidden
  }
}

/// The declaration that creates a namespace.
#[derive(Clone, Copy)]
struct Owner {
  /// Whether it is a class or a function, whose instances and calls can lead to it.
  has_instances: bool,
  /// Functions exist before all other statements.
  is_function: bool,
  /// The position of its name.
  name: Span,
}

/// The declarations that create the objects of the namespaces, by their scopes. Several declarations can share an object.
fn owners(symbols: &Symbols, body: &[ModuleItem]) -> BTreeMap<usize, Owner> {
  let mut owners: BTreeMap<usize, Owner> = BTreeMap::new();
  let mut bodies = vec![body];
  // The nested namespaces have to come before the following statements, so that the first declaration is the one that runs first.
  let mut declared = vec![];
  while let Some(items) = bodies.pop() {
    for item in items {
      match declaration(item) {
        Some(Decl::Class(class)) if !class.declare => declared.push((&class.ident, true, false)),
        Some(Decl::Fn(function)) if !function.declare && function.function.body.is_some() => {
          declared.push((&function.ident, true, true));
        }
        Some(Decl::TsEnum(enumeration)) if !enumeration.declare && !enumeration.is_const => {
          declared.push((&enumeration.id, false, false));
        }
        Some(Decl::TsModule(module)) if !module.declare => {
          let (TsModuleName::Ident(id), Some(body)) = (&module.id, &module.body) else {
            continue;
          };
          let (mut id, mut body) = (id, body);
          let block = loop {
            if is_instantiated_namespace_body(body) {
              declared.push((id, false, false));
            }
            match body {
              TsNamespaceBody::TsModuleBlock(block) => break block,
              TsNamespaceBody::TsNamespaceDecl(child) => (id, body) = (&child.id, &child.body),
            }
          };
          bodies.push(&block.body);
        }
        _ => {}
      }
    }
  }
  declared.sort_by_key(|(id, ..)| id.span.lo);
  for (id, has_instances, is_function) in declared {
    let Some(scope) = symbols.declared_object(id) else {
      continue;
    };
    let owner = Owner {
      has_instances,
      is_function,
      name: id.span,
    };
    let known = owners.entry(scope).or_insert(owner);
    if is_function && !known.is_function {
      *known = owner;
    }
  }
  owners
}

pub(crate) fn declaration(item: &ModuleItem) -> Option<&Decl> {
  match item {
    ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => Some(&export.decl),
    ModuleItem::Stmt(Stmt::Decl(decl)) => Some(decl),
    _ => None,
  }
}

/// Finds the namespaces that the program uses as values, e.g. `f(N)` but not `N.x`. All other expressions cannot have them.
struct NamespaceUses<'s, 'a> {
  block: usize,
  cache: &'s mut HashMap<(usize, Atom), Target>,
  /// The namespaces whose functions are called.
  called: HashSet<usize>,
  /// Whether a function reads the object of its call.
  has_receivers: bool,
  /// Whether any name can be used, e.g. in `eval()`.
  is_everywhere: bool,
  /// Whether the next expression does not lead anywhere.
  is_ignored: bool,
  passed: HashSet<usize>,
  symbols: &'s Symbols<'a>,
}

impl NamespaceUses<'_, '_> {
  fn read(&mut self, body: &[ModuleItem]) {
    // Another script can use the names of a script.
    self.is_everywhere = self.symbols.is_script();
    body.visit_with(self);
  }

  /// The namespaces that other expressions can have, with the ones in them. There is no result if these are all.
  fn into_passed(self, owners: &BTreeMap<usize, Owner>) -> Option<HashSet<usize>> {
    if self.is_everywhere {
      return None;
    }
    let mut left: Vec<_> = self.passed.into_iter().collect();
    left.extend(
      owners
        .iter()
        .filter(|(_, owner)| owner.has_instances)
        .map(|(scope, _)| *scope),
    );
    if self.has_receivers {
      left.extend(self.called);
    }
    let children = self.symbols.child_namespaces();
    let mut passed = HashSet::new();
    while let Some(scope) = left.pop() {
      if passed.insert(scope) {
        left.extend(children.get(&scope).into_iter().flatten());
      }
    }
    Some(passed)
  }

  /// The namespace that an expression such as `A.B` stands for.
  fn namespace(&mut self, expr: &Expr) -> Option<usize> {
    self.symbols.namespace_of(self.block, expr, self.cache)
  }

  fn pass_name(&mut self, id: &Ident) {
    let scope = self.namespace(&id.clone().into());
    self.passed.extend(scope);
  }

  /// A function of a namespace gets it as `this`.
  fn call(&mut self, callee: &Expr) {
    let member = match callee.unwrap_parens() {
      Expr::Member(member) => member,
      Expr::OptChain(OptChainExpr { base, .. }) if base.is_member() => match &**base {
        OptChainBase::Member(member) => member,
        OptChainBase::Call(_) => return,
      },
      _ => return,
    };
    if let Some(scope) = self.namespace(&member.obj) {
      self.called.insert(scope);
    }
  }
}

/// Whether a call only tells something about its first argument, e.g. `Object.keys(N)`.
fn is_reflection(callee: &Expr) -> bool {
  let Expr::Member(member) = callee else { return false };
  let (Expr::Ident(object), MemberProp::Ident(name)) = (&*member.obj, &member.prop) else {
    return false;
  };
  match &*object.sym {
    "JSON" => name.sym == "stringify",
    "Object" => matches!(
      &*name.sym,
      "getOwnPropertyNames" | "getOwnPropertySymbols" | "hasOwn" | "isExtensible" | "isFrozen" | "isSealed" | "keys"
    ),
    "Reflect" => matches!(&*name.sym, "has" | "isExtensible" | "ownKeys"),
    _ => false,
  }
}

impl Visit for NamespaceUses<'_, '_> {
  noop_visit_type!();

  fn visit_bin_expr(&mut self, expr: &BinExpr) {
    let is_test = matches!(
      expr.op,
      BinaryOp::EqEq | BinaryOp::EqEqEq | BinaryOp::In | BinaryOp::InstanceOf | BinaryOp::NotEq | BinaryOp::NotEqEq
    );
    for operand in [&expr.left, &expr.right] {
      self.is_ignored = is_test;
      operand.visit_with(self);
    }
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    let Callee::Expr(callee) = &call.callee else {
      return call.visit_children_with(self);
    };
    self.is_everywhere |= matches!(callee.unwrap_parens(), Expr::Ident(id) if id.sym == "eval");
    self.call(callee);
    callee.visit_with(self);
    let is_reflection = is_reflection(callee);
    for (index, arg) in call.args.iter().enumerate() {
      self.is_ignored = is_reflection && index == 0 && arg.spread.is_none();
      arg.expr.visit_with(self);
    }
  }

  fn visit_export_decl(&mut self, export: &ExportDecl) {
    // Another module can use the name.
    let id = match &export.decl {
      Decl::TsEnum(enumeration) => Some(&enumeration.id),
      Decl::TsModule(module) => module.id.as_ident(),
      _ => None,
    };
    if let Some(id) = id.filter(|_| self.block == 0) {
      self.pass_name(id);
    }
    export.visit_children_with(self);
  }

  fn visit_export_named_specifier(&mut self, export: &ExportNamedSpecifier) {
    if let ModuleExportName::Ident(id) = &export.orig {
      self.pass_name(id);
    }
  }

  fn visit_expr(&mut self, expr: &Expr) {
    let is_ignored = std::mem::take(&mut self.is_ignored);
    if let Some(scope) = self.namespace(expr) {
      if !is_ignored {
        self.passed.insert(scope);
      }
      return;
    }
    self.is_ignored = is_ignored && matches!(expr, Expr::Paren(_));
    expr.visit_children_with(self);
    self.is_ignored = false;
  }

  fn visit_expr_stmt(&mut self, stmt: &ExprStmt) {
    // `Object.freeze(N);` returns the namespace to no one.
    if let Expr::Call(CallExpr {
      callee: Callee::Expr(callee),
      args,
      ..
    }) = &*stmt.expr
      && let Expr::Member(MemberExpr {
        obj,
        prop: MemberProp::Ident(name),
        ..
      }) = &**callee
      && obj.is_ident_ref_to("Object")
      && matches!(&*name.sym, "freeze" | "preventExtensions" | "seal")
      && let [ExprOrSpread { spread: None, expr }] = args.as_slice()
      && self.namespace(expr).is_some()
    {
      return;
    }
    stmt.visit_children_with(self);
  }

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    let Some(scope) = self.namespace(&member.obj) else {
      return member.visit_children_with(self);
    };
    // Without its name, the member can be a nested namespace.
    if written_name(&member.prop).is_none() {
      self.passed.insert(scope);
    }
    member.prop.visit_with(self);
  }

  fn visit_opt_call(&mut self, call: &OptCall) {
    self.call(&call.callee);
    call.visit_children_with(self);
  }

  fn visit_prop(&mut self, prop: &Prop) {
    match prop {
      Prop::Shorthand(id) => self.pass_name(id),
      _ => prop.visit_children_with(self),
    }
  }

  fn visit_tagged_tpl(&mut self, template: &TaggedTpl) {
    self.call(&template.tag);
    template.visit_children_with(self);
  }

  fn visit_this_expr(&mut self, _: &ThisExpr) {
    self.has_receivers = true;
  }

  fn visit_ts_import_equals_decl(&mut self, import: &TsImportEqualsDecl) {
    // The names of other aliases are resolved where the program uses them.
    if import.is_export
      && let TsModuleRef::TsEntityName(name) = &import.module_ref
      && let Some(scope) = self.symbols.namespace_of_name(self.block, name, self.cache)
    {
      self.passed.insert(scope);
    }
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.block;
    self.block = self.symbols.namespace_block(body.span).unwrap_or(parent);
    body.visit_children_with(self);
    self.block = parent;
  }

  fn visit_ts_module_decl(&mut self, decl: &TsModuleDecl) {
    decl.body.visit_with(self);
  }

  fn visit_ts_namespace_decl(&mut self, decl: &TsNamespaceDecl) {
    decl.body.visit_with(self);
  }

  fn visit_unary_expr(&mut self, expr: &UnaryExpr) {
    self.is_ignored = true;
    expr.arg.visit_with(self);
    self.is_ignored = false;
  }
}
