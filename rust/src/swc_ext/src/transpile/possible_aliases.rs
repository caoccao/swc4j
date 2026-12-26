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

//! Reads the targets of aliases that might be only a type.
//!
//! TypeScript removes `import V = F.x` if `x` is only a type. A computed
//! member such as `static [k]() {}` can have the same name, and the type of
//! `k` can come from another file. The generated code then looks for an own
//! property, so that it neither loses a value nor runs an inherited getter:
//!
//! ```js
//! const _object = F, _own = Object.getOwnPropertyDescriptor(_object, "x"), V = _own ? _object.x : void 0;
//! if (_own) module.exports = V;
//! ```
//!
//! The object is read once, because a proxy can change the variable while the
//! code looks for the property. It might not exist if it is only declared.
//!
//! A program can only use such an alias in an export or in another alias. The
//! export only happens if the property exists, whatever its value is. An ES
//! module has to export something, which is `undefined` then. An alias of an
//! alias uses the result of the first one.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::names::reserve_from;
use super::namespaces::{is_not_built_in, own_descriptor};
use crate::symbols::PossibleAlias;

/// The variables with the descriptors that more than one statement needs, by the aliases that read them.
#[derive(Default)]
pub(super) struct Descriptors {
  variables: HashMap<Span, Ident>,
  next: usize,
}

impl Descriptors {
  pub fn new(aliases: &HashMap<Span, PossibleAlias>, names: &mut HashSet<Atom>) -> Self {
    let mut descriptors = Self::default();
    let uses = aliases
      .iter()
      .filter(|(span, alias)| alias.in_namespace && alias.source != **span);
    let mut sources: Vec<_> = uses.map(|(_, alias)| alias.source).collect();
    sources.sort_unstable();
    for source in sources {
      descriptors.add(source, names);
    }
    descriptors
  }

  pub fn add(&mut self, source: Span, names: &mut HashSet<Atom>) -> Ident {
    let next = &mut self.next;
    let variable = self
      .variables
      .entry(source)
      .or_insert_with(|| Ident::new_private(reserve_from(names, "_own", next), DUMMY_SP));
    variable.clone()
  }
}

/// SWC keeps the position of the last name of an alias.
pub(super) struct PossibleAliases<'a> {
  pub aliases: &'a HashMap<Span, PossibleAlias>,
  pub descriptors: &'a Descriptors,
  pub object: &'a Expr,
  /// A name that the program does not use.
  pub receiver: Atom,
  /// The descriptors that need a variable for the whole program.
  pub shared: Vec<Ident>,
}

/// An alias whose member is not known to exist.
enum Possible {
  /// It reads the member.
  Member {
    member: MemberExpr,
    receiver: Ident,
    object: Box<Expr>,
    test: Expr,
    descriptor: Option<Ident>,
  },
  /// It refers to another alias, and the variable tells whether that has a value.
  Alias(Ident),
}

impl PossibleAliases<'_> {
  fn read(&self, expr: &mut Expr) -> Option<Possible> {
    let span = name_span(expr)?;
    let alias = self.aliases.get(&span)?;
    let descriptor = self.descriptors.variables.get(&alias.source).cloned();
    if alias.source != span {
      let is_used = alias.in_namespace;
      return descriptor.filter(|_| is_used).map(Possible::Alias);
    }
    let Expr::Member(member) = expr else { return None };
    let name = member.prop.as_ident()?.sym.clone();
    let mut member = member.take();
    let receiver = Ident::new_private(self.receiver.clone(), DUMMY_SP);
    let mut object = std::mem::replace(&mut member.obj, receiver.clone().into());
    let mut test = own_descriptor(self.object, receiver.clone().into(), Str::from(name), DUMMY_SP);
    if alias.is_ambient {
      if let Some(root) = root(&object).cloned() {
        object = Box::new(if_defined(root, object));
      }
      test = receiver.clone().make_bin(BinaryOp::LogicalAnd, test);
    }
    if let Some(built_in) = &alias.built_in {
      let own = Ident::new_private("own".into(), DUMMY_SP);
      let is_declared = own.clone().make_bin(
        BinaryOp::LogicalAnd,
        is_not_built_in(self.object, &own, built_in.clone().into()),
      );
      test = arrow(own, is_declared).as_call(DUMMY_SP, vec![test.as_arg()]);
    }
    Some(Possible::Member {
      member,
      receiver,
      object,
      test,
      descriptor,
    })
  }

  /// The test stores the descriptor if other statements need it.
  fn store(&mut self, test: Expr, descriptor: Option<Ident>) -> Expr {
    match descriptor {
      Some(own) => {
        self.shared.push(own.clone());
        test.make_assign_to(AssignOp::Assign, own.into())
      }
      None => test,
    }
  }

  /// `const _object = F, _own = ..., V = _own ? _object.x : void 0`. Returns false for another declaration.
  fn read_with_descriptor(&self, var: &mut VarDecl) -> bool {
    if let [decl] = var.decls.as_mut_slice()
      && let Some(init) = &mut decl.init
      && name_span(init).is_some_and(|span| self.descriptors.variables.contains_key(&span))
      && let Some(Possible::Member {
        member,
        receiver,
        object,
        test,
        descriptor: Some(own),
      }) = self.read(init)
    {
      **init = value(own.clone().into(), Box::new(member.into()));
      let decls = [declarator(receiver, object), declarator(own, Box::new(test))];
      var.decls.splice(0..0, decls);
      return true;
    }
    false
  }
}

impl VisitMut for PossibleAliases<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match self.read(expr) {
      Some(Possible::Alias(own)) => *expr = value(own.into(), Box::new(expr.take())),
      Some(Possible::Member {
        member,
        receiver,
        object,
        test,
        descriptor,
      }) => {
        let test = self.store(test, descriptor);
        *expr = arrow(receiver, value(test, Box::new(member.into()))).as_call(DUMMY_SP, vec![object.as_arg()]);
      }
      None => expr.visit_mut_children_with(self),
    }
  }

  fn visit_mut_module(&mut self, module: &mut Module) {
    // The exports of an ES module cannot have other variables next to them.
    for item in &mut module.body {
      let is_read = match item {
        ModuleItem::Stmt(Stmt::Decl(Decl::Var(var))) => self.read_with_descriptor(var),
        _ => false,
      };
      if !is_read {
        item.visit_mut_children_with(self);
      }
    }
    if !self.shared.is_empty() {
      let decls = self.shared.drain(..).map(|own| VarDeclarator {
        span: DUMMY_SP,
        name: own.into(),
        init: None,
        definite: false,
      });
      let shared = VarDecl {
        kind: VarDeclKind::Let,
        decls: decls.collect(),
        ..Default::default()
      };
      let index = super::var_decl_imports::count_directives(&module.body);
      module.body.insert(index, shared.into());
    }
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    // `N.V = F.x` exports an alias of a namespace.
    let possible = match stmt {
      Stmt::Expr(ExprStmt { expr, .. }) => match &mut **expr {
        Expr::Assign(assign) => self.read(&mut assign.right),
        _ => None,
      },
      _ => None,
    };
    let Some(possible) = possible else {
      return stmt.visit_mut_children_with(self);
    };
    let Stmt::Expr(ExprStmt { span, expr }) = stmt else {
      return;
    };
    let span = *span;
    let export = |test, stmt: &mut Stmt| {
      Stmt::If(IfStmt {
        span,
        test: Box::new(test),
        cons: Box::new(stmt.take()),
        alt: None,
      })
    };
    match possible {
      Possible::Alias(own) => *stmt = export(own.into(), stmt),
      Possible::Member {
        member,
        receiver,
        object,
        test,
        descriptor,
      } => {
        if let Expr::Assign(assign) = &mut **expr {
          *assign.right = member.into();
        }
        let test = self.store(test, descriptor);
        let receiver = VarDecl {
          kind: VarDeclKind::Const,
          decls: vec![declarator(receiver, object)],
          ..Default::default()
        };
        *stmt = Stmt::Block(BlockStmt {
          span,
          stmts: vec![receiver.into(), export(test, stmt)],
          ..Default::default()
        });
      }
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

/// `typeof F === "undefined" ? void 0 : F.A`
fn if_defined(root: Ident, object: Box<Expr>) -> Expr {
  let kind = UnaryExpr {
    span: DUMMY_SP,
    op: UnaryOp::TypeOf,
    arg: Box::new(root.into()),
  };
  CondExpr {
    span: DUMMY_SP,
    test: Box::new(kind.make_bin(BinaryOp::EqEqEq, Str::from("undefined"))),
    cons: Expr::undefined(DUMMY_SP),
    alt: object,
  }
  .into()
}

/// The position of the last name of `V` or `F.x`.
fn name_span(expr: &Expr) -> Option<Span> {
  match expr {
    Expr::Ident(id) => Some(id.span),
    Expr::Member(MemberExpr {
      prop: MemberProp::Ident(name),
      ..
    }) => Some(name.span),
    _ => None,
  }
}

fn root(mut object: &Expr) -> Option<&Ident> {
  while let Expr::Member(member) = object {
    object = &member.obj;
  }
  object.as_ident()
}

/// `test ? result : void 0`
fn value(test: Expr, result: Box<Expr>) -> Expr {
  CondExpr {
    span: DUMMY_SP,
    test: Box::new(test),
    cons: result,
    alt: Expr::undefined(DUMMY_SP),
  }
  .into()
}
