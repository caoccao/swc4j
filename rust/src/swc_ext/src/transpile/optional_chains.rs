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

use swc_atoms::Atom;
use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;

use crate::inference::skip_assertions;
use crate::symbols::written_name;

/// The names of the variable for the value before `?.`, and of the function for a call such as `x.m?.()`.
pub(super) struct ChainNames {
  pub has_method: bool,
  pub has_link: bool,
  pub link: Atom,
  pub method: Atom,
}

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

impl ChainNames {
  fn link(&self) -> Ident {
    Ident::new_no_ctxt(self.link.clone(), DUMMY_SP)
  }

  /// Make a condition of the first `?.` in a chain. The result is the rest of the chain, or none if the chain stays as it is.
  pub fn split<'e>(&mut self, expr: &'e mut Expr) -> Option<&'e mut Expr> {
    let value = self.first_link(expr)?;
    self.has_link = true;
    let void = || *Expr::undefined(DUMMY_SP);
    let null = Expr::from(Lit::Null(Null { span: DUMMY_SP }));
    let value = value.make_assign_to(AssignOp::Assign, self.link().into());
    let is_null = value.wrap_with_paren().make_bin(BinaryOp::EqEqEq, null);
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
      self.value_before(&mut chain.base)?
    };
    *expr = match &mut *chain.base {
      OptChainBase::Call(call) => CallExpr {
        span: call.span,
        ctxt: call.ctxt,
        callee: Callee::Expr(call.callee.take()),
        args: call.args.take(),
        type_args: call.type_args.take(),
      }
      .into(),
      OptChainBase::Member(member) => member.take().into(),
    };
    Some(value)
  }

  fn value_before(&mut self, base: &mut OptChainBase) -> Option<Expr> {
    let link = Box::new(self.link().into());
    let call = match base {
      OptChainBase::Call(call) => call,
      OptChainBase::Member(member) => return Some(*std::mem::replace(&mut member.obj, link)),
    };
    // A method needs its object. Nothing else can keep that until the call, because a getter can run the same code.
    match skip_assertions(&call.callee) {
      Expr::Member(member) => {
        let name = match (written_name(&member.prop), &member.prop) {
          (Some(name), _) => Str::from(name).into(),
          (None, MemberProp::Computed(key)) => (*key.expr).clone(),
          (None, _) => return None,
        };
        let args = vec![member.obj.clone().as_arg(), name.as_arg()];
        self.has_method = true;
        call.callee = link;
        let method = Ident::new_no_ctxt(self.method.clone(), DUMMY_SP);
        Some(method.as_call(DUMMY_SP, args))
      }
      Expr::OptChain(_) => None,
      Expr::SuperProp(_) => {
        let value = std::mem::replace(&mut call.callee, link.make_member("call".into()).into());
        call.args.insert(0, ThisExpr { span: DUMMY_SP }.as_arg());
        Some(*value)
      }
      _ => Some(*std::mem::replace(&mut call.callee, link)),
    }
  }
}
