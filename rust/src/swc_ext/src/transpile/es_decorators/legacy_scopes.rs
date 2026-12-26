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

//! What the code of legacy decorators uses of the function around it.
//!
//! The decorators of a member can use the names that only exist in the class: its private names, and the name of a class
//! expression, which is a constant. An arrow created in a computed key can capture the private environment and the
//! lexical bindings of the surrounding function together. For a static block, thunks supply `this` and `arguments`.
//!
//! ```js
//! const C = class X { @(() => f(this, X)) x; };
//! // becomes
//! let _this, _class;
//! const C = (_this = () => this, _class = class X {
//!   x;
//!   static {
//!     _ts_decorate([() => f(_this(), X)], this.prototype, "x", void 0);
//!   }
//! }, _class);
//! ```

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_visit::{VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::class::private_ident;
use super::expressions::{call, this};
use super::helpers::UsedHelpers;
use super::scan::{OuterCode, mentions};

/// The name of a function that legacy decorators need, if an expression is a call of it.
fn helper_name(expr: &Expr) -> Option<&str> {
  match expr {
    Expr::Call(CallExpr {
      callee: Callee::Expr(callee),
      ..
    }) => callee
      .as_ident()
      .filter(|id| id.ctxt == UsedHelpers::context())
      .map(|id| id.sym.as_str()),
    _ => None,
  }
}

/// The list of `_ts_decorate([...], target, key, descriptor)`.
fn list(call: &Expr) -> impl Iterator<Item = &Expr> {
  let list = match call {
    Expr::Call(call) => call.args.first().and_then(|list| list.expr.as_array()),
    _ => None,
  };
  let elems = list.into_iter().flat_map(|list| list.elems.iter().flatten());
  elems.map(|elem| &*elem.expr)
}

fn list_mut(call: &mut Expr) -> impl Iterator<Item = &mut Expr> {
  let list = match call {
    Expr::Call(call) => call.args.first_mut().and_then(|list| list.expr.as_mut_array()),
    _ => None,
  };
  let elems = list.into_iter().flat_map(|list| list.elems.iter_mut().flatten());
  elems.map(|elem| &mut *elem.expr)
}

/// The decorators of a class whose decorators are calls already, without the ones that a helper creates.
pub(in crate::transpile) fn legacy_class_decorators(class: &mut Class) -> impl Iterator<Item = &mut Expr> {
  // Only the call for the class itself has no key.
  let is_class = |decorator: &&mut Decorator| matches!(&*decorator.expr, Expr::Call(call) if call.args.len() == 2);
  let decorator = class.decorators.last_mut().filter(is_class);
  let list = decorator
    .into_iter()
    .flat_map(|decorator| list_mut(&mut decorator.expr));
  list.filter(|decorator| helper_name(decorator).is_none())
}

/// Whether the decorators in a call use the name of the class. The metadata only reads it, and does that immediately.
pub(super) fn use_name(call: &Expr, id: &Ident) -> bool {
  let mut decorators = list(call).filter(|expr| helper_name(expr) != Some("_ts_metadata"));
  decorators.any(|decorator| mentions(decorator, id))
}

/// The decorators that can capture a class expression's name. Generated metadata always reads it immediately.
pub(super) fn member_decorators(call: &mut Expr) -> impl Iterator<Item = &mut Expr> {
  list_mut(call).filter(|expr| helper_name(expr) != Some("_ts_metadata"))
}

/// The decorator in `_ts_param(index, decorator)`.
pub(super) fn param_decorators(call: &mut Expr) -> impl Iterator<Item = &mut Expr> {
  let params = list_mut(call).filter(|expr| helper_name(expr) == Some("_ts_param"));
  params.filter_map(|param| match param {
    Expr::Call(call) => call.args.get_mut(1).map(|decorator| &mut *decorator.expr),
    _ => None,
  })
}

/// Whether some code can run in a static block with the variables for `this` and `arguments`.
pub(super) fn can_move(node: &impl VisitWith<OuterCode>) -> bool {
  let code = OuterCode::of(node);
  !code.has_direct_eval && !code.awaits && !code.yields && !code.has_super && !code.has_target && !code.has_await_name
}

/// The variables for `this` and `arguments`, which are functions, because the code can also run later.
#[derive(Default)]
pub(super) struct OuterNames {
  arguments: Option<Ident>,
  this: Option<Ident>,
  typeof_arguments: Option<Ident>,
}

impl OuterNames {
  /// The variables with their values.
  pub fn variables(self) -> Vec<(Ident, Expr)> {
    let arguments = || Ident::new_no_ctxt("arguments".into(), DUMMY_SP).into();
    let this = self.this.map(|id| (id, function(this())));
    let typeof_arguments = self.typeof_arguments.map(|id| {
      let value = UnaryExpr {
        span: DUMMY_SP,
        op: UnaryOp::TypeOf,
        arg: Box::new(arguments()),
      };
      (id, function(value.into()))
    });
    let arguments = self.arguments.map(|id| (id, function(arguments())));
    this.into_iter().chain(arguments).chain(typeof_arguments).collect()
  }

  fn call(id: &mut Option<Ident>, name: &str) -> Expr {
    let id = id.get_or_insert_with(|| private_ident(name));
    call(id.clone(), [])
  }
}

/// `() => value`
pub(super) fn function(value: Expr) -> Expr {
  ArrowExpr {
    body: Box::new(ArrowFunctionBody::Expr(Box::new(value))),
    ..Default::default()
  }
  .into()
}

fn is_arguments(id: &Ident) -> bool {
  id.sym == "arguments"
}

impl VisitMut for OuterNames {
  noop_visit_mut_type!();

  /// Only these parts of a class belong to the code around it.
  fn visit_mut_class(&mut self, class: &mut Class) {
    class.decorators.visit_mut_with(self);
    class.super_class.visit_mut_with(self);
    for member in &mut class.body {
      match member {
        ClassMember::AutoAccessor(accessor) => {
          accessor.decorators.visit_mut_with(self);
          accessor.key.visit_mut_with(self);
        }
        ClassMember::ClassProp(prop) => {
          prop.decorators.visit_mut_with(self);
          prop.key.visit_mut_with(self);
        }
        ClassMember::Method(method) => {
          method.function.decorators.visit_mut_with(self);
          method.key.visit_mut_with(self);
        }
        ClassMember::PrivateMethod(method) => method.function.decorators.visit_mut_with(self),
        ClassMember::PrivateProp(prop) => prop.decorators.visit_mut_with(self),
        _ => {}
      }
    }
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match expr {
      Expr::Unary(UnaryExpr {
        op: UnaryOp::TypeOf,
        arg,
        ..
      }) if arg.unwrap_parens().as_ident().is_some_and(is_arguments) => {
        *expr = Self::call(&mut self.typeof_arguments, "_typeofArguments");
      }
      Expr::Ident(id) if is_arguments(id) => *expr = Self::call(&mut self.arguments, "_arguments"),
      Expr::This(_) => *expr = Self::call(&mut self.this, "_this"),
      expr => expr.visit_mut_children_with(self),
    }
  }

  fn visit_mut_function(&mut self, _: &mut Function) {}

  fn visit_mut_prop(&mut self, prop: &mut Prop) {
    match prop {
      Prop::Shorthand(id) if is_arguments(id) => {
        let key = PropName::Ident(id.take().into());
        let value = Box::new(Self::call(&mut self.arguments, "_arguments"));
        *prop = KeyValueProp { key, value }.into();
      }
      prop => prop.visit_mut_children_with(self),
    }
  }
}
