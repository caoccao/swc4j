/*
* Copyright (c) 2026-2027. caoccao.com Sam Cao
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

//! What the lowering of a class has to know about the code in it.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::SyntaxContext;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::expressions::literal_key;
use crate::transpile::names::is_direct_eval;

pub(super) fn is_decorated(member: &ClassMember) -> bool {
  match member {
    ClassMember::AutoAccessor(accessor) => !accessor.decorators.is_empty(),
    ClassMember::ClassProp(prop) => !prop.decorators.is_empty(),
    ClassMember::Method(method) => !method.function.decorators.is_empty(),
    ClassMember::PrivateMethod(method) => !method.function.decorators.is_empty(),
    ClassMember::PrivateProp(prop) => !prop.decorators.is_empty(),
    _ => false,
  }
}

/// Whether a class changes at all. Engines do not know `accessor` either.
pub(in crate::transpile) fn is_lowered(class: &Class) -> bool {
  let is_lowered = |member: &ClassMember| member.is_auto_accessor() || is_decorated(member);
  !class.decorators.is_empty() || class.body.iter().any(is_lowered)
}

/// The class that gets its name from its position.
pub(super) fn anonymous_class(value: &Expr) -> Option<&Class> {
  match value.unwrap_parens() {
    Expr::Class(ClassExpr { ident: None, class }) => Some(class),
    _ => None,
  }
}

pub(super) fn anonymous_class_mut(mut value: &mut Expr) -> Option<&mut Class> {
  while let Expr::Paren(paren) = value {
    value = &mut paren.expr;
  }
  match value {
    Expr::Class(ClassExpr { ident: None, class }) => Some(class),
    _ => None,
  }
}

/// Whether a class has a static method or accessor instead of the name of its position.
pub(super) fn has_static_name(class: &Class) -> bool {
  class.body.iter().any(|member| {
    let key = match member {
      ClassMember::AutoAccessor(AutoAccessor {
        key: Key::Public(key),
        is_static: true,
        ..
      }) => key,
      ClassMember::Method(ClassMethod {
        key, is_static: true, ..
      }) => key,
      _ => return false,
    };
    literal_key(key).is_some_and(|key| key.value == "name")
  })
}

/// Visits the parts of a class that belong to the code around it.
fn visit_outer_parts<V: Visit>(class: &Class, visitor: &mut V) {
  class.decorators.visit_with(visitor);
  class.super_class.visit_with(visitor);
  for member in &class.body {
    match member {
      ClassMember::AutoAccessor(accessor) => {
        accessor.decorators.visit_with(visitor);
        accessor.key.visit_with(visitor);
      }
      ClassMember::ClassProp(prop) => {
        prop.decorators.visit_with(visitor);
        prop.key.visit_with(visitor);
      }
      ClassMember::Method(method) => {
        method.function.decorators.visit_with(visitor);
        method.key.visit_with(visitor);
      }
      ClassMember::PrivateMethod(method) => method.function.decorators.visit_with(visitor),
      ClassMember::PrivateProp(prop) => prop.decorators.visit_with(visitor),
      _ => {}
    }
  }
}

/// How some code of a class depends on the function around it.
#[derive(Default)]
pub(super) struct OuterCode {
  in_arrow: bool,
  /// Whether it waits for a promise.
  pub awaits: bool,
  pub has_direct_eval: bool,
  /// Whether it uses `await` as a name, which only a script can do.
  pub has_await_name: bool,
  has_names: bool,
  pub has_super: bool,
  /// Whether it uses `new.target`.
  pub has_target: bool,
  pub yields: bool,
}

impl OuterCode {
  pub fn of(node: &impl VisitWith<Self>) -> Self {
    let mut code = Self::default();
    node.visit_with(&mut code);
    code
  }

  /// Whether it can use `this`, `super`, `arguments` or `new.target` of the function.
  pub fn is_bound(&self) -> bool {
    self.has_direct_eval || self.has_names || self.has_super
  }

  /// Whether it can run in a static block of the class, which has the environment of a method and cannot wait.
  pub fn is_movable(&self) -> bool {
    !self.is_bound() && !self.awaits && !self.yields
  }
}

impl Visit for OuterCode {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    let parent = std::mem::replace(&mut self.in_arrow, true);
    arrow.visit_children_with(self);
    self.in_arrow = parent;
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    self.awaits |= !self.in_arrow;
    expr.visit_children_with(self);
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    self.has_direct_eval |= is_direct_eval(call);
    call.visit_children_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    visit_outer_parts(class, self);
  }

  fn visit_function(&mut self, _: &Function) {}

  fn visit_ident(&mut self, id: &Ident) {
    self.has_await_name |= id.sym == "await";
    self.has_names |= matches!(id.sym.as_str(), "arguments" | "await");
  }

  fn visit_meta_prop_expr(&mut self, expr: &MetaPropExpr) {
    self.has_target |= expr.kind == MetaPropKind::NewTarget;
    self.has_names |= self.has_target;
  }

  fn visit_super(&mut self, _: &Super) {
    self.has_super = true;
  }

  fn visit_this_expr(&mut self, _: &ThisExpr) {
    self.has_names = true;
  }

  fn visit_yield_expr(&mut self, expr: &YieldExpr) {
    self.yields |= !self.in_arrow;
    expr.visit_children_with(self);
  }
}

/// Whether some code can use a variable.
pub(super) fn mentions(node: &impl VisitWith<Mentions>, id: &Ident) -> bool {
  let mut mentions = Mentions::new(id);
  node.visit_with(&mut mentions);
  mentions.is_found
}

/// Whether some code can use any variable with a name.
pub(super) fn mentions_name(node: &impl VisitWith<Mentions>, name: &Atom) -> bool {
  let mut mentions = Mentions {
    context: None,
    is_found: false,
    name: name.clone(),
  };
  node.visit_with(&mut mentions);
  mentions.is_found
}

/// Whether the decorators of a class can run code that uses its name. Its static fields and blocks run after them.
pub(super) fn can_decorators_mention(class: &Class, id: &Ident) -> bool {
  let mut mentions = Mentions::new(id);
  visit_outer_parts(class, &mut mentions);
  for member in &class.body {
    match member {
      ClassMember::AutoAccessor(accessor) if !accessor.is_static => accessor.value.visit_with(&mut mentions),
      ClassMember::ClassProp(prop) if !prop.is_static => prop.value.visit_with(&mut mentions),
      ClassMember::Constructor(_) | ClassMember::Method(_) | ClassMember::PrivateMethod(_) => {
        member.visit_with(&mut mentions)
      }
      ClassMember::PrivateProp(prop) if !prop.is_static => prop.value.visit_with(&mut mentions),
      _ => {}
    }
  }
  mentions.is_found
}

pub(super) struct Mentions {
  context: Option<SyntaxContext>,
  is_found: bool,
  name: Atom,
}

impl Mentions {
  fn new(id: &Ident) -> Self {
    Self {
      context: Some(id.ctxt),
      is_found: false,
      name: id.sym.clone(),
    }
  }
}

impl Visit for Mentions {
  noop_visit_type!();

  fn visit_call_expr(&mut self, call: &CallExpr) {
    self.is_found |= is_direct_eval(call);
    call.visit_children_with(self);
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.is_found |= id.sym == self.name && self.context.is_none_or(|context| id.ctxt == context);
  }
}

/// A nested class introduces private bindings for its body, but not for its heritage expression.
/// Direct eval can refer to any private name still in scope, even if it occurs only in a string.
pub(super) struct PrivateReferences {
  visible: HashSet<Atom>,
  found: bool,
}

impl PrivateReferences {
  pub fn uses(expr: &Expr, names: &HashSet<Atom>) -> bool {
    let mut refs = Self {
      visible: names.clone(),
      found: false,
    };
    expr.visit_with(&mut refs);
    refs.found
  }
}

impl Visit for PrivateReferences {
  noop_visit_type!();

  fn visit_call_expr(&mut self, call: &CallExpr) {
    self.found |= is_direct_eval(call) && !self.visible.is_empty();
    call.visit_children_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    class.decorators.visit_with(self);
    class.super_class.visit_with(self);
    let shadowed: Vec<_> = declared_private_names(class)
      .into_iter()
      .filter(|name| self.visible.remove(name))
      .collect();
    class.body.visit_with(self);
    self.visible.extend(shadowed);
  }

  fn visit_private_name(&mut self, name: &PrivateName) {
    self.found |= self.visible.contains(&name.name);
  }
}

/// The private names that some code uses or declares.
#[derive(Default)]
pub(super) struct PrivateNames(pub HashSet<Atom>);

impl PrivateNames {
  pub fn of(node: &impl VisitWith<Self>) -> HashSet<Atom> {
    let mut names = Self::default();
    node.visit_with(&mut names);
    names.0
  }
}

impl Visit for PrivateNames {
  noop_visit_type!();

  fn visit_private_name(&mut self, name: &PrivateName) {
    self.0.insert(name.name.clone());
  }
}

pub(super) fn declared_private_names(class: &Class) -> HashSet<Atom> {
  let names = class.body.iter().filter_map(|member| match member {
    ClassMember::AutoAccessor(AutoAccessor {
      key: Key::Private(key), ..
    }) => Some(key.name.clone()),
    ClassMember::PrivateMethod(method) => Some(method.key.name.clone()),
    ClassMember::PrivateProp(prop) => Some(prop.key.name.clone()),
    _ => None,
  });
  names.collect()
}

/// Whether strict mode, which all code of a class has, can change what some code does.
pub(super) fn depends_on_strict_mode(node: &impl VisitWith<StrictCode>) -> bool {
  let mut code = StrictCode(false);
  node.visit_with(&mut code);
  code.0
}

/// Assignments can fail, a function has another `this`, and the code of a direct `eval()` can do both.
pub(super) struct StrictCode(bool);

impl Visit for StrictCode {
  noop_visit_type!();

  fn visit_assign_expr(&mut self, _: &AssignExpr) {
    self.0 = true;
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    self.0 |= is_direct_eval(call);
    call.visit_children_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    visit_outer_parts(class, self);
  }

  fn visit_for_head(&mut self, head: &ForHead) {
    self.0 |= head.is_pat();
    head.visit_children_with(self);
  }

  fn visit_function(&mut self, _: &Function) {
    self.0 = true;
  }

  fn visit_unary_expr(&mut self, unary: &UnaryExpr) {
    self.0 |= unary.op == UnaryOp::Delete;
    unary.visit_children_with(self);
  }

  fn visit_update_expr(&mut self, _: &UpdateExpr) {
    self.0 = true;
  }
}
