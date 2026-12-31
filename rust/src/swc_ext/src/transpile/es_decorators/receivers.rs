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

//! The lists of decorators, with the receiver of each one.
//!
//! `@object.method` calls the method for the object, as an ordinary call does. Both evaluate the object once.

use swc_common::{DUMMY_SP, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;

use super::class::Lowering;
use super::expressions::{assign, sequence, this};
use super::helpers::Helper;

/// The variable for the start of an optional chain.
const BASE: &str = "_base";
/// The variable for a receiver.
const OBJECT: &str = "_object";

fn undefined() -> Expr {
  *Expr::undefined(DUMMY_SP)
}

/// `value === null || known === void 0`, where `known` is the variable that has the value.
fn is_nullish(value: Expr, known: Ident) -> Expr {
  let is_null = value.make_bin(BinaryOp::EqEqEq, Expr::from(Null { span: DUMMY_SP }));
  is_null.make_bin(BinaryOp::LogicalOr, known.make_bin(BinaryOp::EqEqEq, undefined()))
}

/// `test ? void 0 : value`
fn undefined_or(test: Expr, value: Expr) -> Expr {
  CondExpr {
    span: DUMMY_SP,
    test: Box::new(test),
    cons: Box::new(undefined()),
    alt: Box::new(value),
  }
  .into()
}

impl Lowering<'_> {
  /// `[void 0, first, _object = object, _object.second]`
  pub fn decorator_list(&mut self, decorators: Vec<Decorator>) -> Expr {
    let elems = decorators.into_iter().flat_map(|decorator| {
      let (receiver, value) = self.reference(*decorator.expr);
      [receiver, value].map(|expr| Some(expr.as_arg()))
    });
    ArrayLit {
      span: DUMMY_SP,
      elems: elems.collect(),
    }
    .into()
  }

  /// The receiver of a function and the function, which have to run in this order.
  fn reference(&mut self, expr: Expr) -> (Expr, Expr) {
    match expr {
      Expr::Paren(paren) => self.reference(*paren.expr),
      Expr::SuperProp(_) => (this(), expr),
      Expr::Member(member) if member.obj.is_this() => (this(), member.into()),
      Expr::Member(MemberExpr { span, obj, prop }) => {
        let object = self.temporary(OBJECT);
        let obj_value = assign(object.clone(), *obj);
        let obj = Box::new(object.into());
        (obj_value, MemberExpr { span, obj, prop }.into())
      }
      Expr::OptChain(OptChainExpr { span, optional, base }) => match *base {
        OptChainBase::Member(member) if optional => {
          let object = self.temporary(OBJECT);
          let receiver = assign(object.clone(), *member.obj);
          let base = OptChainBase::Member(MemberExpr {
            obj: Box::new(object.into()),
            ..member
          });
          let value = OptChainExpr {
            span,
            optional,
            base: Box::new(base),
          };
          (receiver, value.into())
        }
        // The chain can end before the receiver.
        OptChainBase::Member(member) => {
          let object = self.temporary(OBJECT);
          let (is_ended, rest) = self.split_chain(*member.obj);
          let receiver = undefined_or(is_ended, assign(object.clone(), rest));
          let base = self.temporary(BASE);
          let is_ended = is_nullish(base.clone().into(), base);
          let value = MemberExpr {
            obj: Box::new(object.into()),
            ..member
          };
          (receiver, undefined_or(is_ended, value.into()))
        }
        base => {
          let base = Box::new(base);
          (undefined(), OptChainExpr { span, optional, base }.into())
        }
      },
      expr => (undefined(), expr),
    }
  }

  /// Splits an optional chain at its last `?.`. Returns a test whether the chain ends there, and the rest of the chain,
  /// which starts with a variable.
  fn split_chain(&mut self, chain: Expr) -> (Expr, Expr) {
    let span = chain.span();
    let base = self.temporary(BASE);
    let test = |value: Expr| is_nullish(assign(base.clone(), value), base.clone());
    let OptChainExpr {
      optional, base: link, ..
    } = match chain {
      Expr::OptChain(chain) => chain,
      expr => return (test(expr), base.into()),
    };
    match *link {
      OptChainBase::Call(link) if optional => {
        // The function is the member of an object, which has to be its receiver.
        let (receiver, callee) = self.reference(*link.callee);
        let object = match &receiver {
          Expr::Assign(_) | Expr::Cond(_) => self.temporary(OBJECT).into(),
          receiver => receiver.clone(),
        };
        let is_ended = test(callee);
        let is_ended = match receiver {
          Expr::Assign(_) | Expr::Cond(_) => sequence([receiver], is_ended),
          _ => is_ended,
        };
        let args = [Expr::from(base).as_arg(), object.as_arg()];
        let rest = CallExpr {
          span,
          callee: self.classes.helper(Helper::Call).as_callee(),
          args: args.into_iter().chain(link.args).collect(),
          ..Default::default()
        };
        (is_ended, rest.into())
      }
      OptChainBase::Call(link) => {
        let (is_ended, callee) = self.split_chain(*link.callee);
        let rest = CallExpr {
          span,
          callee: callee.as_callee(),
          args: link.args,
          ..Default::default()
        };
        (is_ended, rest.into())
      }
      OptChainBase::Member(link) => {
        let (is_ended, obj) = if optional {
          (test(*link.obj), base.into())
        } else {
          self.split_chain(*link.obj)
        };
        let obj = Box::new(obj);
        (is_ended, MemberExpr { obj, ..link }.into())
      }
    }
  }
}
