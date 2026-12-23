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

//! A class whose evaluation waits or yields.
//!
//! Only the function around the class can do that, so the variables of the evaluation cannot belong to a function of
//! their own. Instead, the class is a part of another one, and all code that can run later uses its static properties:
//!
//! ```js
//! async function f() { class C { @d x = 1; [await k()]() { return C; } } }
//! // becomes
//! async function f() {
//!   let _class, _decorators, _apply, _Scope;
//!   let C = class {
//!     static [(_class = class C {
//!       static {
//!         _apply = () => { ... };
//!       }
//!       x = _runInitializers(this, _Scope._init_x, 1);
//!       [(_decorators = [void 0, d], await k())]() { return _Scope._C; }
//!     }, "_")];
//!     static _init_x = [];
//!     static _read;
//!     static _value;
//!     static get _C() { return _Scope._read(); }
//!     static {
//!       _Scope = this;
//!       _Scope._read = () => C;
//!       _apply();
//!       const C = _class;
//!       _Scope._value = C;
//!     }
//!   }._value;
//! }
//! ```
//!
//! The function around the class declares the variables. It runs only once at a time, so they are safe until the evaluation
//! ends. A loop with such a class in its head gets variables for each iteration, see `loops`. If the keys or the base of the
//! class use its name, `_Scope` first is an object whose accessor `_C` fails, as reading the name does at that time.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::class::{method, private_ident, wrap};
use super::expressions::{Name, assign, names_value, sequence, static_block, this, without_name};
use super::scan::{anonymous_class, mentions};
use super::statics::{PrivateStatics, evaluated_in_key};
use super::transform::Classes;
use crate::transpile::names::reserve;

pub(super) struct Suspended {
  /// The variable of the name, and the one of the file that has its value when the evaluation starts.
  pub arg: Option<(Ident, Ident)>,
  /// The base class, if it runs before all of the class.
  pub base: Option<(Ident, Box<Expr>)>,
  pub class: Box<Class>,
  /// The name of the class in its code, and the constant with its value.
  pub constant: Option<(Ident, Ident)>,
  pub final_class: Ident,
  pub ident: Option<Ident>,
  /// Whether a decorator provides the final class.
  pub is_replaceable: bool,
  pub name: Option<Name>,
  /// What runs after the evaluation of the class.
  pub stmts: Vec<Stmt>,
  pub variables: Vec<(Ident, Option<Expr>)>,
  pub wrappers: Vec<PrivateStatics>,
}

impl Suspended {
  pub fn into_expr(self, classes: &mut Classes) -> Expr {
    let Self {
      arg,
      mut base,
      mut class,
      constant,
      final_class,
      ident,
      is_replaceable,
      name,
      mut stmts,
      mut variables,
      mut wrappers,
    } = self;
    let scope = private_ident("_Scope");
    // The name of the outer class could be the scope, too. But tools such as esbuild replace the name of a class in its own
    // keys with an error, even in functions that run later.
    let has_early_use = |(id, _): &(Ident, Ident)| {
      let base = base.as_ref().map(|(_, base)| base);
      let keys = class.body.iter().filter_map(member_key);
      mentions(&class.super_class, id)
        || base.is_some_and(|base| mentions(base, id))
        || keys.into_iter().any(|key| mentions(key, id))
    };
    let has_early_use = constant.as_ref().is_some_and(has_early_use);
    let mut names = HashSet::new();
    let [read, value] = ["_read", "_value"].map(|name| reserve(&mut names, name));
    let mut members = vec![];
    let mut target = final_class.clone();
    let mut exprs = vec![];
    if let Some((id, constant)) = constant {
      let mut names_of_classes = AssignedNames {
        classes: &mut *classes,
        constant: id.to_id(),
      };
      class.visit_mut_with(&mut names_of_classes);
      base
        .iter_mut()
        .for_each(|(_, base)| base.visit_mut_with(&mut names_of_classes));
      let property = reserve(&mut names, &format!("_{}", id.sym));
      if has_early_use {
        exprs.push(assign(scope.clone(), uninitialized_object(&id, &property)));
      }
      let mut properties = Properties {
        constant: Some(id.to_id()),
        is_assigned: false,
        names: HashMap::from([(id.to_id(), property.clone())]),
        scope: &scope,
      };
      class.visit_mut_with(&mut properties);
      base
        .iter_mut()
        .for_each(|(_, base)| base.visit_mut_with(&mut properties));
      // Reading the constant too early is an error.
      let call = property_of(&scope, &read).as_call(DUMMY_SP, vec![]);
      let key = PropName::Ident(property.into());
      let getter = method(
        key.clone(),
        MethodKind::Getter,
        true,
        vec![],
        vec![call.into_return_stmt().into()],
      );
      members.push(ClassMember::Method(getter));
      if properties.is_assigned {
        // An assignment always is, but the time decides about its kind.
        let write = reserve(&mut names, "_write");
        let value = private_ident("_value");
        let call = property_of(&scope, &write).as_call(DUMMY_SP, vec![Expr::from(value.clone()).as_arg()]);
        let setter = method(
          key,
          MethodKind::Setter,
          true,
          vec![value.clone()],
          vec![call.into_stmt()],
        );
        members.extend([ClassMember::Method(setter), static_field(&write, None)]);
        let writer = ArrowExpr {
          params: vec![value.clone().into()],
          body: Box::new(ArrowFunctionBody::Expr(Box::new(assign(
            constant.clone(),
            value.into(),
          )))),
          ..Default::default()
        };
        stmts.insert(0, set_property(&scope, &write, writer.into()));
      }
      let reader = ArrowExpr {
        body: Box::new(ArrowFunctionBody::Expr(Box::new(constant.clone().into()))),
        ..Default::default()
      };
      stmts.insert(0, set_property(&scope, &read, reader.into()));
      members.push(static_field(&read, None));
      target = constant;
    }
    stmts.push(set_property(&scope, &value, target.into()));
    members.push(static_field(&value, None));

    // What the methods and the fields of the objects use lives longer than the evaluation. The keys run before the scope
    // exists.
    let known: HashSet<_> = variables.iter().map(|(id, _)| id.to_id()).collect();
    let (mut uses, mut key_uses) = (Uses::new(&known), Uses::new(&known));
    for member in &class.body {
      visit_later_code(member, &mut uses);
      if let Some(key) = member_key(member) {
        key.visit_with(&mut key_uses);
      }
    }
    for wrapper in &wrappers {
      wrapper.members.visit_with(&mut uses);
    }
    let mut properties = Properties {
      constant: None,
      is_assigned: false,
      names: HashMap::new(),
      scope: &scope,
    };
    if let Some((name, shared_name)) = arg {
      exprs.push(assign(name.clone(), shared_name.into()));
      classes.temporaries.push(name);
    }
    for (id, mut value) in std::mem::take(&mut variables) {
      let is_in_key = key_uses.found.contains(&id.to_id());
      let lives_longer = uses.found.contains(&id.to_id());
      if lives_longer {
        let property = reserve(&mut names, &id.sym);
        properties.names.insert(id.to_id(), property.clone());
        let value = if is_in_key {
          Some(id.clone().into())
        } else {
          value.take()
        };
        members.push(static_field(&property, value));
      }
      if is_in_key || !lives_longer {
        exprs.extend(value.map(|value| assign(id.clone(), value)));
        classes.temporaries.push(id);
      }
    }
    for member in &mut class.body {
      visit_mut_static_and_later_code(member, &mut properties);
    }
    for wrapper in &mut wrappers {
      wrapper.members.visit_mut_with(&mut properties);
    }
    stmts.visit_mut_with(&mut properties);

    if let Some((id, base)) = base {
      exprs.push(assign(id.clone(), *base));
      classes.temporaries.push(id);
    }
    let mut class: Expr = ClassExpr { ident, class }.into();
    if let Some(name) = name {
      class = classes.with_name(class, &name);
    }
    if !is_replaceable {
      class = assign(final_class, without_name(class));
    }
    let (mut class, id) = wrap(class, wrappers, &mut variables);
    if let Some(id) = id {
      class = assign(id.clone(), class);
      classes.temporaries.push(id);
    }
    classes.temporaries.extend(variables.into_iter().map(|(id, _)| id));
    members.insert(0, evaluated_in_key(sequence(exprs, class)));
    stmts.insert(0, assign(scope.clone(), this()).into_stmt());
    classes.temporaries.push(scope);
    members.push(static_block(stmts));
    let scope = ClassExpr {
      ident: None,
      class: Box::new(Class {
        body: members,
        ..Default::default()
      }),
    };
    Expr::from(scope).make_member(value.into()).into()
  }
}

/// `_Scope._name`
fn property_of(scope: &Ident, name: &Atom) -> MemberExpr {
  scope.clone().make_member(name.clone().into())
}

/// `_Scope._name = value;`
fn set_property(scope: &Ident, name: &Atom, value: Expr) -> Stmt {
  let target = property_of(scope, name);
  value.make_assign_to(AssignOp::Assign, target.into()).into_stmt()
}

fn static_field(name: &Atom, value: Option<Expr>) -> ClassMember {
  ClassMember::ClassProp(ClassProp {
    key: PropName::Ident(name.clone().into()),
    is_static: true,
    value: value.map(Box::new),
    ..Default::default()
  })
}

/// Visits the code of a class that can run after its evaluation. Its static code already waits for that.
fn visit_later_code(member: &ClassMember, visitor: &mut Uses) {
  match member {
    ClassMember::ClassProp(prop) => prop.value.visit_with(visitor),
    ClassMember::Method(method) => method.function.visit_with(visitor),
    ClassMember::StaticBlock(_) => {}
    member => member.visit_with(visitor),
  }
}

/// Visits everything but the keys.
fn visit_mut_static_and_later_code(member: &mut ClassMember, visitor: &mut Properties) {
  match member {
    ClassMember::ClassProp(prop) => prop.value.visit_mut_with(visitor),
    ClassMember::Method(method) => method.function.visit_mut_with(visitor),
    member => member.visit_mut_with(visitor),
  }
}

fn member_key(member: &ClassMember) -> Option<&PropName> {
  match member {
    ClassMember::ClassProp(prop) => Some(&prop.key),
    ClassMember::Method(method) => Some(&method.key),
    _ => None,
  }
}

/// `{ get C() { return value; }, set C(_value) { throw new TypeError("Assignment to constant variable."); } }`
pub(super) fn constant_object(name: &Ident, value: &Ident) -> Expr {
  let read = Expr::from(value.clone()).into_return_stmt().into();
  let write = throw("TypeError", "Assignment to constant variable.");
  accessors(&name.sym, read, write)
}

/// An object whose accessor fails like a class before its evaluation ends.
fn uninitialized_object(name: &Ident, property: &Atom) -> Expr {
  let message = format!("Cannot access '{}' before initialization", name.sym);
  let [read, write] = [(); 2].map(|_| throw("ReferenceError", &message));
  accessors(property, read, write)
}

/// `throw new Error("message");`
fn throw(name: &str, message: &str) -> Stmt {
  let error = NewExpr {
    span: DUMMY_SP,
    callee: Box::new(Ident::new(name.into(), DUMMY_SP, super::helpers::UsedHelpers::context()).into()),
    args: Some(vec![Expr::from(Str::from(message)).as_arg()]),
    ..Default::default()
  };
  ThrowStmt {
    span: DUMMY_SP,
    arg: Box::new(error.into()),
  }
  .into()
}

/// `{ get name() { read }, set name(_value) { write } }`
fn accessors(name: &Atom, read: Stmt, write: Stmt) -> Expr {
  let key = PropName::Ident(name.clone().into());
  let function = |params: Vec<Param>, stmt: Stmt| {
    let stmts = vec![stmt];
    Box::new(Function {
      params,
      body: Some(FunctionBody { span: DUMMY_SP, stmts }),
      ..Default::default()
    })
  };
  let getter = GetterProp {
    span: DUMMY_SP,
    key: key.clone(),
    function: function(vec![], read),
  };
  let setter = SetterProp {
    span: DUMMY_SP,
    key,
    function: function(vec![Pat::from(private_ident("_value")).into()], write),
  };
  ObjectLit {
    span: DUMMY_SP,
    props: [Prop::from(getter), setter.into()]
      .map(|prop| Box::new(prop).into())
      .into(),
  }
  .into()
}

impl Classes {
  /// Replaces the name of a class, which is a constant, with the property of an object from `constant_object`.
  pub fn replace_constant(&mut self, code: &mut Expr, name: &Ident, object: &Ident) {
    code.visit_mut_with(&mut AssignedNames {
      classes: self,
      constant: name.to_id(),
    });
    code.visit_mut_with(&mut Properties {
      constant: Some(name.to_id()),
      is_assigned: false,
      names: HashMap::from([(name.to_id(), name.sym.clone())]),
      scope: object,
    });
  }
}

/// The variables that some code uses.
struct Uses<'a> {
  found: HashSet<Id>,
  known: &'a HashSet<Id>,
}

impl<'a> Uses<'a> {
  fn new(known: &'a HashSet<Id>) -> Self {
    Self {
      found: HashSet::new(),
      known,
    }
  }
}

impl Visit for Uses<'_> {
  noop_visit_type!();

  fn visit_ident(&mut self, id: &Ident) {
    let id = id.to_id();
    if self.known.contains(&id) {
      self.found.insert(id);
    }
  }
}

/// The name in parentheses is a target like the name itself.
fn target_name(target: &SimpleAssignTarget) -> Option<&Ident> {
  match target {
    SimpleAssignTarget::Ident(id) => Some(&id.id),
    SimpleAssignTarget::Paren(paren) => paren.expr.unwrap_parens().as_ident(),
    _ => None,
  }
}

/// Names the anonymous classes that the code assigns to a constant, because the property that replaces it does not. Their
/// static blocks run before the assignment fails.
struct AssignedNames<'a> {
  classes: &'a mut Classes,
  constant: Id,
}

impl AssignedNames<'_> {
  fn name(&mut self, id: &Ident, value: &mut Expr) {
    if id.to_id() == self.constant && anonymous_class(value).is_some() {
      let name = Name::new(Str::from(id.sym.clone()), false);
      *value = self.classes.with_name(value.take(), &name);
    }
  }
}

impl VisitMut for AssignedNames<'_> {
  noop_visit_mut_type!();

  fn visit_mut_assign_expr(&mut self, assign: &mut AssignExpr) {
    assign.visit_mut_children_with(self);
    if names_value(assign.op)
      && let Some(id) = assign.left.as_ident()
    {
      self.name(id, &mut assign.right);
    }
  }

  fn visit_mut_assign_pat(&mut self, pat: &mut AssignPat) {
    pat.visit_mut_children_with(self);
    if let Pat::Ident(id) = &*pat.left {
      self.name(id, &mut pat.right);
    }
  }

  fn visit_mut_assign_pat_prop(&mut self, prop: &mut AssignPatProp) {
    prop.visit_mut_children_with(self);
    if let Some(value) = &mut prop.value {
      self.name(&prop.key, value);
    }
  }
}

/// Replaces variables with the static properties of a class around them.
struct Properties<'a> {
  /// The name of the class, which code of the source can try to assign.
  constant: Option<Id>,
  is_assigned: bool,
  names: HashMap<Id, Atom>,
  scope: &'a Ident,
}

impl Properties<'_> {
  fn get(&self, id: &Ident) -> Option<MemberExpr> {
    let name = self.names.get(&id.to_id())?;
    Some(property_of(self.scope, name))
  }

  fn is_constant(&self, id: &Ident) -> bool {
    self.constant.as_ref().is_some_and(|constant| id.to_id() == *constant)
  }

  /// The target of an assignment. The one to the name of the class fails, but only after everything that provides its
  /// value. The scope may not even exist yet, so another object leads to it:
  /// `({ set _(value) { _Scope._C = value; } })._`
  fn target(&mut self, id: &Ident) -> Option<MemberExpr> {
    let target = self.get(id)?;
    if !self.is_constant(id) {
      return Some(target);
    }
    self.is_assigned = true;
    let value = private_ident("_value");
    let assignment = Expr::from(value.clone()).make_assign_to(AssignOp::Assign, target.into());
    let setter = SetterProp {
      span: DUMMY_SP,
      key: PropName::Ident("_".into()),
      function: Box::new(Function {
        params: vec![Pat::from(value).into()],
        body: Some(FunctionBody {
          span: DUMMY_SP,
          stmts: vec![assignment.into_stmt()],
        }),
        ..Default::default()
      }),
    };
    let object = ObjectLit {
      span: DUMMY_SP,
      props: vec![PropOrSpread::Prop(Box::new(Prop::Setter(setter)))],
    };
    Some(object.make_member("_".into()))
  }

  /// `(0, _Scope._name)()` does not pass the scope as `this`.
  fn callee(&self, callee: &mut Expr) {
    if let Expr::Ident(id) = callee.unwrap_parens()
      && let Some(member) = self.get(id)
    {
      *callee = sequence([0.into()], member.into());
    }
  }

  fn jsx(&self, id: &Ident) -> Option<JSXMemberExpr> {
    let name = self.names.get(&id.to_id())?;
    Some(JSXMemberExpr {
      span: id.span,
      obj: JSXObject::Ident(self.scope.clone()),
      prop: name.clone().into(),
    })
  }
}

impl VisitMut for Properties<'_> {
  noop_visit_mut_type!();

  fn visit_mut_assign_expr(&mut self, assign: &mut AssignExpr) {
    // Every other operator reads the variable first.
    if assign.op == AssignOp::Assign
      && let AssignTarget::Simple(target) = &assign.left
      && let Some(target) = target_name(target).cloned().and_then(|id| self.target(&id))
    {
      assign.left = target.into();
    }
    assign.visit_mut_children_with(self);
  }

  fn visit_mut_callee(&mut self, callee: &mut Callee) {
    if let Callee::Expr(callee) = callee {
      self.callee(callee);
    }
    callee.visit_mut_children_with(self);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match expr.as_ident().and_then(|id| self.get(id)) {
      Some(member) => *expr = member.into(),
      None => expr.visit_mut_children_with(self),
    }
  }

  /// A name that starts with a lowercase letter is the one of an HTML element.
  fn visit_mut_jsx_element_name(&mut self, name: &mut JSXElementName) {
    match name {
      JSXElementName::Ident(id) if !id.sym.starts_with(|c: char| c.is_ascii_lowercase()) => {
        if let Some(member) = self.jsx(id) {
          *name = JSXElementName::JSXMemberExpr(member);
        }
      }
      name => name.visit_mut_children_with(self),
    }
  }

  fn visit_mut_jsx_object(&mut self, object: &mut JSXObject) {
    match object {
      JSXObject::Ident(id) => {
        if let Some(member) = self.jsx(id) {
          *object = JSXObject::JSXMemberExpr(Box::new(member));
        }
      }
      object => object.visit_mut_children_with(self),
    }
  }

  fn visit_mut_object_pat_prop(&mut self, prop: &mut ObjectPatProp) {
    prop.visit_mut_children_with(self);
    if let ObjectPatProp::Assign(AssignPatProp { span, key, value }) = prop
      && let Some(member) = self.target(&key.id)
    {
      let target = Pat::Expr(Box::new(member.into()));
      let pat = match value.take() {
        Some(right) => AssignPat {
          span: *span,
          left: Box::new(target),
          right,
        }
        .into(),
        None => target,
      };
      *prop = ObjectPatProp::KeyValue(KeyValuePatProp {
        key: PropName::Ident(key.id.take().into()),
        value: Box::new(pat),
      });
    }
  }

  fn visit_mut_opt_call(&mut self, call: &mut OptCall) {
    self.callee(&mut call.callee);
    call.visit_mut_children_with(self);
  }

  fn visit_mut_pat(&mut self, pat: &mut Pat) {
    let id = match &*pat {
      Pat::Expr(expr) => expr.unwrap_parens().as_ident(),
      Pat::Ident(id) => Some(&id.id),
      _ => None,
    };
    match id.cloned().and_then(|id| self.target(&id)) {
      Some(member) => *pat = Pat::Expr(Box::new(member.into())),
      None => pat.visit_mut_children_with(self),
    }
  }

  fn visit_mut_prop(&mut self, prop: &mut Prop) {
    match prop {
      Prop::Shorthand(id) => {
        if let Some(member) = self.get(id) {
          *prop = Prop::KeyValue(KeyValueProp {
            key: PropName::Ident(id.take().into()),
            value: Box::new(member.into()),
          });
        }
      }
      prop => prop.visit_mut_children_with(self),
    }
  }

  fn visit_mut_simple_assign_target(&mut self, target: &mut SimpleAssignTarget) {
    let Some(id) = target_name(target) else {
      return target.visit_mut_children_with(self);
    };
    self.is_assigned |= self.is_constant(id);
    if let Some(member) = self.get(id) {
      *target = member.into();
    }
  }

  fn visit_mut_tagged_tpl(&mut self, template: &mut TaggedTpl) {
    self.callee(&mut template.tag);
    template.visit_mut_children_with(self);
  }

  fn visit_mut_update_expr(&mut self, update: &mut UpdateExpr) {
    let id = update.arg.unwrap_parens().as_ident();
    self.is_assigned |= id.is_some_and(|id| self.is_constant(id));
    update.visit_mut_children_with(self);
  }
}
