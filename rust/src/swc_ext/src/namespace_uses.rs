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
//! Finds the namespaces that code can have without their name, e.g. after `f(N)`.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::inference::skip_assertions;
use crate::symbols::{Symbols, Target, written_name};

/// The namespaces that other expressions can have, with the ones in them.
pub(crate) struct PassedNamespaces {
  /// All of them, e.g. because of `eval()`.
  is_everywhere: bool,
  passed: HashSet<usize>,
  /// The classes and namespaces that get another prototype.
  pub changed: HashSet<usize>,
  /// The names of all properties that the program writes, also as a string.
  pub names: HashSet<Atom>,
}

impl PassedNamespaces {
  pub fn contains(&self, scope: usize) -> bool {
    self.is_everywhere || self.passed.contains(&scope)
  }
}

/// How the program uses a function of a namespace or a class.
#[derive(Clone, Copy, PartialEq)]
enum Access {
  /// The call `N.f()` also runs a getter `f`.
  Call,
  /// Reading or writing `N.x` only runs an accessor.
  Property,
}

/// A member of a namespace or a class that can get it as `this`.
struct ReceiverMember {
  is_accessor: bool,
  /// None if only the functions of the program that use `this` count.
  uses_this: Option<bool>,
}

/// Finds the namespaces that the program uses as values, e.g. `f(N)` but not `N.x`. All other expressions cannot have them.
/// Every object of a class leads to the class, but only `new N()` creates one.
pub(crate) struct NamespaceUses<'s, 'a> {
  accesses: Vec<(usize, Option<Atom>, Access)>,
  /// The base classes. The value is none if the base is no class of the program.
  bases: HashMap<usize, Option<usize>>,
  block: usize,
  cache: &'s mut HashMap<(usize, Atom), Target>,
  changed: HashSet<usize>,
  /// Whether a function of the program reads the object of its call.
  has_receivers: bool,
  /// Whether any name can be used, e.g. in `eval()`.
  is_everywhere: bool,
  /// Whether the next expression does not lead anywhere.
  is_ignored: bool,
  /// The functions of the namespaces and classes. A member without a known name counts for every name. The ones of a
  /// prototype have a name such as `prototype.f`.
  members: HashMap<(usize, Option<Atom>), Vec<ReceiverMember>>,
  names: HashSet<Atom>,
  passed: HashSet<usize>,
  /// The class whose static fields and blocks have it as `this`.
  receiver: Option<usize>,
  symbols: &'s Symbols<'a>,
}

/// The name of a member of the prototype.
fn prototype_member(name: Option<Atom>) -> Option<Atom> {
  name.map(|name| format!("prototype.{name}").into())
}

/// Whether the code of a function reads its `this`, also with `super`.
#[derive(Default)]
struct OwnReceiver(bool);

impl Visit for OwnReceiver {
  noop_visit_type!();

  fn visit_class_members(&mut self, members: &[ClassMember]) {
    for member in members {
      let key = match member {
        ClassMember::AutoAccessor(accessor) => match &accessor.key {
          Key::Public(key) => key,
          Key::Private(_) => continue,
        },
        ClassMember::ClassProp(prop) => &prop.key,
        ClassMember::Method(method) => &method.key,
        _ => continue,
      };
      key.visit_with(self);
    }
  }

  fn visit_function(&mut self, _: &Function) {}

  fn visit_super(&mut self, _: &Super) {
    self.0 = true;
  }

  fn visit_this_expr(&mut self, _: &ThisExpr) {
    self.0 = true;
  }
}

fn uses_receiver(function: &Function) -> bool {
  let mut receiver = OwnReceiver::default();
  function.visit_children_with(&mut receiver);
  receiver.0
}

fn has_decorators(function: &Function) -> bool {
  !function.decorators.is_empty() || function.params.iter().any(|param| !param.decorators.is_empty())
}

/// `N.prototype`
fn owner_of_prototype(expr: &Expr) -> Option<&Expr> {
  let Expr::Member(member) = skip_assertions(expr) else {
    return None;
  };
  (written_name(&member.prop)? == "prototype").then(|| skip_assertions(&member.obj))
}

impl<'s, 'a> NamespaceUses<'s, 'a> {
  pub fn find(
    symbols: &'s Symbols<'a>,
    cache: &'s mut HashMap<(usize, Atom), Target>,
    body: &[ModuleItem],
  ) -> PassedNamespaces {
    let mut uses = Self {
      accesses: vec![],
      bases: HashMap::new(),
      block: 0,
      cache,
      changed: HashSet::new(),
      has_receivers: false,
      // Another script can use the names of a script.
      is_everywhere: symbols.is_script(),
      is_ignored: false,
      members: HashMap::new(),
      names: HashSet::new(),
      passed: HashSet::new(),
      receiver: None,
      symbols,
    };
    body.visit_with(&mut uses);
    uses.into_passed()
  }

  fn into_passed(mut self) -> PassedNamespaces {
    let mut passed = HashSet::new();
    if !self.is_everywhere {
      let mut left: Vec<_> = std::mem::take(&mut self.passed).into_iter().collect();
      let accesses: HashSet<_> = std::mem::take(&mut self.accesses)
        .into_iter()
        .map(|(scope, name, access)| (scope, name, access == Access::Call))
        .collect();
      for (scope, name, is_call) in accesses {
        if !passed.contains(&scope) && self.gets_receiver(scope, name, is_call) {
          left.push(scope);
        }
      }
      let children = self.symbols.child_namespaces();
      while let Some(scope) = left.pop() {
        if passed.insert(scope) {
          left.extend(children.get(&scope).into_iter().flatten());
        }
      }
    }
    PassedNamespaces {
      is_everywhere: self.is_everywhere,
      passed,
      changed: self.changed,
      names: self.names,
    }
  }

  /// Whether an access runs a function that uses its `this`. Without a name, it can be any function.
  fn gets_receiver(&self, scope: usize, name: Option<Atom>, is_call: bool) -> bool {
    let is_user =
      |member: &ReceiverMember| (is_call || member.is_accessor) && member.uses_this.unwrap_or(self.has_receivers);
    let mut current = Some(scope);
    let mut visited = HashSet::new();
    while let Some(scope) = current {
      if !visited.insert(scope) {
        return false;
      }
      let members: Vec<_> = match &name {
        Some(_) => {
          let names = [name.clone(), None].into_iter();
          names.filter_map(|name| self.members.get(&(scope, name))).collect()
        }
        None => {
          let members = self.members.iter().filter(|((owner, _), _)| *owner == scope);
          members.map(|(_, members)| members).collect()
        }
      };
      if members.into_iter().flatten().any(is_user) {
        return true;
      }
      let is_found = name.is_some() && self.members.contains_key(&(scope, name.clone()));
      if is_found {
        return false;
      }
      current = match self.bases.get(&scope) {
        // Nothing tells what this base has.
        Some(None) => return true,
        Some(base) => *base,
        None => None,
      };
    }
    false
  }

  /// The namespace that an expression such as `A.B` stands for.
  fn namespace(&mut self, expr: &Expr) -> Option<usize> {
    if expr.is_this() {
      return self.receiver;
    }
    self.symbols.namespace_of(self.block, expr, self.cache)
  }

  fn pass_name(&mut self, id: &Ident) {
    let scope = self.namespace(&id.clone().into());
    self.passed.extend(scope);
  }

  fn add_member(&mut self, scope: usize, name: Option<Atom>, is_accessor: bool, uses_this: Option<bool>) {
    let members = self.members.entry((scope, name)).or_default();
    members.push(ReceiverMember { is_accessor, uses_this });
  }

  /// Whether the function that a value stands for uses its `this`. The result is none for a function of the program.
  fn value_uses_this(&self, value: &Expr) -> Option<bool> {
    match skip_assertions(value) {
      Expr::Array(_) | Expr::Arrow(_) | Expr::Class(_) | Expr::Lit(_) | Expr::Object(_) | Expr::Tpl(_) => Some(false),
      Expr::Fn(function) => Some(uses_receiver(&function.function)),
      Expr::Ident(id) if !self.symbols.is_unresolved(id) && !self.symbols.is_imported(self.block, id) => None,
      _ => Some(true),
    }
  }

  /// A function of a namespace gets it as `this`.
  fn call(&mut self, callee: &Expr) {
    let member = match skip_assertions(callee) {
      Expr::Member(member) => member,
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Member(member) => member,
        OptChainBase::Call(_) => return,
      },
      _ => return,
    };
    let name = written_name(&member.prop);
    let object = skip_assertions(&member.obj);
    if let Some(scope) = self.namespace(object) {
      self.accesses.push((scope, name, Access::Call));
    } else if let Some(scope) = owner_of_prototype(object).and_then(|owner| self.namespace(owner)) {
      self.accesses.push((scope, prototype_member(name), Access::Call));
    }
  }

  /// An operator such as `+N` can call a function of the namespace.
  fn convert(&mut self, object: &Expr, names: &[&str]) {
    if let Some(scope) = self.namespace(skip_assertions(object)) {
      // The empty name stands for a symbol, which only a member without a known name can have.
      for name in names.iter().chain(&[""]) {
        self.accesses.push((scope, Some((*name).into()), Access::Call));
      }
    }
  }

  /// Visit an expression that only gives its value to an operator.
  fn ignore(&mut self, expr: &Expr) {
    self.is_ignored = true;
    expr.visit_with(self);
    self.is_ignored = false;
  }

  /// The name of a function such as `Object.keys` of JavaScript itself, and not of a variable of the program.
  fn global_function<'e>(&self, callee: &'e Expr) -> Option<(&'e str, &'e str)> {
    let Expr::Member(member) = callee.unwrap_parens() else {
      return None;
    };
    match (&*member.obj, &member.prop) {
      (Expr::Ident(object), MemberProp::Ident(name)) if self.symbols.is_unresolved(object) => {
        Some((&*object.sym, &*name.sym))
      }
      _ => None,
    }
  }

  /// Visit a static field or a static block, whose code has the class as `this`.
  fn static_code<T: VisitWith<Self>>(&mut self, class: Option<usize>, code: &T) {
    let outer = std::mem::replace(&mut self.receiver, class);
    code.visit_children_with(self);
    self.receiver = outer;
  }

  /// The functions of a class that can get the class or its prototype as `this`.
  fn class_members(&mut self, scope: usize, class: &Class) {
    for member in &class.body {
      let (name, is_static, is_accessor, uses_this) = match member {
        ClassMember::ClassProp(prop) => {
          let value = prop.value.as_ref();
          let uses_this = value.map_or(Some(false), |value| self.value_uses_this(value));
          (key_name(&prop.key), prop.is_static, false, uses_this)
        }
        ClassMember::Method(method) => (
          key_name(&method.key),
          method.is_static,
          method.kind != MethodKind::Method,
          Some(uses_receiver(&method.function)),
        ),
        // No one else knows the name.
        ClassMember::PrivateMethod(method) => (
          None,
          method.is_static,
          method.kind != MethodKind::Method,
          Some(uses_receiver(&method.function)),
        ),
        _ => continue,
      };
      if is_static {
        self.add_member(scope, name, is_accessor, uses_this);
      } else if !member.is_class_prop() {
        self.add_member(scope, prototype_member(name), is_accessor, uses_this);
      }
    }
  }

  fn class(&mut self, id: Option<&Ident>, class: &Class) {
    let scope = id.and_then(|id| self.symbols.declared_object(id));
    let has_decorators = !class.decorators.is_empty()
      || class.body.iter().any(|member| match member {
        ClassMember::AutoAccessor(accessor) => !accessor.decorators.is_empty(),
        ClassMember::ClassProp(prop) => !prop.decorators.is_empty(),
        ClassMember::Constructor(constructor) => constructor.params.iter().any(|param| match param {
          ParamOrTsParamProp::Param(param) => !param.decorators.is_empty(),
          ParamOrTsParamProp::TsParamProp(param) => !param.decorators.is_empty(),
        }),
        ClassMember::Method(method) => has_decorators(&method.function),
        ClassMember::PrivateMethod(method) => has_decorators(&method.function),
        ClassMember::PrivateProp(prop) => !prop.decorators.is_empty(),
        _ => false,
      });
    if has_decorators {
      // A decorator gets the class or its prototype.
      self.passed.extend(scope);
    }
    if let Some(scope) = scope {
      if let Some(base) = &class.super_class {
        let base = self.namespace(skip_assertions(base));
        self.bases.insert(scope, base);
      }
      self.class_members(scope, class);
    }
    class.decorators.visit_with(self);
    class.super_class.visit_with(self);
    for member in &class.body {
      match member {
        ClassMember::AutoAccessor(accessor) if accessor.is_static => self.static_code(scope, accessor),
        ClassMember::ClassProp(prop) if prop.is_static => self.static_code(scope, prop),
        ClassMember::PrivateProp(prop) if prop.is_static => self.static_code(scope, prop),
        ClassMember::StaticBlock(block) => self.static_code(scope, block),
        member => {
          let outer = self.receiver.take();
          member.visit_with(self);
          self.receiver = outer;
        }
      }
    }
  }

  /// The functions that a namespace exports.
  fn exported_members(&mut self, id: &Ident, body: &TsModuleBlock) {
    let Some(scope) = self.symbols.declared_object(id) else {
      return;
    };
    for item in &body.body {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => match &export.decl {
          Decl::Fn(function) => {
            let uses_this = Some(uses_receiver(&function.function));
            self.add_member(scope, Some(function.ident.sym.clone()), false, uses_this);
          }
          Decl::Var(var) => {
            for decl in &var.decls {
              match &decl.name {
                Pat::Ident(id) => {
                  // An assignment can follow.
                  let is_constant = var.kind == VarDeclKind::Const;
                  let value = decl.init.as_ref().filter(|_| is_constant);
                  let uses_this = value.map_or(Some(true), |value| self.value_uses_this(value));
                  self.add_member(scope, Some(id.id.sym.clone()), false, uses_this);
                }
                _ => self.add_member(scope, None, false, Some(true)),
              }
            }
          }
          _ => {}
        },
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if import.is_export => {
          self.add_member(scope, Some(import.id.sym.clone()), false, Some(true));
        }
        _ => {}
      }
    }
  }

  /// Another function can become a member of a namespace.
  fn assign(&mut self, member: &MemberExpr, value: Option<&Expr>) {
    let name = written_name(&member.prop);
    self.names.extend(name.clone());
    if let Some(scope) = self.namespace(skip_assertions(&member.obj)) {
      if name.as_ref().is_some_and(|name| name == "__proto__") {
        self.changed.insert(scope);
      }
      let uses_this = value.map_or(Some(true), |value| self.value_uses_this(value));
      self.add_member(scope, name, false, uses_this);
    }
  }
}

fn key_name(key: &PropName) -> Option<Atom> {
  match key {
    PropName::Ident(name) => Some(name.sym.clone()),
    PropName::Str(name) => name.value.as_str().map(Atom::from),
    _ => None,
  }
}

impl Visit for NamespaceUses<'_, '_> {
  noop_visit_type!();

  fn visit_assign_expr(&mut self, assign: &AssignExpr) {
    if let AssignTarget::Simple(SimpleAssignTarget::Member(member)) = &assign.left {
      self.assign(member, (assign.op == AssignOp::Assign).then_some(&*assign.right));
    }
    assign.visit_children_with(self);
  }

  fn visit_bin_expr(&mut self, expr: &BinExpr) {
    let (left, right) = (&*expr.left, &*expr.right);
    match expr.op {
      BinaryOp::EqEqEq | BinaryOp::NotEqEq => {
        self.ignore(left);
        self.ignore(right);
      }
      BinaryOp::EqEq | BinaryOp::NotEq => {
        self.convert(left, &["toString", "valueOf"]);
        self.convert(right, &["toString", "valueOf"]);
        self.ignore(left);
        self.ignore(right);
      }
      BinaryOp::In => {
        self.convert(left, &["toString", "valueOf"]);
        self.ignore(left);
        self.ignore(right);
      }
      BinaryOp::InstanceOf => {
        // The class on the right can have a function `Symbol.hasInstance`, which gets the value on the left.
        left.visit_with(self);
        self.convert(right, &[]);
        self.ignore(right);
      }
      _ => expr.visit_children_with(self),
    }
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    let Callee::Expr(callee) = &call.callee else {
      return call.visit_children_with(self);
    };
    self.is_everywhere |= matches!(callee.unwrap_parens(), Expr::Ident(id) if id.sym == "eval");
    self.call(callee);
    // The call of a function says nothing about the function itself.
    self.ignore(callee);
    let function = self.global_function(callee);
    // Such a function only tells something about its first argument, e.g. `Object.keys(N)`.
    let is_reflection = match function {
      Some(("JSON", "stringify")) => call.args.len() == 1,
      Some((
        "Object",
        "getOwnPropertyNames" | "getOwnPropertySymbols" | "hasOwn" | "isExtensible" | "isFrozen" | "isSealed" | "keys",
      )) => true,
      Some(("Reflect", "has" | "isExtensible" | "ownKeys")) => true,
      _ => false,
    };
    let (is_json, is_change) = (
      is_reflection && matches!(function, Some(("JSON", _))),
      matches!(function, Some(("Object" | "Reflect", "setPrototypeOf"))),
    );
    for (index, arg) in call.args.iter().enumerate() {
      if !is_reflection || index > 0 || arg.spread.is_some() {
        if is_change && index == 0 {
          let scope = self.namespace(skip_assertions(&arg.expr));
          self.changed.extend(scope);
        }
        arg.expr.visit_with(self);
        continue;
      }
      if is_json && let Some(scope) = self.namespace(skip_assertions(&arg.expr)) {
        // This calls `N.toJSON()`, and also the one of each namespace in it.
        let children = self.symbols.child_namespaces();
        let mut left = vec![scope];
        while let Some(scope) = left.pop() {
          self.accesses.push((scope, Some("toJSON".into()), Access::Call));
          left.extend(children.get(&scope).into_iter().flatten());
        }
      }
      self.ignore(&arg.expr);
    }
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.class(Some(&class.ident), &class.class);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    self.class(None, &class.class);
  }

  fn visit_export_decl(&mut self, export: &ExportDecl) {
    // Another module can use the name.
    let id = match &export.decl {
      Decl::Class(class) => Some(&class.ident),
      Decl::Fn(function) => Some(&function.ident),
      Decl::TsEnum(enumeration) => Some(&enumeration.id),
      Decl::TsModule(module) => module.id.as_ident(),
      _ => None,
    };
    if let Some(id) = id.filter(|_| self.block == 0) {
      self.pass_name(id);
    }
    export.visit_children_with(self);
  }

  fn visit_export_default_decl(&mut self, export: &ExportDefaultDecl) {
    let id = match &export.decl {
      DefaultDecl::Class(class) => class.ident.as_ref(),
      DefaultDecl::Fn(function) => function.ident.as_ref(),
      DefaultDecl::TsInterfaceDecl(_) => None,
    };
    id.into_iter().for_each(|id| self.pass_name(id));
    export.visit_children_with(self);
  }

  fn visit_export_named_specifier(&mut self, export: &ExportNamedSpecifier) {
    if let ModuleExportName::Ident(id) = &export.orig {
      self.pass_name(id);
    }
  }

  fn visit_expr(&mut self, expr: &Expr) {
    let is_ignored = std::mem::take(&mut self.is_ignored);
    let scope = match self.namespace(expr) {
      None => owner_of_prototype(expr).and_then(|owner| self.namespace(owner)),
      scope => scope,
    };
    if let Some(scope) = scope {
      if !is_ignored {
        self.passed.insert(scope);
      }
      return;
    }
    // Only the operand of an assertion is the value itself.
    self.is_ignored = is_ignored && !std::ptr::eq(skip_assertions(expr), expr);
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
      && matches!(
        self.global_function(callee),
        Some(("Object", "freeze" | "preventExtensions" | "seal"))
      )
      && let [ExprOrSpread { spread: None, expr }] = args.as_slice()
      && self.namespace(expr).is_some()
    {
      return;
    }
    stmt.visit_children_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    // It has a `this` of its own.
    let outer = self.receiver.take();
    function.visit_children_with(self);
    self.receiver = outer;
  }

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    let object = skip_assertions(&member.obj);
    if let Some(scope) = self.namespace(object) {
      let name = written_name(&member.prop);
      // Without its name, the member can be a nested namespace.
      if name.is_none() && !member.prop.is_private_name() {
        self.passed.insert(scope);
      }
      self.accesses.push((scope, name, Access::Property));
      return member.prop.visit_with(self);
    }
    if let Some(scope) = owner_of_prototype(object).and_then(|owner| self.namespace(owner)) {
      let name = written_name(&member.prop);
      if name
        .as_ref()
        .is_none_or(|name| name == "__proto__" || name == "constructor")
      {
        self.passed.insert(scope);
      }
      self.accesses.push((scope, prototype_member(name), Access::Property));
      return member.prop.visit_with(self);
    }
    // A function can also be the value of `arguments.callee`.
    self.is_everywhere |=
      object.is_ident_ref_to("arguments") && written_name(&member.prop).is_some_and(|name| name == "callee");
    member.visit_children_with(self);
  }

  fn visit_opt_call(&mut self, call: &OptCall) {
    self.call(&call.callee);
    self.ignore(&call.callee);
    call.args.visit_with(self);
  }

  fn visit_pat(&mut self, pat: &Pat) {
    if let Pat::Expr(expr) = pat
      && let Expr::Member(member) = skip_assertions(expr)
    {
      self.assign(member, None);
    }
    pat.visit_children_with(self);
  }

  fn visit_prop(&mut self, prop: &Prop) {
    match prop {
      Prop::Shorthand(id) => self.pass_name(id),
      _ => prop.visit_children_with(self),
    }
  }

  fn visit_str(&mut self, value: &Str) {
    self.names.extend(value.value.as_str().map(Atom::from));
  }

  fn visit_super(&mut self, _: &Super) {
    self.has_receivers = true;
  }

  fn visit_tagged_tpl(&mut self, template: &TaggedTpl) {
    self.call(&template.tag);
    self.ignore(&template.tag);
    template.tpl.visit_with(self);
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
    if let (TsModuleName::Ident(id), Some(TsNamespaceBody::TsModuleBlock(body))) = (&decl.id, &decl.body) {
      self.exported_members(id, body);
    }
    decl.body.visit_with(self);
  }

  fn visit_ts_namespace_decl(&mut self, decl: &TsNamespaceDecl) {
    if let TsNamespaceBody::TsModuleBlock(body) = &*decl.body {
      self.exported_members(&decl.id, body);
    }
    decl.body.visit_with(self);
  }

  fn visit_unary_expr(&mut self, expr: &UnaryExpr) {
    if matches!(expr.op, UnaryOp::Minus | UnaryOp::Plus | UnaryOp::Tilde) {
      self.convert(&expr.arg, &["toString", "valueOf"]);
    }
    self.ignore(&expr.arg);
  }
}
