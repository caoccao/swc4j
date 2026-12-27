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
//! _isSkipped(_start(x), _take().m?.((_called(), 1), ...y)) ? void 0 : _take().v
//! ```
//!
//! A call without arguments, such as `x.m?.().v`, has no place for this:
//!
//! ```js
//! _isMissingMethod(x, (object, isCall) => isCall ? object.m?.() : object.m) ? void 0 : _take().v
//! ```

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, private_ident};

use super::constant_helpers::ConstantHelpers;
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
    let mut args = vec![object];
    args.extend(key.map(|key| *key));
    let has_key = args.len() > 1;
    let Some(first) = call.args.first_mut() else {
      return self.is_missing_method_without_arguments(callee, args, call.take());
    };
    let called = self.call("_called", []);
    *first.expr = SeqExpr {
      span: DUMMY_SP,
      exprs: vec![called.into(), first.expr.take()],
    }
    .wrap_with_paren();
    if let Expr::Member(member) = &mut callee {
      *member.obj = self.call("_take", []);
    }
    if has_key {
      set_key(&mut callee, self.call("_key", []));
    }
    *call.callee = callee;
    let start = self.call("_start", args);
    self.call("_isSkipped", [start, Expr::OptChain(chain.take())])
  }

  fn is_missing_method_without_arguments(&mut self, mut callee: Expr, mut args: Vec<Expr>, mut call: OptCall) -> Expr {
    let names = ["object", "isCall", "key"].map(|name| private_ident!(name));
    let [object, is_call, key] = &names;
    if let Expr::Member(member) = &mut callee {
      *member.obj = object.clone().into();
    }
    if args.len() > 1 {
      set_key(&mut callee, key.clone().into());
    }
    let method = callee.clone();
    *call.callee = callee;
    let call = OptChainExpr {
      span: DUMMY_SP,
      optional: true,
      base: Box::new(OptChainBase::Call(call)),
    };
    let body = CondExpr {
      span: DUMMY_SP,
      test: is_call.clone().into(),
      cons: Expr::from(call).into(),
      alt: method.into(),
    };
    let count = args.len() + 1;
    let run = ArrowExpr {
      params: names.into_iter().take(count).map(Pat::from).collect(),
      body: Box::new(ArrowFunctionBody::Expr(Expr::from(body).into())),
      ..Default::default()
    };
    args.insert(1, run.into());
    self.call("_isMissingMethod", args)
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

  /// Replaces a decorator by a function that knows the object of the method.
  pub fn bind(&mut self, decorator: &mut Expr) {
    strip_assertions(decorator);
    let object = match decorator {
      Expr::Member(member) => {
        let object = std::mem::replace(&mut *member.obj, self.call("_take", []));
        self.call("_hold", [object])
      }
      Expr::SuperProp(_) => ThisExpr { span: DUMMY_SP }.into(),
      _ => return,
    };
    let method = decorator.take();
    *decorator = self.call("_methodOf", [object, method]);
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
