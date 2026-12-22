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

//! The code of a lowered class that runs after its members exist: the end of the constructor, and the static code of a
//! class that a decorator can replace.

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::class::{Lowering, SUPER, private_ident, private_method};
use super::expressions::{assign, call, computed, sequence, this};
use super::helpers::Helper;
use super::scan::{PrivateNames, StaticCode};
use crate::type_only::HoistedVars;

/// A class that adds private static members of another one to an object, which can be the final class: its constructor
/// returns the object, so that the members of its own objects become the ones of that object.
pub(super) struct PrivateStatics {
  base: Expr,
  id: Ident,
  members: Vec<ClassMember>,
}

impl PrivateStatics {
  fn new(base: Expr, name: &str, members: Vec<ClassMember>) -> Self {
    Self {
      base,
      id: private_ident(name),
      members,
    }
  }

  /// `new _Statics(target)`
  fn add_to(&self, target: &Ident) -> Expr {
    NewExpr {
      callee: Box::new(self.id.clone().into()),
      args: Some(vec![Expr::from(target.clone()).as_arg()]),
      ..Default::default()
    }
    .into()
  }

  /// The class with the original one in it, because its code uses the private names.
  pub fn wrap(self, class: Expr) -> (Ident, Expr) {
    let key = computed(DUMMY_SP, sequence([class], Str::from("_").into()));
    let host = ClassProp {
      key,
      is_static: true,
      ..Default::default()
    };
    let class = Class {
      super_class: Some(Box::new(self.base)),
      body: std::iter::once(ClassMember::ClassProp(host))
        .chain(self.members)
        .collect(),
      ..Default::default()
    };
    let class = ClassExpr {
      ident: None,
      class: Box::new(class),
    };
    (self.id, class.into())
  }
}

impl Lowering<'_> {
  /// A static block runs with the final class as `this`. Its variables need a function.
  pub fn static_block(&mut self, block: StaticBlock) {
    block.body.stmts.visit_with(&mut StaticCode);
    let Some(part) = self.late.as_mut().and_then(|parts| parts.last_mut()) else {
      return;
    };
    let mut vars = HoistedVars(vec![]);
    block.body.stmts.visit_with(&mut vars);
    let stmts = block.body.stmts;
    part.stmts.push(if vars.0.is_empty() {
      BlockStmt {
        span: block.span,
        stmts,
        ..Default::default()
      }
      .into()
    } else {
      let function = ArrowExpr {
        body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
        ..Default::default()
      };
      call(function, []).into_stmt()
    });
  }

  /// The last initializers of an object run after its last field.
  pub fn finish_instance(&mut self, class: &mut Class) {
    let pending = std::mem::take(&mut self.instance.pending);
    let Some(mut last) = pending.into_iter().next() else {
      return;
    };
    if class.super_class.is_none() {
      let key = self.classes.private_name("_init");
      self.body.push(ClassMember::PrivateProp(PrivateProp {
        key,
        value: Some(Box::new(last)),
        ..Default::default()
      }));
      return;
    }
    // A base class can return the same object again, which cannot get a private field twice.
    let constructor = self.body.iter_mut().find_map(|member| match member {
      ClassMember::Constructor(constructor) => Some(constructor),
      _ => None,
    });
    if let Some(constructor) = constructor {
      constructor.visit_mut_children_with(&mut SuperCalls(&last));
      return;
    }
    let args = private_ident("_args");
    let spread = ExprOrSpread {
      spread: Some(DUMMY_SP),
      expr: Box::new(args.clone().into()),
    };
    let super_call = CallExpr {
      callee: Callee::Super(Super { span: DUMMY_SP }),
      args: vec![spread],
      ..Default::default()
    };
    set_receiver(&mut last, super_call.into());
    let rest = RestPat {
      span: DUMMY_SP,
      dot3_token: DUMMY_SP,
      arg: Box::new(args.into()),
      type_ann: None,
    };
    let constructor = Constructor {
      key: PropName::Ident("constructor".into()),
      params: vec![ParamOrTsParamProp::Param(Pat::Rest(rest).into())],
      body: Some(FunctionBody {
        span: DUMMY_SP,
        stmts: vec![last.into_stmt()],
      }),
      ..Default::default()
    };
    self.body.push(ClassMember::Constructor(constructor));
  }

  /// Turns the static code into methods, and calls them for the final class. `before` and `last` run before and after the
  /// final class has its name.
  pub fn finish_static(
    &mut self,
    class: &mut Class,
    block: &mut Vec<Stmt>,
    before: &mut Vec<Stmt>,
    last: &mut Vec<Stmt>,
    target: &Ident,
  ) -> Vec<PrivateStatics> {
    let mut fields = vec![];
    let mut calls = vec![];
    for part in self.late.take().into_iter().flatten() {
      if part.stmts.is_empty() && part.field.is_none() {
        continue;
      }
      let id = self.variable("_static", None);
      let name = self.classes.private_name("_static");
      let mut stmts = part.stmts;
      let run = |receiver: Expr| call(Expr::from(id.clone()).make_member("call".into()), [receiver]);
      match part.field {
        Some((key, value)) => {
          stmts.push(value.into_return_stmt().into());
          fields.push(ClassMember::PrivateProp(PrivateProp {
            key,
            value: Some(Box::new(run(this()))),
            ..Default::default()
          }));
        }
        None => calls.push(run(target.clone().into()).into_stmt()),
      }
      let member = MemberExpr {
        span: DUMMY_SP,
        obj: Box::new(this()),
        prop: MemberProp::PrivateName(name.clone()),
      };
      block.push(assign(id, member.into()).into_stmt());
      self
        .body
        .push(private_method(name, MethodKind::Method, true, vec![], stmts));
    }
    let methods = std::mem::take(&mut self.private_methods);
    // The base class can use the same private name of a class around all of them.
    let mut names = PrivateNames::default();
    fields.visit_with(&mut names);
    methods.visit_with(&mut names);
    if let Some(base) = &mut class.super_class
      && !PrivateNames::of(&**base).is_disjoint(&names.0)
    {
      let id = self.variable(SUPER, Some(*base.take()));
      **base = id.into();
    }
    let mut wrappers = vec![];
    if !methods.is_empty() {
      let methods = PrivateStatics::new(self.classes.helper(Helper::ReturnObject), "_Methods", methods);
      // The decorators can already call the original class, so they have to wait until it has the methods.
      let original = self.variable("_original", None);
      let apply = self.variable("_apply", None);
      let function = ArrowExpr {
        body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody {
          span: DUMMY_SP,
          stmts: std::mem::take(block),
        })),
        ..Default::default()
      };
      block.push(assign(original.clone(), this()).into_stmt());
      block.push(assign(apply.clone(), function.into()).into_stmt());
      let is_replaced = Expr::from(target.clone()).make_bin(BinaryOp::NotEqEq, original.clone());
      let add = IfStmt {
        span: DUMMY_SP,
        test: Box::new(is_replaced),
        cons: Box::new(methods.add_to(target).into_stmt()),
        alt: None,
      };
      before.push(methods.add_to(&original).into_stmt());
      before.push(call(Expr::from(apply), []).into_stmt());
      last.insert(0, add.into());
      wrappers.push(methods);
    }
    if !fields.is_empty() {
      let fields = PrivateStatics::new(self.classes.helper(Helper::ReturnObject), "_Statics", fields);
      last.push(fields.add_to(target).into_stmt());
      wrappers.push(fields);
    }
    last.extend(calls);
    wrappers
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
