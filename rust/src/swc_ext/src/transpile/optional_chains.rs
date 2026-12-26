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
//! (_link = x) === null || _link === void 0 ? void 0 : _link.n.v
//! ```

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;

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

impl ConstantHelpers {
  /// Make a condition of the first `?.` in a chain. The result is the rest of the chain.
  pub fn split<'e>(&mut self, expr: &'e mut Expr) -> Option<&'e mut Expr> {
    let value = self.first_link(expr)?;
    let void = || *Expr::undefined(DUMMY_SP);
    let null = Expr::from(Lit::Null(Null { span: DUMMY_SP }));
    let is_null = self.set_link(value).wrap_with_paren().make_bin(BinaryOp::EqEqEq, null);
    let is_undefined = self.link().make_bin(BinaryOp::EqEqEq, void());
    let rest = expr.take();
    *expr = Expr::Paren(ParenExpr {
      span: DUMMY_SP,
      expr: CondExpr {
        span: DUMMY_SP,
        test: Box::new(is_null.make_bin(BinaryOp::LogicalOr, is_undefined)),
        cons: void().into(),
        alt: rest.into(),
      }
      .into(),
    });
    match expr {
      Expr::Paren(ParenExpr { expr, .. }) => expr.as_mut_cond().map(|condition| &mut *condition.alt),
      _ => None,
    }
  }

  /// Take the value before the first `?.` out of a chain. The members and the calls up to the next one are no chain anymore.
  fn first_link(&mut self, expr: &mut Expr) -> Option<Expr> {
    let chain = match expr {
      Expr::OptChain(chain) => chain,
      Expr::TsNonNull(assertion) => return self.first_link(&mut assertion.expr),
      _ => return None,
    };
    let before = part_before(&mut chain.base);
    let value = if is_chain(before) {
      let value = self.first_link(before)?;
      if chain.optional || is_chain(before) {
        return Some(value);
      }
      value
    } else {
      self.value_before(&mut chain.base)
    };
    *expr = without_chain(chain);
    Some(value)
  }

  fn value_before(&mut self, base: &mut OptChainBase) -> Expr {
    if let OptChainBase::Call(call) = base {
      self.bind(&mut call.callee);
    }
    std::mem::replace(part_before(base), self.link())
  }

  /// Replaces what a call has before its arguments by a function that knows the object of the method. The function is
  /// `undefined` if the method or something before it in an optional chain is missing.
  pub fn bind(&mut self, callee: &mut Expr) {
    while let Some(value) = asserted_value(callee) {
      *callee = *value.take();
    }
    let mut method = callee;
    // The object of a method after a chain only exists if the code gets to the end of the chain.
    while is_chain(method) {
      match self.split(method) {
        Some(rest) => method = rest,
        None => return,
      }
    }
    while let Some(value) = asserted_value(method) {
      *method = *value.take();
    }
    let object = match method {
      Expr::Member(member) => {
        let link = self.link();
        let object = std::mem::replace(&mut *member.obj, link);
        self.set_link(object)
      }
      Expr::SuperProp(_) => ThisExpr { span: DUMMY_SP }.into(),
      _ => return,
    };
    let value = method.take();
    *method = self.call("_methodOf", [object, value]);
  }
}

/// Whether an expression is a chain in parentheses, whose last object a call still uses.
pub(super) fn is_chain_in_parens(expr: &Expr) -> bool {
  !is_chain(expr) && skip_assertions(expr).is_opt_chain()
}
