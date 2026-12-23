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

//! Lets V8 read the variable `await` in a static field.
//!
//! `static x = await;` is valid in a script, but V8 reserves the name there, as in a static block. It accepts the name in
//! a function, which has rules of its own. So each use of the variable gets a function, and the code around it keeps its
//! place, e.g. in a sequence, in an object or in a value that gets its name from the field.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, find_pat_ids};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::names::reserve;

/// `static x = (() => await)();`
pub(super) struct StaticAwaits {
  /// Whether the current position is in the value of a static field, outside of functions.
  in_static_field: bool,
  /// All names of the program.
  names: HashSet<Atom>,
}

impl StaticAwaits {
  pub fn new(program: &Program) -> Self {
    let mut names = Names::default();
    program.visit_with(&mut names);
    Self {
      in_static_field: false,
      names: names.0,
    }
  }

  fn with_field(&mut self, in_static_field: bool, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_static_field, in_static_field);
    visit(self);
    self.in_static_field = parent;
  }

  /// Whether an expression has to be in a function as a whole.
  fn needs_function(expr: &Expr) -> bool {
    match expr {
      Expr::Assign(assign) => Names::of(&assign.left).contains(&Atom::from("await")),
      Expr::Class(ClassExpr { ident: Some(id), .. }) | Expr::Ident(id) => id.sym == "await",
      // `typeof` does not need a value.
      Expr::Unary(UnaryExpr {
        op: UnaryOp::TypeOf,
        arg,
        ..
      }) => arg.is_ident_ref_to("await"),
      Expr::Update(update) => update.arg.is_ident_ref_to("await"),
      _ => false,
    }
  }

  /// `(a) => ((await) => await)(a)`, which has the same length and gets the same name as `(await) => await`.
  fn wrap_parameters(&mut self, arrow: &mut ArrowExpr) {
    let is_plain = |pat: &&Pat| !pat.is_assign() && !pat.is_rest();
    let length = arrow.params.iter().take_while(is_plain).count();
    let mut params: Vec<Pat> = vec![];
    let mut args: Vec<ExprOrSpread> = vec![];
    for index in 0..arrow.params.len().min(length + 1) {
      let id = Ident::new_no_ctxt(reserve(&mut self.names, "_arg"), DUMMY_SP);
      let is_rest = index == length;
      args.push(ExprOrSpread {
        spread: is_rest.then_some(DUMMY_SP),
        expr: Box::new(id.clone().into()),
      });
      params.push(if is_rest {
        RestPat {
          span: DUMMY_SP,
          dot3_token: DUMMY_SP,
          arg: Box::new(id.into()),
          type_ann: None,
        }
        .into()
      } else {
        id.into()
      });
    }
    let call = parenthesized(arrow.take().into()).as_call(DUMMY_SP, args);
    *arrow = ArrowExpr {
      params,
      body: Box::new(ArrowFunctionBody::Expr(Box::new(call))),
      ..Default::default()
    };
  }
}

fn parenthesized(expr: Expr) -> Expr {
  ParenExpr {
    span: DUMMY_SP,
    expr: Box::new(expr),
  }
  .into()
}

impl VisitMut for StaticAwaits {
  noop_visit_mut_type!();

  /// The parameters belong to the code around the function here.
  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    let ids: Vec<Id> = find_pat_ids(&arrow.params);
    if self.in_static_field && ids.iter().any(|(name, _)| name == "await") {
      self.wrap_parameters(arrow);
    }
    arrow.params.visit_mut_with(self);
    self.with_field(false, |this| arrow.body.visit_mut_with(this));
  }

  fn visit_mut_class_prop(&mut self, prop: &mut ClassProp) {
    prop.key.visit_mut_with(self);
    self.with_field(prop.is_static, |this| prop.value.visit_mut_with(this));
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    self.with_field(false, |this| constructor.visit_mut_children_with(this));
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if !self.in_static_field || !Self::needs_function(expr) {
      return expr.visit_mut_children_with(self);
    }
    self.with_field(false, |this| expr.visit_mut_children_with(this));
    let is_pattern = matches!(expr, Expr::Assign(assign) if assign.left.is_pat());
    let result = expr.take();
    let function = ArrowExpr {
      body: Box::new(ArrowFunctionBody::Expr(Box::new(if is_pattern {
        parenthesized(result)
      } else {
        result
      }))),
      ..Default::default()
    };
    *expr = parenthesized(function.into()).as_call(DUMMY_SP, vec![]);
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    self.with_field(false, |this| function.visit_mut_children_with(this));
  }

  fn visit_mut_private_prop(&mut self, prop: &mut PrivateProp) {
    self.with_field(prop.is_static, |this| prop.value.visit_mut_with(this));
  }

  fn visit_mut_prop(&mut self, prop: &mut Prop) {
    if let Prop::Shorthand(id) = prop
      && self.in_static_field
      && id.sym == "await"
    {
      *prop = Prop::KeyValue(KeyValueProp {
        key: PropName::Ident(id.clone().into()),
        value: Box::new(id.take().into()),
      });
    }
    prop.visit_mut_children_with(self);
  }
}

#[derive(Default)]
struct Names(HashSet<Atom>);

impl Names {
  fn of(node: &impl VisitWith<Self>) -> HashSet<Atom> {
    let mut names = Self::default();
    node.visit_with(&mut names);
    names.0
  }
}

impl Visit for Names {
  noop_visit_type!();

  fn visit_ident(&mut self, id: &Ident) {
    self.0.insert(id.sym.clone());
  }
}
