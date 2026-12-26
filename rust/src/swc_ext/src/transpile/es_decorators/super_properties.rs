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

//! The uses of `super` next to a direct `eval()` in the static fields of another class. See `statics`.
//!
//! Private methods of the original class read and write the properties, because only its code sees the base class. The
//! rest of an expression stays where it is, so that it can wait, and an optional chain ends where it did:
//!
//! ```js
//! super.a = super[k()]?.(await b).c;
//! // becomes
//! _call(_super, this, () => _bind(_call(_super1, this, () => k()), this)?.(await b).c);
//! // with
//! static #_super(_part) { return super.a = _part(); }
//! static #_super1(_part) { return super[_part()]; }
//! ```

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::class::{Lowering, private_ident};
use super::expressions::{call, this};
use super::helpers::Helper;
use super::scan::OuterCode;

pub(super) struct SuperProperties<'l, 'a> {
  block: &'l mut Vec<Stmt>,
  lowering: &'l mut Lowering<'a>,
}

/// The parameters of a private method and their values.
type Parts = Vec<(Ident, Expr)>;

fn arrow(params: impl IntoIterator<Item = Ident>, value: Expr) -> Expr {
  ArrowExpr {
    params: params.into_iter().map(Pat::from).collect(),
    body: Box::new(ArrowFunctionBody::Expr(Box::new(value))),
    ..Default::default()
  }
  .into()
}

/// Takes a property such as `super.x` or `(super.x)`.
fn take_property(expr: &mut Expr) -> Option<SuperPropExpr> {
  if !expr.unwrap_parens().is_super_prop() {
    return None;
  }
  let mut expr = expr.take();
  while let Expr::Paren(paren) = expr {
    expr = *paren.expr;
  }
  expr.super_prop()
}

impl<'l, 'a> SuperProperties<'l, 'a> {
  pub fn new(lowering: &'l mut Lowering<'a>, block: &'l mut Vec<Stmt>) -> Self {
    Self { block, lowering }
  }

  /// `_call(_super, this, values)`, which calls a new private method with this result.
  fn method(&mut self, result: Expr, parts: Parts) -> Expr {
    let (params, values): (Vec<_>, Vec<_>) = parts.into_iter().unzip();
    let name = self.lowering.classes.private_name("_super");
    let stmts = vec![result.into_return_stmt().into()];
    let method = self
      .lowering
      .private_function("_super", name, params, stmts, self.block);
    let args = [method.into(), this()].into_iter().chain(values);
    self.lowering.helper(Helper::Call, args.collect::<Vec<_>>())
  }

  /// Replaces a part of the expression in the method. Engines do not agree about the moment when they look for the base
  /// class, so the method calls a function for the part, unless the part waits.
  fn part(&mut self, expr: &mut Expr, parts: &mut Parts) {
    if matches!(expr, Expr::Lit(value) if !value.is_regex()) {
      return;
    }
    expr.visit_mut_with(self);
    let id = private_ident("_part");
    let value = expr.take();
    if OuterCode::of(&value).awaits {
      *expr = id.clone().into();
      parts.push((id, value));
    } else {
      *expr = call(id.clone(), []);
      parts.push((id, arrow([], value)));
    }
  }

  fn key(&mut self, member: &mut SuperPropExpr, parts: &mut Parts) {
    if let SuperProp::Computed(key) = &mut member.prop {
      self.part(&mut key.expr, parts);
    }
  }

  /// The value of a property.
  fn value(&mut self, mut member: SuperPropExpr) -> Expr {
    let mut parts = vec![];
    self.key(&mut member, &mut parts);
    self.method(member.into(), parts)
  }

  /// The value of a property as a function that has its receiver.
  fn function(&mut self, member: SuperPropExpr) -> Expr {
    let value = self.value(member);
    self.lowering.helper(Helper::Bind, [value, this()])
  }

  /// `_call(_super, this, key).value`, which reads and writes a property at any time.
  fn reference(&mut self, mut member: SuperPropExpr) -> MemberExpr {
    let mut parts = vec![];
    if let SuperProp::Computed(key) = &mut member.prop
      && !key.expr.is_lit()
    {
      key.expr.visit_mut_with(self);
      let id = private_ident("_key");
      let value = std::mem::replace(&mut *key.expr, id.clone().into());
      parts.push((id, value));
    }
    let value = private_ident("_value");
    let set = AssignExpr {
      span: DUMMY_SP,
      op: AssignOp::Assign,
      left: AssignTarget::Simple(SimpleAssignTarget::SuperProp(member.clone())),
      right: Box::new(value.clone().into()),
    };
    let args = [arrow([], member.into()), arrow([value], set.into())];
    let reference = self.lowering.helper(Helper::CreateReference, args);
    self.method(reference, parts).make_member("value".into())
  }

  /// An assignment to a property.
  fn assignment(&mut self, expr: &mut AssignExpr) -> Option<Expr> {
    let AssignTarget::Simple(target) = &mut expr.left else {
      return None;
    };
    let mut member = match target {
      SimpleAssignTarget::Paren(paren) => take_property(&mut paren.expr)?,
      SimpleAssignTarget::SuperProp(member) => member.clone(),
      _ => return None,
    };
    let is_waiting = OuterCode::of(&expr.right).awaits;
    if is_waiting {
      *target = SimpleAssignTarget::Member(self.reference(member));
      expr.right.visit_mut_with(self);
      return Some(expr.take().into());
    }
    let mut parts = vec![];
    self.key(&mut member, &mut parts);
    *target = SimpleAssignTarget::SuperProp(member);
    self.part(&mut expr.right, &mut parts);
    Some(self.method(expr.take().into(), parts))
  }

  /// The new expression for one that uses `super` itself.
  fn replaced(&mut self, expr: &mut Expr) -> Option<Expr> {
    match expr {
      Expr::Assign(expr) => self.assignment(expr),
      Expr::Call(CallExpr {
        callee: Callee::Expr(callee),
        args,
        ..
      }) => {
        let function = self.value(take_property(callee)?);
        args.visit_mut_with(self);
        let mut value = self.lowering.helper(Helper::Call, [function, this()]);
        if let Expr::Call(call) = &mut value {
          call.args.append(args);
        }
        Some(value)
      }
      Expr::OptChain(chain) => {
        let OptChainBase::Call(call) = &mut *chain.base else {
          return None;
        };
        *call.callee = self.function(take_property(&mut call.callee)?);
        call.args.visit_mut_with(self);
        Some(expr.take())
      }
      Expr::TaggedTpl(template) => {
        *template.tag = self.function(take_property(&mut template.tag)?);
        template.tpl.visit_mut_with(self);
        Some(expr.take())
      }
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Delete,
        arg,
        ..
      })
      | Expr::Update(UpdateExpr { arg, .. }) => {
        let mut member = take_property(arg)?;
        let mut parts = vec![];
        self.key(&mut member, &mut parts);
        **arg = member.into();
        Some(self.method(expr.take(), parts))
      }
      expr => {
        let member = take_property(expr)?;
        Some(self.value(member))
      }
    }
  }
}

impl VisitMut for SuperProperties<'_, '_> {
  noop_visit_mut_type!();

  /// Only these parts of another class use the same `super`.
  fn visit_mut_class(&mut self, class: &mut Class) {
    class.super_class.visit_mut_with(self);
    for member in &mut class.body {
      match member {
        ClassMember::AutoAccessor(accessor) => accessor.key.visit_mut_with(self),
        ClassMember::ClassProp(prop) => prop.key.visit_mut_with(self),
        ClassMember::Method(method) => method.key.visit_mut_with(self),
        _ => {}
      }
    }
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match self.replaced(expr) {
      Some(replaced) => *expr = replaced,
      None => expr.visit_mut_children_with(self),
    }
  }

  fn visit_mut_function(&mut self, _: &mut Function) {}

  /// A target in a pattern has to stay one.
  fn visit_mut_pat(&mut self, pat: &mut Pat) {
    if let Pat::Expr(expr) = pat
      && let Some(member) = take_property(expr)
    {
      **expr = self.reference(member).into();
    } else {
      pat.visit_mut_children_with(self);
    }
  }
}
