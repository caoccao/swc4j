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

//! The end of a constructor, where the last initializers of an object run.

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::class::Lowering;
use super::expressions::{sequence, this};
use super::scan::OuterCode;

fn is_private_field(member: &ClassMember) -> bool {
  match member {
    ClassMember::PrivateMethod(method) => !method.is_static,
    ClassMember::PrivateProp(prop) => !prop.is_static,
    _ => false,
  }
}

impl Lowering<'_> {
  /// The last initializers of an object run after its last field.
  pub fn finish_instance(&mut self, class: &mut Class) {
    let pending = std::mem::take(&mut self.instance.pending);
    let Some(mut last) = pending.into_iter().next() else {
      return;
    };
    let has_private_field = self.body.iter().any(is_private_field);
    let constructor = self.body.iter_mut().find_map(|member| match member {
      ClassMember::Constructor(constructor) => Some(constructor),
      _ => None,
    });
    // `eval("super()")` also creates the object.
    let has_direct_eval = constructor.as_ref().is_some_and(|constructor| {
      OuterCode::of(&constructor.params).has_direct_eval || OuterCode::of(&constructor.body).has_direct_eval
    });
    // A base class can return the same object again, which cannot get a private field twice.
    if class.super_class.is_none() || has_private_field || has_direct_eval {
      let key = self.classes.private_name("_init");
      self.body.push(ClassMember::PrivateProp(PrivateProp {
        key,
        value: Some(Box::new(last)),
        ..Default::default()
      }));
      return;
    }
    if let Some(constructor) = constructor {
      constructor.visit_mut_children_with(&mut SuperCalls(&last));
      return;
    }
    // Unlike the ones of a rest parameter, the iterator of `arguments` always is the original one.
    let arguments = Ident::new("arguments".into(), DUMMY_SP, self.classes.unresolved);
    let super_call = CallExpr {
      callee: Callee::Super(Super { span: DUMMY_SP }),
      args: vec![ExprOrSpread {
        spread: Some(DUMMY_SP),
        expr: Box::new(arguments.into()),
      }],
      ..Default::default()
    };
    set_receiver(&mut last, super_call.into());
    self.body.push(ClassMember::Constructor(Constructor {
      key: PropName::Ident("constructor".into()),
      body: Some(FunctionBody {
        span: DUMMY_SP,
        stmts: vec![last.into_stmt()],
      }),
      ..Default::default()
    }));
  }
}

/// Uses another receiver for `_runInitializers(this, initializers)`.
fn set_receiver(run: &mut Expr, receiver: Expr) {
  if let Expr::Call(call) = run
    && let Some(first) = call.args.first_mut()
  {
    *first.expr = receiver;
  }
}

/// Runs the last initializers after each `super()`, whose value is the object.
struct SuperCalls<'a>(&'a Expr);

impl SuperCalls<'_> {
  fn run(&self, super_call: Expr) -> Expr {
    let mut run = self.0.clone();
    set_receiver(&mut run, super_call);
    run
  }
}

fn is_super_call(expr: &Expr) -> bool {
  matches!(expr, Expr::Call(call) if call.callee.is_super_())
}

impl VisitMut for SuperCalls<'_> {
  noop_visit_mut_type!();

  /// Only the base class and the keys of a class belong to the constructor around it.
  fn visit_mut_class(&mut self, class: &mut Class) {
    class.super_class.visit_mut_with(self);
    for member in &mut class.body {
      match member {
        ClassMember::ClassProp(prop) => prop.key.visit_mut_with(self),
        ClassMember::Method(method) => method.key.visit_mut_with(self),
        _ => {}
      }
    }
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    expr.visit_mut_children_with(self);
    if is_super_call(expr) {
      *expr = sequence([self.run(expr.take())], this());
    }
  }

  fn visit_mut_expr_stmt(&mut self, stmt: &mut ExprStmt) {
    if is_super_call(&stmt.expr) {
      stmt.expr.visit_mut_children_with(self);
      *stmt.expr = self.run(*stmt.expr.take());
    } else {
      stmt.visit_mut_children_with(self);
    }
  }

  fn visit_mut_function(&mut self, _: &mut Function) {}
}
