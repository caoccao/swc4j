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

//! Loops with a class that waits or yields in their head, e.g. `while (f(class { @d x; [await k()]() {} })) g();`.
//!
//! Each iteration evaluates the class again, so it needs variables of its own. Only the body of a loop can declare them.
//! So the code of the head becomes the start of the body, which has the same variables of the loop:
//!
//! ```js
//! for (let i = 0; a(i); b(i)) c(i);
//! // becomes
//! let _next;
//! for (let i = 0, _start = _next = false; ; ) {
//!   if (_next) b(i);
//!   _next = true;
//!   if (!a(i)) break;
//!   c(i);
//! }
//! ```
//!
//! The loop stays the target of its labels, and `continue` still goes on with the update and the condition.
//!
//! The object of `for (const { x = class { ... } } of b)` can use the variables, too, but they never have a value there.
//! If it does, a block evaluates it and exits before their declarations:
//!
//! ```js
//! {
//!   let _items;
//!   do { _items = b; break; let x; } while (false);
//!   for (const _item of _items) { const { x = class { ... } } = _item; ... }
//! }
//! ```

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, find_pat_ids};
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::class::private_ident;
use super::expressions::{assign, declare, sequence, without_name};
use super::scan::{OuterCode, is_lowered, mentions};

/// The classes that some code evaluates.
#[derive(Default)]
struct Classes {
  /// Whether one of them changes at all.
  is_lowered: bool,
  /// Whether one of them waits or yields.
  is_waiting: bool,
}

impl Classes {
  /// Whether each evaluation of the code needs its own variables around it.
  fn need_variables(node: &impl VisitWith<Self>) -> bool {
    let mut classes = Self::default();
    node.visit_with(&mut classes);
    classes.is_lowered && classes.is_waiting
  }
}

impl Visit for Classes {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}

  fn visit_class(&mut self, class: &Class) {
    let code = OuterCode::of(class);
    self.is_lowered |= is_lowered(class);
    self.is_waiting |= code.awaits || code.yields;
    class.visit_children_with(self);
  }

  fn visit_function(&mut self, _: &Function) {}
}

/// Moves the head of a loop into its body if it has such a class. Returns the variable that the function around the loop
/// has to declare.
pub(super) fn move_head(stmt: &mut Stmt) -> Option<Ident> {
  let mut target = &mut *stmt;
  while let Stmt::Labeled(labeled) = target {
    target = &mut labeled.body;
  }
  let scope = match target {
    Stmt::ForIn(target) if Classes::need_variables(&target.left) => Scope::take(&target.left, &mut target.right),
    Stmt::ForOf(target) if Classes::need_variables(&target.left) => Scope::take(&target.left, &mut target.right),
    _ => None,
  };
  let next = move_loop_head(target);
  if let Some(scope) = scope {
    scope.wrap(stmt);
  }
  next
}

fn move_loop_head(stmt: &mut Stmt) -> Option<Ident> {
  match stmt {
    Stmt::DoWhile(DoWhileStmt { span, test, body }) if Classes::need_variables(test) => {
      let next = private_ident("_next");
      let test = Expr::from(next.clone()).make_bin(BinaryOp::LogicalAnd, negated(test.take()));
      let head = vec![break_if(test), assign(next.clone(), true.into()).into_stmt()];
      *stmt = ForStmt {
        span: *span,
        init: Some(VarDeclOrExpr::Expr(Box::new(assign(next.clone(), false.into())))),
        test: None,
        update: None,
        body: with_head(head, *body.take()),
      }
      .into();
      Some(next)
    }
    Stmt::For(stmt) if Classes::need_variables(&stmt.test) || Classes::need_variables(&stmt.update) => {
      let next = private_ident("_next");
      let reset = assign(next.clone(), false.into());
      stmt.init = Some(match stmt.init.take() {
        Some(VarDeclOrExpr::Expr(init)) => VarDeclOrExpr::Expr(Box::new(sequence([*init], reset))),
        // A constant can only get a value here, so the value has a name of its own.
        Some(VarDeclOrExpr::VarDecl(mut init)) => {
          init.decls.push(VarDeclarator {
            span: DUMMY_SP,
            name: private_ident("_start").into(),
            init: Some(Box::new(reset)),
            definite: false,
          });
          VarDeclOrExpr::VarDecl(init)
        }
        None => VarDeclOrExpr::Expr(Box::new(reset)),
      });
      let mut head = vec![];
      head.extend(stmt.update.take().map(|update| {
        Stmt::from(IfStmt {
          span: DUMMY_SP,
          test: Box::new(next.clone().into()),
          cons: Box::new(update.into_stmt()),
          alt: None,
        })
      }));
      head.push(assign(next.clone(), true.into()).into_stmt());
      head.extend(stmt.test.take().map(|test| break_if(negated(test))));
      stmt.body = with_head(head, *stmt.body.take());
      Some(next)
    }
    Stmt::ForIn(stmt) if Classes::need_variables(&stmt.left) => {
      stmt.body = with_target(&mut stmt.left, *stmt.body.take());
      None
    }
    Stmt::ForOf(stmt) if Classes::need_variables(&stmt.left) => {
      stmt.body = with_target(&mut stmt.left, *stmt.body.take());
      None
    }
    Stmt::While(WhileStmt { span, test, body }) if Classes::need_variables(test) => {
      let head = vec![break_if(negated(test.take()))];
      *stmt = ForStmt {
        span: *span,
        init: None,
        test: None,
        update: None,
        body: with_head(head, *body.take()),
      }
      .into();
      None
    }
    _ => None,
  }
}

/// The object of a loop with the variables that have no value there.
struct Scope {
  items: Ident,
  names: Vec<Ident>,
  object: Expr,
}

impl Scope {
  /// Takes the object of a loop if it can use the variables in the head.
  fn take(left: &ForHead, object: &mut Expr) -> Option<Self> {
    let ForHead::VarDecl(var) = left else { return None };
    let names: Vec<Ident> = find_pat_ids(&var.decls);
    if var.kind == VarDeclKind::Var || !names.iter().any(|name| mentions(&*object, name)) {
      return None;
    }
    let items = private_ident("_items");
    let object = std::mem::replace(object, items.clone().into());
    Some(Self { items, names, object })
  }

  /// Evaluates the object in front of the loop and its labels.
  fn wrap(self, stmt: &mut Stmt) {
    // A closure in the right side must keep these bindings uninitialized. Even an empty array would call an iterator.
    let names = declare(VarDeclKind::Let, self.names.into_iter().map(|name| (name, None)));
    let object = assign(self.items.clone(), without_name(self.object));
    let body = BlockStmt {
      stmts: vec![object.into_stmt(), BreakStmt::default().into(), names],
      ..Default::default()
    };
    let evaluation = DoWhileStmt {
      span: DUMMY_SP,
      test: Box::new(false.into()),
      body: Box::new(body.into()),
    };
    let items = declare(VarDeclKind::Let, [(self.items, None)]);
    let block = BlockStmt {
      stmts: vec![items, evaluation.into(), stmt.take()],
      ..Default::default()
    };
    *stmt = block.into();
  }
}

fn negated(test: Box<Expr>) -> Expr {
  UnaryExpr {
    span: DUMMY_SP,
    op: UnaryOp::Bang,
    arg: test,
  }
  .into()
}

fn break_if(test: Expr) -> Stmt {
  IfStmt {
    span: DUMMY_SP,
    test: Box::new(test),
    cons: Box::new(BreakStmt::default().into()),
    alt: None,
  }
  .into()
}

/// The old body stays a block of its own, because its declarations can have the names that the head uses.
fn with_head(mut head: Vec<Stmt>, body: Stmt) -> Box<Stmt> {
  head.push(body);
  let block = BlockStmt {
    stmts: head,
    ..Default::default()
  };
  Box::new(block.into())
}

/// Assigns the elements of `for (const { a = class { ... } } of b)` in the body.
fn with_target(left: &mut ForHead, body: Stmt) -> Box<Stmt> {
  let item = private_ident("_item");
  let declaration = VarDecl {
    kind: VarDeclKind::Const,
    decls: vec![VarDeclarator {
      span: DUMMY_SP,
      name: item.clone().into(),
      init: None,
      definite: false,
    }],
    ..Default::default()
  };
  let stmt = match std::mem::replace(left, ForHead::VarDecl(Box::new(declaration))) {
    ForHead::Pat(pat) => match AssignTarget::try_from(*pat) {
      Ok(target) => AssignExpr {
        span: DUMMY_SP,
        op: AssignOp::Assign,
        left: target,
        right: Box::new(item.into()),
      }
      .into_stmt(),
      Err(pat) => {
        *left = ForHead::Pat(Box::new(pat));
        return Box::new(body);
      }
    },
    ForHead::VarDecl(mut var) => {
      if let Some(decl) = var.decls.first_mut() {
        decl.init = Some(Box::new(item.into()));
      }
      Stmt::Decl(Decl::Var(var))
    }
    // This only declares names.
    using => {
      *left = using;
      return Box::new(body);
    }
  };
  with_head(vec![stmt], body)
}
