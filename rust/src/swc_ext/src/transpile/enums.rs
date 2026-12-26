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

use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::names::is_direct_eval;
use crate::inference::skip_assertions;
use crate::symbols::written_name;

/// SWC keeps the positions of the declarations in the code that it generates.
pub(super) struct EnumObjects<'a> {
  /// The positions of all enums.
  pub enums: &'a HashSet<Span>,
  /// The calls that have to run as soon as the object of an enum exists, with the object as the first argument.
  pub entries: HashMap<Span, Expr>,
  /// Whether the file can add setters to the prototype of all objects.
  pub has_setters: bool,
  pub unresolved: SyntaxContext,
}

/// Whether code can add a setter to the prototype of all objects. Too many expressions lead to this prototype, so that the
/// functions that define a setter decide this, with each object that they could get.
#[derive(Default)]
pub(super) struct Setters {
  /// The variables that can have the object with these functions.
  aliases: HashSet<Id>,
  exist: bool,
  /// The variables with members whose names only the running program knows.
  unnamed: HashSet<Id>,
}

/// The text of a string, also with several parts.
fn constant_text(expr: &Expr) -> Option<String> {
  match skip_assertions(expr) {
    Expr::Bin(bin) if bin.op == BinaryOp::Add => {
      let mut parts = vec![constant_text(&bin.right)?];
      let mut left = &*bin.left;
      while let Expr::Bin(bin) = skip_assertions(left)
        && bin.op == BinaryOp::Add
      {
        parts.push(constant_text(&bin.right)?);
        left = &bin.left;
      }
      parts.push(constant_text(left)?);
      parts.reverse();
      Some(parts.concat())
    }
    Expr::Lit(Lit::Str(text)) => Some(text.value.to_string_lossy().into_owned()),
    Expr::Tpl(template) if template.exprs.is_empty() => {
      let texts = template.quasis.iter();
      Some(
        texts
          .filter_map(|text| Some(text.cooked.as_ref()?.to_string_lossy()))
          .collect(),
      )
    }
    _ => None,
  }
}

/// Whether a property with this descriptor has no setter for sure.
fn has_no_setter(descriptor: &Expr) -> bool {
  let Expr::Object(descriptor) = skip_assertions(descriptor) else {
    return false;
  };
  let is_other_name = |name: &PropName| match name {
    PropName::BigInt(_) | PropName::Num(_) => true,
    PropName::Computed(_) => false,
    PropName::Ident(id) => id.sym != "set" && id.sym != "__proto__",
    PropName::Str(text) => text.value != *"set" && text.value != *"__proto__",
  };
  descriptor.props.iter().all(|prop| match prop {
    PropOrSpread::Prop(prop) => match &**prop {
      Prop::Assign(_) => false,
      Prop::Getter(getter) => is_other_name(&getter.key),
      Prop::KeyValue(value) => is_other_name(&value.key),
      Prop::Method(method) => is_other_name(&method.key),
      Prop::Setter(setter) => is_other_name(&setter.key),
      Prop::Shorthand(id) => id.sym != "set",
    },
    PropOrSpread::Spread(_) => false,
  })
}

impl Setters {
  pub fn exist(code: &impl VisitWith<Self>) -> bool {
    let mut setters = Self::default();
    code.visit_with(&mut setters);
    setters.exist || !setters.aliases.is_disjoint(&setters.unnamed)
  }

  fn add(&mut self, text: &str) {
    self.exist |= ["__defineSetter__", "defineProperties", "defineProperty"]
      .iter()
      .any(|name| text.contains(name));
  }

  /// Whether the value can be `Object` or `Reflect`.
  fn is_alias(&self, value: &Expr) -> bool {
    match skip_assertions(value) {
      Expr::Ident(id) => matches!(&*id.sym, "Object" | "Reflect") || self.aliases.contains(&id.to_id()),
      Expr::Member(member) => {
        written_name(&member.prop).is_some_and(|name| matches!(&*name, "Object" | "Reflect" | "constructor"))
      }
      _ => false,
    }
  }

  fn add_alias(&mut self, target: Option<&BindingIdent>, value: &Expr) {
    if let Some(id) = target
      && self.is_alias(value)
    {
      self.aliases.insert(id.to_id());
    }
  }
}

impl Visit for Setters {
  fn visit_assign_expr(&mut self, assign: &AssignExpr) {
    self.add_alias(assign.left.as_ident(), &assign.right);
    assign.visit_children_with(self);
  }

  fn visit_bin_expr(&mut self, bin: &BinExpr) {
    if bin.op == BinaryOp::Add {
      let mut parts = String::new();
      let mut left = bin;
      // Only the outer one of several additions has the whole text.
      loop {
        match constant_text(&left.right) {
          Some(text) => parts.insert_str(0, &text),
          None => {
            self.add(&std::mem::take(&mut parts));
            left.right.visit_with(self);
          }
        }
        match skip_assertions(&left.left) {
          Expr::Bin(bin) if bin.op == BinaryOp::Add => left = bin,
          _ => break,
        }
      }
      match constant_text(&left.left) {
        Some(text) => parts.insert_str(0, &text),
        None => left.left.visit_with(self),
      }
      return self.add(&parts);
    }
    bin.visit_children_with(self);
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    // The code in a string can also use the variable of the enum.
    self.exist |= is_direct_eval(call)
      && call
        .args
        .first()
        .is_some_and(|code| constant_text(&code.expr).is_none());
    if let Some(member) = call.callee.as_expr().and_then(|callee| callee.as_member())
      && written_name(&member.prop).is_some_and(|name| name == "defineProperty")
      && let [object, name, descriptor, ..] = &*call.args
      && call.args.iter().all(|arg| arg.spread.is_none())
      && has_no_setter(&descriptor.expr)
    {
      member.obj.visit_with(self);
      object.visit_with(self);
      name.visit_with(self);
      return descriptor.visit_with(self);
    }
    call.visit_children_with(self);
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.add(&id.sym);
  }

  fn visit_ident_name(&mut self, name: &IdentName) {
    self.add(&name.sym);
  }

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    if let MemberProp::Computed(key) = &member.prop
      && !matches!(&*key.expr, Expr::Lit(_))
      && constant_text(&key.expr).is_none()
    {
      match skip_assertions(&member.obj) {
        Expr::Ident(id) if !self.is_alias(&member.obj) => {
          self.unnamed.insert(id.to_id());
        }
        object => self.exist |= self.is_alias(object),
      }
    }
    member.visit_children_with(self);
  }

  fn visit_str(&mut self, text: &Str) {
    self.add(&text.value.to_string_lossy());
  }

  fn visit_tpl_element(&mut self, element: &TplElement) {
    self.add(&element.raw);
  }

  fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
    if let Some(value) = &declarator.init {
      self.add_alias(declarator.name.as_ident(), value);
      // The name of a property in a pattern can also be unknown.
      let has_unknown_name = |prop: &ObjectPatProp| match prop {
        ObjectPatProp::KeyValue(prop) => prop
          .key
          .as_computed()
          .is_some_and(|key| constant_text(&key.expr).is_none()),
        _ => false,
      };
      self.exist |= self.is_alias(value)
        && declarator
          .name
          .as_object()
          .is_some_and(|pattern| pattern.props.iter().any(has_unknown_name));
    }
    declarator.visit_children_with(self);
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
    if self.enums.contains(&stmt.span)
      && let Some((_, arg)) = parts(&mut stmt.expr)
      && let Expr::Ident(id) = arg
    {
      // SWC expects that the object of an earlier declaration still exists.
      let create = ObjectLit::default().make_assign_to(AssignOp::Assign, id.clone().into());
      *arg = arg.take().make_bin(BinaryOp::LogicalOr, create.wrap_with_paren());
    }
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
