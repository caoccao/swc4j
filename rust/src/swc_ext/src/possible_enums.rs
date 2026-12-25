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

use crate::inference::skip_assertions;
use crate::symbols::{Symbols, Target, written_name};
use crate::type_only::is_instantiated_namespace_body;

/// The values of a constant enum that a namespace keeps at runtime.
pub(crate) struct HiddenEnum {
  /// The names of the enum and of its aliases in the namespace.
  pub names: Vec<Atom>,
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
  /// Remember the read of a member. The name of the enum is none if only the running program knows it.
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
      receiver: None,
      symbols,
    };
    uses.read(body);
    let passed = uses.into_passed();
    // An alias has the same object as its enum, so that many of them do not repeat the members.
    let mut names: BTreeMap<(usize, usize), Vec<Atom>> = BTreeMap::new();
    for ((namespace, name), scope) in enums {
      let is_passed = passed.as_ref().is_none_or(|passed| passed.contains(&namespace));
      let owner = owners.get(&namespace).filter(|_| is_passed);
      if owner.is_some_and(|owner| !owner.has_inherited(&name)) {
        names.entry((namespace, scope)).or_default().push(name);
      }
    }
    for ((namespace, scope), names) in names {
      let named: Vec<_> = names.iter().filter_map(|name| self.named.get(name)).collect();
      let is_read = |member: &Atom| self.unnamed.contains(member) || named.iter().any(|names| names.contains(member));
      let mut members = vec![];
      for member in symbols.enum_member_names(scope) {
        if is_read(&member)
          && let Some(value) = symbols.enum_literal(scope, &member)
        {
          members.push((member, value));
        }
      }
      if !members.is_empty() {
        let enums = hidden.entry(owners[&namespace].name).or_default();
        enums.push(HiddenEnum { names, members });
      }
    }
    hidden
  }
}

/// The declaration that creates a namespace.
#[derive(Clone, Copy)]
struct Owner {
  /// Whether it is a class or a function.
  is_callable: bool,
  /// Functions exist before all other statements.
  is_function: bool,
  /// The position of its name.
  name: Span,
}

impl Owner {
  /// Whether the object has a member with this name from JavaScript, e.g. `call` for a function. A program can read it from any
  /// object, so an enum with this name does not hide it.
  fn has_inherited(&self, name: &str) -> bool {
    let is_object_member = matches!(
      name,
      "__defineGetter__" | "__defineSetter__" | "__lookupGetter__" | "__lookupSetter__" | "__proto__"
    ) || crate::inference::is_object_member(name);
    let is_function_member = matches!(
      name,
      "apply" | "arguments" | "bind" | "call" | "caller" | "length" | "name" | "prototype"
    );
    is_object_member || self.is_callable && is_function_member
  }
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
  for (id, is_callable, is_function) in declared {
    let Some(scope) = symbols.declared_object(id) else {
      continue;
    };
    let owner = Owner {
      is_callable,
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
/// Every object of a class leads to the class, but only `new N()` creates one.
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
  /// The class whose static fields and blocks have it as `this`.
  receiver: Option<usize>,
  symbols: &'s Symbols<'a>,
}

impl NamespaceUses<'_, '_> {
  fn read(&mut self, body: &[ModuleItem]) {
    // Another script can use the names of a script.
    self.is_everywhere = self.symbols.is_script();
    body.visit_with(self);
  }

  /// The namespaces that other expressions can have, with the ones in them. There is no result if these are all.
  fn into_passed(self) -> Option<HashSet<usize>> {
    if self.is_everywhere {
      return None;
    }
    let mut left: Vec<_> = self.passed.into_iter().collect();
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
    if expr.is_this() {
      return self.receiver;
    }
    self.symbols.namespace_of(self.block, expr, self.cache)
  }

  fn pass_name(&mut self, id: &Ident) {
    let scope = self.namespace(&id.clone().into());
    self.passed.extend(scope);
  }

  /// A function of a namespace gets it as `this`.
  fn call(&mut self, callee: &Expr) {
    let object = match skip_assertions(callee) {
      Expr::Member(member) => &member.obj,
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Member(member) => &member.obj,
        OptChainBase::Call(_) => return,
      },
      _ => return,
    };
    self.convert(object);
  }

  /// An operator such as `+N` can call a function of the namespace, e.g. `valueOf`.
  fn convert(&mut self, object: &Expr) {
    let scope = self.namespace(skip_assertions(object));
    self.called.extend(scope);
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

  /// Whether a call only tells something about its first argument, e.g. `Object.keys(N)`.
  fn is_reflection(&self, call: &CallExpr, callee: &Expr) -> bool {
    match self.global_function(callee) {
      Some(("JSON", "stringify")) => call.args.len() == 1,
      Some((
        "Object",
        "getOwnPropertyNames" | "getOwnPropertySymbols" | "hasOwn" | "isExtensible" | "isFrozen" | "isSealed" | "keys",
      )) => true,
      Some(("Reflect", "has" | "isExtensible" | "ownKeys")) => true,
      _ => false,
    }
  }

  /// Visit a static field or a static block, whose code has the class as `this`.
  fn static_code<T: VisitWith<Self>>(&mut self, class: Option<usize>, code: &T) {
    let outer = std::mem::replace(&mut self.receiver, class);
    code.visit_children_with(self);
    self.receiver = outer;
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
}

fn has_decorators(function: &Function) -> bool {
  !function.decorators.is_empty() || function.params.iter().any(|param| !param.decorators.is_empty())
}

impl Visit for NamespaceUses<'_, '_> {
  noop_visit_type!();

  fn visit_bin_expr(&mut self, expr: &BinExpr) {
    let (left, right) = (&*expr.left, &*expr.right);
    match expr.op {
      BinaryOp::EqEqEq | BinaryOp::NotEqEq => {
        self.ignore(left);
        self.ignore(right);
      }
      BinaryOp::EqEq | BinaryOp::NotEq => {
        self.convert(left);
        self.convert(right);
        self.ignore(left);
        self.ignore(right);
      }
      BinaryOp::In => {
        self.convert(left);
        self.ignore(left);
        self.ignore(right);
      }
      BinaryOp::InstanceOf => {
        // The class on the right can have a function `Symbol.hasInstance`, which gets the value on the left.
        left.visit_with(self);
        self.convert(right);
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
    let is_reflection = self.is_reflection(call, callee);
    for (index, arg) in call.args.iter().enumerate() {
      if is_reflection && index == 0 && arg.spread.is_none() {
        // `JSON.stringify(N)` calls `N.toJSON()`.
        self.convert(&arg.expr);
        self.ignore(&arg.expr);
      } else {
        arg.expr.visit_with(self);
      }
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
    if let Some(scope) = self.namespace(expr) {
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

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    let Some(scope) = self.namespace(skip_assertions(&member.obj)) else {
      return member.visit_children_with(self);
    };
    // Without its name, the member can be a nested namespace.
    if written_name(&member.prop).is_none() {
      self.passed.insert(scope);
    }
    member.prop.visit_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    // It has a `this` of its own.
    let outer = self.receiver.take();
    function.visit_children_with(self);
    self.receiver = outer;
  }

  fn visit_opt_call(&mut self, call: &OptCall) {
    self.call(&call.callee);
    self.ignore(&call.callee);
    call.args.visit_with(self);
  }

  fn visit_prop(&mut self, prop: &Prop) {
    match prop {
      Prop::Shorthand(id) => self.pass_name(id),
      _ => prop.visit_children_with(self),
    }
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
    decl.body.visit_with(self);
  }

  fn visit_ts_namespace_decl(&mut self, decl: &TsNamespaceDecl) {
    decl.body.visit_with(self);
  }

  fn visit_unary_expr(&mut self, expr: &UnaryExpr) {
    if matches!(expr.op, UnaryOp::Minus | UnaryOp::Plus | UnaryOp::Tilde) {
      self.convert(&expr.arg);
    }
    self.ignore(&expr.arg);
  }
}
