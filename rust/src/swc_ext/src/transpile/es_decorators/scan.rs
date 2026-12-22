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

//! What the lowering of a class has to know about the code in it.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::Span;
use swc_common::errors::HANDLER;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::expressions::{gets_name, literal_key};

pub(super) fn error(span: Span, message: &str) {
  HANDLER.with(|handler| handler.struct_span_err(span, message).emit());
}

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
pub(super) fn is_lowered(class: &Class) -> bool {
  needs_state(class) || class.body.iter().any(ClassMember::is_auto_accessor)
}

/// Whether the lowered class can need variables for each evaluation, so that it is no longer a class expression that
/// gets its name from its position.
pub(super) fn needs_state(class: &Class) -> bool {
  !class.decorators.is_empty()
    || class.body.iter().any(|member| {
      is_decorated(member)
        || match member {
          ClassMember::AutoAccessor(AutoAccessor {
            key: Key::Public(key),
            value: Some(value),
            ..
          }) => gets_name(value) && literal_key(key).is_none(),
          ClassMember::ClassProp(ClassProp {
            key,
            value: Some(value),
            ..
          }) => literal_key(key).is_none() && anonymous_class(value).is_some_and(needs_state),
          _ => false,
        }
    })
}

/// The class that gets its name from its position.
pub(super) fn anonymous_class(value: &Expr) -> Option<&Class> {
  match value.unwrap_parens() {
    Expr::Class(ClassExpr { ident: None, class }) => Some(class),
    _ => None,
  }
}

/// How some code of a class depends on the function around the class.
#[derive(Default)]
pub(super) struct OuterCode {
  in_arrow: bool,
  /// Whether it uses `this`, `super`, `arguments` or `new.target` of the function.
  pub is_bound: bool,
  /// Whether it can suspend the function.
  pub suspends: bool,
}

impl OuterCode {
  pub fn of(node: &impl VisitWith<Self>) -> Self {
    let mut code = Self::default();
    node.visit_with(&mut code);
    code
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
    self.suspends |= !self.in_arrow;
    expr.visit_children_with(self);
  }

  /// Only the keys of a class belong to the code around it.
  fn visit_class(&mut self, class: &Class) {
    class.decorators.visit_with(self);
    class.super_class.visit_with(self);
    for member in &class.body {
      match member {
        ClassMember::AutoAccessor(accessor) => {
          accessor.decorators.visit_with(self);
          accessor.key.visit_with(self);
        }
        ClassMember::ClassProp(prop) => {
          prop.decorators.visit_with(self);
          prop.key.visit_with(self);
        }
        ClassMember::Method(method) => {
          method.function.decorators.visit_with(self);
          method.key.visit_with(self);
        }
        ClassMember::PrivateMethod(method) => method.function.decorators.visit_with(self),
        ClassMember::PrivateProp(prop) => prop.decorators.visit_with(self),
        _ => {}
      }
    }
  }

  fn visit_function(&mut self, _: &Function) {}

  fn visit_ident(&mut self, id: &Ident) {
    self.is_bound |= matches!(id.sym.as_str(), "arguments" | "await");
  }

  fn visit_meta_prop_expr(&mut self, expr: &MetaPropExpr) {
    self.is_bound |= expr.kind == MetaPropKind::NewTarget;
  }

  fn visit_super(&mut self, _: &Super) {
    self.is_bound = true;
  }

  fn visit_this_expr(&mut self, _: &ThisExpr) {
    self.is_bound = true;
  }

  fn visit_yield_expr(&mut self, expr: &YieldExpr) {
    self.suspends |= !self.in_arrow;
    expr.visit_children_with(self);
  }
}

/// Whether some code uses a variable.
pub(super) fn mentions(node: &impl VisitWith<Mentions>, id: &Ident) -> bool {
  let mut mentions = Mentions {
    id: id.to_id(),
    is_found: false,
  };
  node.visit_with(&mut mentions);
  mentions.is_found
}

pub(super) struct Mentions {
  id: Id,
  is_found: bool,
}

impl Visit for Mentions {
  noop_visit_type!();

  fn visit_ident(&mut self, id: &Ident) {
    self.is_found |= id.sym == self.id.0 && id.ctxt == self.id.1;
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

/// The private names that a class declares.
pub(super) fn declared_private_names(class: &Class) -> HashSet<Atom> {
  let names = class.body.iter().filter_map(|member| match member {
    ClassMember::AutoAccessor(AutoAccessor {
      key: Key::Private(name),
      ..
    }) => Some(&name.name),
    ClassMember::PrivateMethod(method) => Some(&method.key.name),
    ClassMember::PrivateProp(prop) => Some(&prop.key.name),
    _ => None,
  });
  names.cloned().collect()
}

/// Reports what a static block or the value of a static field cannot have, before they become a method that can.
pub(super) struct StaticCode;

impl Visit for StaticCode {
  noop_visit_type!();

  /// The names of an arrow function are the ones of the code around it, but it returns itself.
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    arrow.visit_children_with(&mut StaticNames);
  }

  fn visit_class(&mut self, class: &Class) {
    class.visit_with(&mut StaticNames);
  }

  fn visit_function(&mut self, _: &Function) {}

  fn visit_ident(&mut self, id: &Ident) {
    id.visit_with(&mut StaticNames);
  }

  fn visit_return_stmt(&mut self, stmt: &ReturnStmt) {
    error(stmt.span, "A static block has no 'return' statement");
  }
}

struct StaticNames;

impl Visit for StaticNames {
  noop_visit_type!();

  /// The members of a class have their own rules, which its other parts share with the code around it.
  fn visit_class(&mut self, class: &Class) {
    class.super_class.visit_with(self);
    for member in &class.body {
      match member {
        ClassMember::ClassProp(prop) => prop.key.visit_with(self),
        ClassMember::Method(method) => method.key.visit_with(self),
        _ => {}
      }
    }
  }

  fn visit_function(&mut self, _: &Function) {}

  fn visit_ident(&mut self, id: &Ident) {
    if id.sym == "arguments" {
      error(id.span, "A field and a static block have no 'arguments'");
    } else if id.sym == "await" {
      error(id.span, "The name 'await' is not allowed here");
    }
  }
}
