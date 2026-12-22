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

//! Reads the targets of aliases that might be only a type.
//!
//! TypeScript removes `import V = F.x` if `x` is only a type. A computed
//! member such as `static [k]() {}` can have the same name, and the type of
//! `k` can come from another file. The generated code then looks for an own
//! property, so that it neither loses a value nor runs an inherited getter:
//!
//! ```js
//! const _own = Object.getOwnPropertyDescriptor(F, "x"), V = _own ? F.x : void 0;
//! if (_own) module.exports = V;
//! ```
//!
//! A program can only use such an alias in an export or in another alias. The
//! export only happens if the property exists, whatever its value is. An ES
//! module has to export something, which is `undefined` then.

use std::collections::HashMap;

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::namespaces::{is_not_built_in, own_descriptor};

/// SWC keeps the position of the last name of an alias.
pub(super) struct PossibleAliases<'a> {
  /// The members, and the values that they have if the program does not declare them.
  pub members: &'a HashMap<Span, Option<Lit>>,
  pub object: &'a Expr,
  /// The variables with the descriptors for the exports of top-level aliases.
  pub owns: &'a HashMap<Atom, Ident>,
  /// A name that the program does not use.
  pub receiver: Atom,
}

/// An alias whose member is not known to exist.
struct Possible {
  member: MemberExpr,
  /// The object of the member, if reading it twice could differ.
  receiver: Option<(Ident, Box<Expr>)>,
  test: Expr,
}

impl PossibleAliases<'_> {
  fn read(&self, expr: &mut Expr) -> Option<Possible> {
    let Expr::Member(member) = expr else { return None };
    let MemberProp::Ident(name) = &member.prop else {
      return None;
    };
    let built_in = self.members.get(&name.span)?;
    let name = name.sym.clone();
    let mut member = member.take();
    let receiver = (!member.obj.is_ident()).then(|| {
      let id = Ident::new_private(self.receiver.clone(), DUMMY_SP);
      let object = std::mem::replace(&mut member.obj, id.clone().into());
      (id, object)
    });
    let mut test = own_descriptor(self.object, *member.obj.clone(), Str::from(name), DUMMY_SP);
    if let Some(built_in) = built_in {
      let own = Ident::new_private("own".into(), DUMMY_SP);
      let is_declared = own.clone().make_bin(
        BinaryOp::LogicalAnd,
        is_not_built_in(self.object, &own, built_in.clone().into()),
      );
      test = arrow(own, is_declared).as_call(DUMMY_SP, vec![test.as_arg()]);
    }
    Some(Possible { member, receiver, test })
  }

  /// `const _object = A.F, _own = ..., V = _own ? _object.x : void 0`. Returns false for another declaration.
  fn read_with_descriptor(&self, var: &mut VarDecl) -> bool {
    if let [decl] = var.decls.as_mut_slice()
      && let Some(own) = decl.name.as_ident().and_then(|id| self.owns.get(&id.sym))
      && let Some(Possible { member, receiver, test }) = decl.init.as_mut().and_then(|init| self.read(init))
    {
      decl.init = Some(Box::new(value(own.clone().into(), member)));
      let decls = receiver.into_iter().map(|(id, object)| declarator(id, object));
      let decls: Vec<_> = decls.chain([declarator(own.clone(), Box::new(test))]).collect();
      var.decls.splice(0..0, decls);
      return true;
    }
    false
  }
}

impl VisitMut for PossibleAliases<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let Some(Possible { member, receiver, test }) = self.read(expr) else {
      return expr.visit_mut_children_with(self);
    };
    let value = value(test, member);
    *expr = match receiver {
      Some((id, object)) => arrow(id, value).as_call(DUMMY_SP, vec![object.as_arg()]),
      None => value,
    };
  }

  /// The exports of an ES module cannot have other variables next to them.
  fn visit_mut_module_item(&mut self, item: &mut ModuleItem) {
    let is_read = match item {
      ModuleItem::Stmt(Stmt::Decl(Decl::Var(var))) => self.read_with_descriptor(var),
      _ => false,
    };
    if !is_read {
      item.visit_mut_children_with(self);
    }
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    // `N.V = F.x` exports an alias of a namespace.
    if let Stmt::Expr(ExprStmt { span, expr }) = stmt
      && let Expr::Assign(assign) = &mut **expr
      && let Some(Possible { member, receiver, test }) = self.read(&mut assign.right)
    {
      *assign.right = member.into();
      let span = *span;
      let export = Stmt::If(IfStmt {
        span,
        test: Box::new(test),
        cons: Box::new(stmt.take()),
        alt: None,
      });
      *stmt = match receiver {
        Some((id, object)) => {
          let receiver = VarDecl {
            kind: VarDeclKind::Const,
            decls: vec![declarator(id, object)],
            ..Default::default()
          };
          Stmt::Block(BlockStmt {
            span,
            stmts: vec![receiver.into(), export],
            ..Default::default()
          })
        }
        None => export,
      };
    } else {
      stmt.visit_mut_children_with(self);
    }
  }
}

fn arrow(param: Ident, body: Expr) -> Expr {
  ArrowExpr {
    params: vec![param.into()],
    body: Box::new(ArrowFunctionBody::Expr(Box::new(body))),
    ..Default::default()
  }
  .into()
}

fn declarator(id: Ident, init: Box<Expr>) -> VarDeclarator {
  VarDeclarator {
    span: DUMMY_SP,
    name: id.into(),
    init: Some(init),
    definite: false,
  }
}

/// `test ? member : void 0`
fn value(test: Expr, member: MemberExpr) -> Expr {
  CondExpr {
    span: DUMMY_SP,
    test: Box::new(test),
    cons: Box::new(member.into()),
    alt: Expr::undefined(DUMMY_SP),
  }
  .into()
}
