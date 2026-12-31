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
//! Optional chains as conditions, for code that has to change a value in the middle of a chain.
//!
//! The code after `?.` does not run without a value before it. As a condition, the chain `x?.n.v` is:
//!
//! ```js
//! _isMissing(x) ? void 0 : _take().n.v
//! ```
//!
//! `_take()` returns the value of `x` and does not keep it, so that no other code can find it later. As the callee of a call, the
//! value has no object for `this`. A method has one, and only the syntax of the language gives it to the method without a
//! function that other code can change. So the call `x.m?.(1, ...y).v` stays as it is, and its first argument tells that the
//! method exists:
//!
//! ```js
//! _isMissingCall(x, (_target, _call) => _target.m?.((_call(), 1), ...y)) ? void 0 : _take().v
//! ```
//!
//! Each call has its own `_call`, because a getter for `m` can run the same code again, also without success. An `await` or a
//! `yield` cannot move to another function. The function around the call then has the variable:
//!
//! ```js
//! _isSkipped(_call = _start(x), _take().m?.((_call.isCalled = true, await y))) ? void 0 : _take().v
//! ```
//!
//! A call without arguments, such as `x.m?.().v`, gets a list without any, or only reads the method:
//!
//! ```js
//! _isMissingMethod(x, (_target, _call) => _call ? _target.m?.(..._call()) : _target.m) ? void 0 : _take().v
//! ```

use swc_atoms::Atom;
use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::constant_helpers::ConstantHelpers;
use super::names::is_direct_eval;
use crate::inference::skip_assertions;

/// Whether an expression ends with an optional chain that a member after it continues.
pub(super) fn is_chain(expr: &Expr) -> bool {
  match expr {
    Expr::OptChain(_) => true,
    Expr::TsNonNull(assertion) => is_chain(&assertion.expr),
    _ => false,
  }
}

/// The part of a chain before the last member or call.
pub(super) fn part_before(base: &mut OptChainBase) -> &mut Expr {
  match base {
    OptChainBase::Call(call) => &mut call.callee,
    OptChainBase::Member(member) => &mut member.obj,
  }
}

/// The last member or call of a chain, if nothing before it is optional.
pub(super) fn without_chain(chain: &mut OptChainExpr) -> Expr {
  match &mut *chain.base {
    OptChainBase::Call(call) => CallExpr {
      span: call.span,
      ctxt: call.ctxt,
      callee: Callee::Expr(call.callee.take()),
      args: call.args.take(),
      type_args: call.type_args.take(),
    }
    .into(),
    OptChainBase::Member(member) => member.take().into(),
  }
}

/// The value in parentheses or with an assertion.
pub(super) fn asserted_value(expr: &mut Expr) -> Option<&mut Box<Expr>> {
  match expr {
    Expr::Paren(ParenExpr { expr, .. })
    | Expr::TsAs(TsAsExpr { expr, .. })
    | Expr::TsConstAssertion(TsConstAssertion { expr, .. })
    | Expr::TsInstantiation(TsInstantiation { expr, .. })
    | Expr::TsNonNull(TsNonNullExpr { expr, .. })
    | Expr::TsSatisfies(TsSatisfiesExpr { expr, .. })
    | Expr::TsTypeAssertion(TsTypeAssertion { expr, .. }) => Some(expr),
    _ => None,
  }
}

/// `object.m`, `object[key]` or `super.m`, and the object and the key that run before it.
struct Method {
  callee: Expr,
  key: Option<Box<Expr>>,
  object: Expr,
}

/// Where the variable of an optional call can be.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CallVariable {
  /// The code is in the body of a function.
  Function,
  /// The code is in no function.
  Global,
  /// The code is a parameter or a field, which has no place for a variable.
  None,
}

/// Finds arguments that cannot move to another function.
#[derive(Default)]
struct FunctionCode {
  is_found: bool,
}

impl FunctionCode {
  fn is_in(args: &[ExprOrSpread]) -> bool {
    let mut code = Self::default();
    args.iter().for_each(|arg| arg.visit_with(&mut code));
    code.is_found
  }
}

impl Visit for FunctionCode {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}

  fn visit_await_expr(&mut self, _: &AwaitExpr) {
    self.is_found = true;
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    // The code can declare a variable of the function.
    self.is_found |= is_direct_eval(call);
    call.visit_children_with(self);
  }

  fn visit_class_member(&mut self, member: &ClassMember) {
    // Only the keys and the decorators are code of the function around the class.
    match member {
      ClassMember::AutoAccessor(accessor) => {
        accessor.decorators.visit_with(self);
        accessor.key.visit_with(self);
      }
      ClassMember::ClassProp(property) => {
        property.decorators.visit_with(self);
        property.key.visit_with(self);
      }
      ClassMember::Method(method) => method.visit_children_with(self),
      ClassMember::PrivateMethod(method) => method.visit_children_with(self),
      ClassMember::PrivateProp(property) => property.decorators.visit_with(self),
      _ => {}
    }
  }

  fn visit_function(&mut self, function: &Function) {
    function.decorators.visit_with(self);
  }

  fn visit_yield_expr(&mut self, _: &YieldExpr) {
    self.is_found = true;
  }
}

fn ident(name: &Atom) -> Ident {
  Ident::new_no_ctxt(name.clone(), DUMMY_SP)
}

/// Removes the parentheses and the assertions around an expression.
fn strip_assertions(expr: &mut Expr) {
  while let Some(value) = asserted_value(expr) {
    *expr = *value.take();
  }
}

impl ConstantHelpers {
  /// Make a condition of the first `?.` in a chain. The result is the rest of the chain.
  pub fn split<'e>(&mut self, expr: &'e mut Expr) -> Option<&'e mut Expr> {
    let test = self.first_link(expr)?;
    let rest = expr.take();
    *expr = Expr::Paren(ParenExpr {
      span: DUMMY_SP,
      expr: CondExpr {
        span: DUMMY_SP,
        test: test.into(),
        cons: Expr::undefined(DUMMY_SP),
        alt: rest.into(),
      }
      .into(),
    });
    match expr {
      Expr::Paren(ParenExpr { expr, .. }) => expr.as_mut_cond().map(|condition| &mut *condition.alt),
      _ => None,
    }
  }

  /// Take the first `?.` out of a chain, and return whether the code after it does not run. The members and the calls up to the
  /// next one are no chain anymore.
  fn first_link(&mut self, expr: &mut Expr) -> Option<Expr> {
    let chain = match expr {
      Expr::OptChain(chain) => chain,
      Expr::TsNonNull(assertion) => return self.first_link(&mut assertion.expr),
      _ => return None,
    };
    let before = part_before(&mut chain.base);
    // Without `x`, the call `(x?.m)?.()` does not run, either.
    if is_chain_in_parens(before) && chain.optional && chain.base.is_call() {
      strip_assertions(part_before(&mut chain.base));
    }
    let before = part_before(&mut chain.base);
    let test = if is_chain(before) {
      let test = self.first_link(before)?;
      if chain.optional || is_chain(before) {
        return Some(test);
      }
      test
    } else {
      // A parameter or field initializer has no body-local variable. Bind only the method,
      // leaving direct eval and the other arguments in their original environment.
      if let OptChainBase::Call(call) = &mut *chain.base
        && self.call_variable == CallVariable::None
        && FunctionCode::is_in(&call.args)
        && self.bind(&mut call.callee, true)
      {
        let bound = std::mem::replace(&mut *call.callee, self.call("_take", []));
        *expr = without_chain(chain);
        return Some(self.call("_isMissing", [bound]));
      }
      if let OptChainBase::Call(call) = &mut *chain.base
        && let Some(method) = method_of(&mut call.callee)
      {
        let test = self.is_missing_method(method, chain);
        *expr = self.call("_take", []);
        return Some(test);
      }
      let value = part_before(&mut chain.base).take();
      let test = self.call("_isMissing", [value]);
      *part_before(&mut chain.base) = self.call("_take", []);
      test
    };
    *expr = without_chain(chain);
    Some(test)
  }

  fn is_missing_method(&mut self, method: Method, chain: &mut OptChainExpr) -> Expr {
    let Method {
      mut callee,
      key,
      object,
    } = method;
    let OptChainBase::Call(call) = &mut *chain.base else {
      return *Expr::undefined(DUMMY_SP);
    };
    if FunctionCode::is_in(&call.args) && self.call_variable != CallVariable::None {
      return self.is_skipped(callee, object, key, chain);
    }
    let start = ident(&self.call);
    let mut params = vec![self.target.clone(), self.call.clone()];
    if let Expr::Member(member) = &mut callee {
      *member.obj = ident(&self.target).into();
    }
    if key.is_some() {
      params.push(self.key.clone());
      set_key(&mut callee, ident(&self.key).into());
    }
    let method = callee.clone();
    *call.callee = callee;
    let has_args = !call.args.is_empty();
    let is_called = start.clone().as_call(DUMMY_SP, vec![]);
    if let Some(first) = call.args.first_mut() {
      run_before(first, is_called);
    } else {
      call.args.push(ExprOrSpread {
        spread: Some(DUMMY_SP),
        expr: is_called.into(),
      });
    }
    let mut body = Expr::OptChain(chain.take());
    if !has_args {
      body = CondExpr {
        span: DUMMY_SP,
        test: start.into(),
        cons: body.into(),
        alt: method.into(),
      }
      .into();
    }
    let run = ArrowExpr {
      params: params.iter().map(|name| ident(name).into()).collect(),
      body: Box::new(ArrowFunctionBody::Expr(body.into())),
      ..Default::default()
    };
    let args = [object, run.into()].into_iter().chain(key.map(|key| *key));
    self.call(if has_args { "_isMissingCall" } else { "_isMissingMethod" }, args)
  }

  /// Leaves the arguments of a call in their function, which has a variable for the call.
  fn is_skipped(&mut self, mut callee: Expr, object: Expr, key: Option<Box<Expr>>, chain: &mut OptChainExpr) -> Expr {
    let variable = if self.call_variable == CallVariable::Global {
      self.global_call()
    } else {
      self.has_function_call = true;
      ident(&self.call).into()
    };
    let assign = |target: Expr, value: Expr| match SimpleAssignTarget::try_from(Box::new(target)) {
      Ok(target) => value.make_assign_to(AssignOp::Assign, target.into()),
      Err(_) => value,
    };
    if let OptChainBase::Call(call) = &mut *chain.base {
      if let Some(first) = call.args.first_mut() {
        let is_called = variable.clone().make_member("isCalled".into());
        run_before(first, assign(is_called.into(), true.into()));
      }
      if let Expr::Member(member) = &mut callee {
        *member.obj = self.call("_take", []);
      }
      if key.is_some() {
        set_key(&mut callee, variable.clone().make_member("key".into()).into());
      }
      *call.callee = callee;
    }
    let start = self.call("_start", std::iter::once(object).chain(key.map(|key| *key)));
    self.call("_isSkipped", [assign(variable, start), Expr::OptChain(chain.take())])
  }

  /// Moves the conditions in the callee of `(x?.n.m)(y)` to the object of the method, so that the call still knows it. Without
  /// `x`, the call fails after its arguments, but the code of a key does not run.
  pub fn bind_call(&mut self, callee: &mut Expr) {
    strip_assertions(callee);
    let mut count = 0;
    let mut method = &mut *callee;
    while is_chain(method) {
      count += 1;
      match self.split(method) {
        Some(rest) => method = rest,
        None => return,
      }
    }
    if !method.is_member() {
      return;
    }
    let Some(mut member) = method.take().member() else {
      return;
    };
    *method = *member.obj.take();
    let mut object = &mut *callee;
    for _ in 0..count {
      if let Expr::Paren(ParenExpr { expr, .. }) = object
        && let Expr::Cond(condition) = &mut **expr
      {
        *condition.cons = self.value("_none");
        object = &mut condition.alt;
      } else {
        return;
      }
    }
    *member.obj = callee.take();
    if let Some(key) = member.prop.as_mut_computed().filter(|key| !key.expr.is_lit()) {
      *member.obj = self.call("_hold", [*member.obj.take()]);
      let is_none = self.call("_take", []).make_bin(BinaryOp::EqEqEq, self.value("_none"));
      key.expr = is_none.make_bin(BinaryOp::LogicalOr, *key.expr.take()).into();
    }
    *callee = member.into();
  }

  /// Keep the receiver of a decorator or an optional call whose arguments must stay in place.
  pub fn bind(&mut self, callee: &mut Expr, is_call: bool) -> bool {
    strip_assertions(callee);
    let object = match callee {
      Expr::Member(member) => {
        let object = std::mem::replace(&mut *member.obj, self.call("_take", []));
        self.call("_hold", [object])
      }
      Expr::SuperProp(_) => ThisExpr { span: DUMMY_SP }.into(),
      _ => return false,
    };
    let args = [object, callee.take()]
      .into_iter()
      .chain(is_call.then(|| Expr::from(true)));
    *callee = self.call("_methodOf", args);
    true
  }
}

/// The method that a call reads, without its object.
fn method_of(callee: &mut Expr) -> Option<Method> {
  strip_assertions(callee);
  let (object, key) = match callee {
    Expr::Member(member) => (*member.obj.take(), member.prop.as_mut_computed()),
    Expr::SuperProp(member) => (ThisExpr { span: DUMMY_SP }.into(), member.prop.as_mut_computed()),
    _ => return None,
  };
  let key = key.filter(|key| !key.expr.is_lit()).map(|key| key.expr.take());
  let callee = callee.take();
  Some(Method { callee, key, object })
}

/// Runs other code before an argument.
fn run_before(arg: &mut ExprOrSpread, code: Expr) {
  *arg.expr = SeqExpr {
    span: DUMMY_SP,
    exprs: vec![code.into(), arg.expr.take()],
  }
  .wrap_with_paren();
}

fn set_key(callee: &mut Expr, value: Expr) {
  let key = match callee {
    Expr::Member(member) => member.prop.as_mut_computed(),
    Expr::SuperProp(member) => member.prop.as_mut_computed(),
    _ => None,
  };
  if let Some(key) = key {
    *key.expr = value;
  }
}

/// Whether an expression is a chain in parentheses, whose last object a call still uses.
pub(super) fn is_chain_in_parens(expr: &Expr) -> bool {
  !is_chain(expr) && skip_assertions(expr).is_opt_chain()
}
