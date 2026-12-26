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
//! The code of enums whose members other code calculates.
//!
//! SWC only assigns the variable of an enum after all members have their values. In TypeScript, the code that calculates a
//! member can already use the variable. The same applies to a setter of `Object.prototype` that gets the value of a member.
//!
//! ```js
//! var N = N || {}; // enum N { A = 1, B = f() }
//! (function(N) {
//!   N[N["A"] = 1] = "A";
//!   N[N["B"] = f()] = "B";
//! })(N);
//! ```

use std::collections::{HashMap, HashSet};

use swc_common::{DUMMY_SP, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use crate::inference::skip_assertions;
use crate::symbols::written_name;

/// SWC keeps the positions of the declarations in the code that it generates.
pub(super) struct EnumObjects<'a> {
  /// The positions of all enums.
  pub enums: &'a HashSet<Span>,
  /// The calls that have to run as soon as the object of an enum exists, with the object as the first argument.
  pub entries: HashMap<Span, Expr>,
  /// Whether the program can add setters to the prototype of all objects.
  pub has_setters: bool,
  pub unresolved: SyntaxContext,
}

/// Whether code can add a setter to the prototype of all objects.
#[derive(Default)]
pub(super) struct Setters {
  has_prototype: bool,
  has_setter: bool,
}

impl Setters {
  pub fn exist(code: &impl VisitWith<Self>) -> bool {
    let mut setters = Self::default();
    code.visit_with(&mut setters);
    setters.has_prototype && setters.has_setter
  }

  fn add(&mut self, name: &str) {
    self.has_setter |= matches!(name, "__defineSetter__" | "defineProperties" | "defineProperty");
  }
}

impl Visit for Setters {
  fn visit_ident_name(&mut self, name: &IdentName) {
    self.add(&name.sym);
    self.has_prototype |= name.sym == "getPrototypeOf";
  }

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    let name = written_name(&member.prop);
    let is_prototype = |expr: &Expr| {
      let member = expr.as_member().filter(|member| member.obj.is_ident_ref_to("Object"));
      member.is_some_and(|member| written_name(&member.prop).is_some_and(|name| name == "prototype"))
    };
    if is_prototype(&member.obj) && name.as_ref().is_some_and(|name| name != "__defineSetter__") {
      // A method such as `Object.prototype.hasOwnProperty` changes nothing.
      return member.prop.visit_with(self);
    }
    self.has_prototype |= name.is_some_and(|name| match &*name {
      "__proto__" => true,
      "prototype" => member.obj.is_ident_ref_to("Object"),
      _ => false,
    });
    member.visit_children_with(self);
  }

  fn visit_str(&mut self, text: &Str) {
    self.add(&text.value.to_string_lossy());
  }
}

/// The function in `(function(N) { ... })(N)`, and what it gets.
fn parts(call: &mut Expr) -> Option<(&mut Function, &mut Expr)> {
  let Expr::Call(CallExpr {
    callee: Callee::Expr(callee),
    args,
    ..
  }) = call
  else {
    return None;
  };
  let callee = match &mut **callee {
    Expr::Paren(paren) => &mut *paren.expr,
    callee => callee,
  };
  Some((&mut callee.as_mut_fn_expr()?.function, &mut args.first_mut()?.expr))
}

/// SWC tells other tools by the position of the call that it is pure, so that they can remove it with the enum.
fn mark_impure(call: &mut Expr) {
  if let Expr::Call(call) = call {
    call.span = DUMMY_SP;
  }
}

/// The name of the enum in its function.
fn object(function: &Function) -> Option<Ident> {
  let param = function.params.first()?;
  param.pat.as_ident().map(Ident::from)
}

impl EnumObjects<'_> {
  /// Whether the values of the members can run code of the program. A global name can be an accessor.
  fn runs_code(&self, function: &Function) -> bool {
    let Some(object) = object(function) else {
      return false;
    };
    let stmts = function.body.iter().flat_map(|body| &body.stmts);
    let mut stmts = stmts.filter_map(|stmt| stmt.as_expr());
    self.has_setters || stmts.any(|stmt| self.value_runs_code(&stmt.expr, &object.to_id()))
  }

  /// The value in `N["A"] = "a"`, or in the assignment that is the key of `N[N["A"] = 1] = "A"`.
  fn value_runs_code(&self, member: &Expr, object: &Id) -> bool {
    let Expr::Assign(assign) = member else {
      return true;
    };
    let key = match &assign.left {
      AssignTarget::Simple(SimpleAssignTarget::Member(target)) => target.prop.as_computed(),
      _ => None,
    };
    match key.map(|key| &*key.expr) {
      Some(key @ Expr::Assign(_)) => self.value_runs_code(key, object),
      _ => self.can_run(&assign.right, object),
    }
  }

  fn can_run(&self, expr: &Expr, object: &Id) -> bool {
    match skip_assertions(expr) {
      Expr::Bin(bin) => self.can_run(&bin.left, object) || self.can_run(&bin.right, object),
      Expr::Ident(id) => {
        let is_constant = id.ctxt == self.unresolved && matches!(&*id.sym, "Infinity" | "NaN" | "undefined");
        id.to_id() != *object && !is_constant
      }
      Expr::Lit(_) => false,
      Expr::Member(member) => {
        written_name(&member.prop).is_none() || !matches!(&*member.obj, Expr::Ident(id) if id.to_id() == *object)
      }
      Expr::Tpl(template) => template.exprs.iter().any(|expr| self.can_run(expr, object)),
      Expr::Unary(unary) => self.can_run(&unary.arg, object),
      _ => true,
    }
  }

  fn add_entry(&mut self, span: Span, call: &mut Expr) {
    if let Some(mut entry) = self.entries.remove(&span)
      && let Some((function, _)) = parts(call)
      && let Some(object) = object(function)
      && let Some(body) = &mut function.body
    {
      // The variable around the function can still be without a value.
      if let Some(arg) = entry.as_mut_call().and_then(|call| call.args.first_mut()) {
        *arg = object.as_arg();
      }
      body.stmts.insert(0, entry.into_stmt());
      mark_impure(call);
    }
  }

  /// Take the call out of the declaration of an enum if the variable needs its value before the call.
  fn split(&mut self, variable: &mut VarDecl) -> Option<Stmt> {
    if !self.enums.contains(&variable.span) {
      return None;
    }
    let declarator = variable.decls.first_mut()?;
    let name = Ident::from(declarator.name.as_ident()?);
    let init = declarator.init.as_mut()?;
    self.add_entry(variable.span, init);
    let (function, arg) = parts(init)?;
    if !self.runs_code(function) {
      return None;
    }
    let object = std::mem::replace(arg, name.into());
    if let Some(body) = &mut function.body {
      body.stmts.retain(|stmt| !stmt.is_return_stmt());
    }
    let mut call = std::mem::replace(&mut **init, object);
    mark_impure(&mut call);
    Some(call.into_stmt())
  }

  fn split_all<T: From<Stmt>>(&mut self, items: &mut Vec<T>, mut variable: impl FnMut(&mut T) -> Option<&mut VarDecl>) {
    for mut item in std::mem::take(items) {
      let call = variable(&mut item).and_then(|variable| self.split(variable));
      items.push(item);
      items.extend(call.map(T::from));
    }
  }
}

impl VisitMut for EnumObjects<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr_stmt(&mut self, stmt: &mut ExprStmt) {
    stmt.visit_mut_children_with(self);
    self.add_entry(stmt.span, &mut stmt.expr);
  }

  fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
    items.visit_mut_children_with(self);
    self.split_all(items, |item| match item {
      ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
        decl: Decl::Var(variable),
        ..
      }))
      | ModuleItem::Stmt(Stmt::Decl(Decl::Var(variable))) => Some(variable),
      _ => None,
    });
  }

  fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
    stmts.visit_mut_children_with(self);
    self.split_all(stmts, |stmt| match stmt {
      Stmt::Decl(Decl::Var(variable)) => Some(variable),
      _ => None,
    });
  }
}
