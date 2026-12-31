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

//! Moves some parts of classes while the resolver of SWC reads a program.
//!
//! The resolver visits the base class of a class expression, the decorators
//! of a class declaration and the ones of a parameter twice. If such a part
//! contains another class like this, the work doubles with each level. The
//! resolver also looks for the name of a class expression around the class
//! when it reads the base class, and in the class when it reads the
//! decorators, although it is the other way around. These parts wait in a
//! place that the resolver visits once and that has the right names.

use std::vec::IntoIter;

use swc_common::util::take::Take;
use swc_common::{Mark, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

/// Moves the parts, and moves them back after `restore()`. An invalid expression keeps their first place.
#[derive(Default)]
pub(crate) struct SingleVisits {
  base_classes: Holder,
  classes: Holder,
  declarations: Holder,
  is_restoring: bool,
  parameters: Holder,
}

/// Creates calls that no program has, which hold the parts of one kind. The first call creates their context, so that
/// other programs keep the numbers of their contexts.
#[derive(Default)]
struct Holder(Option<SyntaxContext>);

impl Holder {
  fn hold(&mut self, parts: Vec<ExprOrSpread>) -> Box<Expr> {
    let call = CallExpr {
      ctxt: *self
        .0
        .get_or_insert_with(|| SyntaxContext::empty().apply_mark(Mark::new())),
      callee: Callee::Expr(Box::new(Expr::dummy())),
      args: parts,
      ..Default::default()
    };
    Box::new(call.into())
  }

  fn held(&self, expr: &mut Expr) -> Option<IntoIter<ExprOrSpread>> {
    match expr {
      Expr::Call(call) if self.0 == Some(call.ctxt) => Some(call.args.take().into_iter()),
      _ => None,
    }
  }
}

impl SingleVisits {
  pub fn restore(&mut self) {
    self.is_restoring = true;
  }

  /// The decorators of a class declaration wait next to its base class.
  fn declaration(&mut self, class: &mut Class) {
    if self.is_restoring {
      if let Some(mut parts) = class.super_class.as_mut().and_then(|base| self.declarations.held(base)) {
        put_back(class.decorators.iter_mut(), &mut parts);
        class.super_class = parts.next().map(|base| base.expr);
      }
    } else if !class.decorators.is_empty() {
      let mut parts = take(class.decorators.iter_mut());
      parts.extend(class.super_class.take().map(ExprOrSpread::from));
      class.super_class = Some(self.declarations.hold(parts));
    }
  }

  fn restore_class(&self, expr: &mut Expr) {
    if let Some(mut parts) = self.classes.held(expr) {
      *expr = parts.next_back().map_or_else(Expr::dummy, |class| *class.expr);
      if let Expr::Class(ClassExpr { class, .. }) = expr {
        put_back(class.decorators.iter_mut(), &mut parts);
      }
    }
    if let Expr::Class(ClassExpr { class, .. }) = expr
      && let Some(mut base) = class
        .decorators
        .last_mut()
        .and_then(|last| self.base_classes.held(&mut last.expr))
    {
      class.decorators.pop();
      class.super_class = base.next().map(|base| base.expr);
    }
  }

  /// The decorators of the parameters wait in another field.
  fn parameters(&mut self, class: &mut Class) {
    if !self.is_restoring {
      let parts = take(class.body.iter_mut().flat_map(parameter_decorators));
      if !parts.is_empty() {
        class.body.push(ClassMember::ClassProp(ClassProp {
          value: Some(self.parameters.hold(parts)),
          ..Default::default()
        }));
      }
    } else if let Some(ClassMember::ClassProp(prop)) = class.body.last_mut()
      && let Some(mut parts) = prop.value.as_mut().and_then(|value| self.parameters.held(value))
    {
      class.body.pop();
      put_back(class.body.iter_mut().flat_map(parameter_decorators), &mut parts);
    }
  }
}

fn parameter_decorators(member: &mut ClassMember) -> Vec<&mut Decorator> {
  let params = match member {
    ClassMember::Constructor(constructor) => {
      let params = constructor.params.iter_mut().flat_map(|param| match param {
        ParamOrTsParamProp::Param(param) => &mut param.decorators,
        ParamOrTsParamProp::TsParamProp(param) => &mut param.decorators,
      });
      return params.collect();
    }
    ClassMember::Method(method) => &mut method.function.params,
    ClassMember::PrivateMethod(method) => &mut method.function.params,
    _ => return vec![],
  };
  params.iter_mut().flat_map(|param| &mut param.decorators).collect()
}

fn put_back<'a>(decorators: impl Iterator<Item = &'a mut Decorator>, parts: &mut IntoIter<ExprOrSpread>) {
  for (decorator, part) in decorators.zip(parts) {
    decorator.expr = part.expr;
  }
}

fn take<'a>(decorators: impl Iterator<Item = &'a mut Decorator>) -> Vec<ExprOrSpread> {
  decorators.map(|decorator| decorator.expr.take().into()).collect()
}

impl VisitMut for SingleVisits {
  noop_visit_mut_type!();

  fn visit_mut_class(&mut self, class: &mut Class) {
    self.parameters(class);
    class.visit_mut_children_with(self);
  }

  fn visit_mut_class_decl(&mut self, class: &mut ClassDecl) {
    self.declaration(&mut class.class);
    class.visit_mut_children_with(self);
  }

  /// The decorators of a class expression wait in front of the class, and its base class waits with its decorators.
  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if self.is_restoring {
      self.restore_class(expr);
      return expr.visit_mut_children_with(self);
    }
    let Expr::Class(ClassExpr { class, .. }) = expr else {
      return expr.visit_mut_children_with(self);
    };
    class.visit_mut_with(self);
    let mut parts = take(class.decorators.iter_mut());
    if let Some(base) = class.super_class.take() {
      class.decorators.push(Decorator {
        expr: self.base_classes.hold(vec![base.into()]),
        ..Default::default()
      });
    }
    if !parts.is_empty() {
      parts.push(expr.take().into());
      *expr = *self.classes.hold(parts);
    }
  }
}
