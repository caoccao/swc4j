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
//! var N; // enum N { A = 1, B = f() }
//! (function(N) {
//!   N[N["A"] = 1] = "A";
//!   N[N["B"] = f()] = "B";
//! })(N || (N = {}));
//! ```
//!
//! Keep SWC's pure annotation only when initializers have no effects and writes cannot call setters or throw.

use std::collections::{HashMap, HashSet};

use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::texts::{constant_text, split_texts, template_text, unescaped};
use crate::inference::skip_assertions;
use crate::symbols::written_name;

/// SWC keeps the positions of the declarations in the code that it generates.
pub(super) struct EnumObjects<'a> {
  /// The positions of all enums.
  pub enums: &'a HashSet<Span>,
  /// The calls that have to run as soon as the object of an enum exists, with the object as the first argument.
  pub entries: HashMap<Span, Expr>,
  /// Whether a write can call a setter or fail on an inherited property.
  pub observable_writes: bool,
  pub unresolved: SyntaxContext,
}

/// The receiver can alias Object.prototype, so scan for observable writes regardless of its name.
pub(super) struct Definitions(bool);

/// An inherited getter can rewrite later descriptors, so any accessor makes the whole file conservative.
fn observable_descriptor(descriptor: &Expr) -> bool {
  let Expr::Object(descriptor) = skip_assertions(descriptor) else {
    return true;
  };
  let name = |name: &PropName| match name {
    PropName::BigInt(_) | PropName::Num(_) => Some(String::new()),
    PropName::Computed(key) => constant_text(&key.expr),
    PropName::Ident(id) => Some(id.sym.to_string()),
    PropName::Str(text) => Some(text.value.to_string_lossy().into_owned()),
  };
  let mut writable = false;
  for prop in &descriptor.props {
    let PropOrSpread::Prop(prop) = prop else {
      return true;
    };
    let key = match &**prop {
      // The runtime reads enumerable and configurable before value and writable. A getter
      // can delete either data field before that check.
      Prop::Getter(_) | Prop::Assign(_) => return true,
      Prop::KeyValue(prop) => {
        let key = name(&prop.key);
        if key.as_deref() == Some("__proto__")
          && !prop.key.is_computed()
          && !matches!(skip_assertions(&prop.value), Expr::Lit(Lit::Null(_)))
        {
          return true;
        }
        if key.as_deref() == Some("writable") {
          writable = matches!(skip_assertions(&prop.value), Expr::Lit(Lit::Bool(value)) if value.value);
          continue;
        }
        key
      }
      Prop::Method(method) => name(&method.key),
      Prop::Setter(setter) => name(&setter.key),
      Prop::Shorthand(id) => Some(id.sym.to_string()),
    };
    if matches!(key.as_deref(), Some("writable" | "get" | "set") | None) {
      return true;
    }
  }
  !writable
}

impl Definitions {
  /// The code of a module can only know its own prototype changes. A script shares its objects with the other scripts.
  pub fn find(code: &impl VisitWith<Self>, is_script: bool) -> bool {
    let mut definitions = Self(is_script);
    if !is_script {
      code.visit_with(&mut definitions);
    }
    definitions.0
  }
}

impl Definitions {
  /// An alias can extract Reflect.get or a function constructor with any of the property syntaxes.
  fn read_key(&mut self, name: &str) {
    self.0 |= matches!(name, "get" | "constructor");
  }

  fn add_text(&mut self, text: &str) {
    // The code in a string can have an escape sequence in a name.
    let has_name = |text: &str| {
      let names = [
        "__defineGetter__",
        "__defineSetter__",
        "defineProperties",
        "defineProperty",
        "freeze",
      ];
      names.iter().any(|name| text.contains(name))
    };
    if matches!(text, "eval" | "Function")
      || has_name(text)
      || text.contains('\\') && has_name(&unescaped(text))
      || text.contains("getOwnPropertyDescriptor")
    {
      self.0 = true;
    }
  }
}

impl Visit for Definitions {
  fn visit_bin_expr(&mut self, bin: &BinExpr) {
    let (texts, others) = split_texts(bin);
    texts.iter().for_each(|text| self.add_text(text));
    others.into_iter().for_each(|other| other.visit_with(self));
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    let callee = call.callee.as_expr().map(|callee| skip_assertions(callee));
    if let Some(Expr::Member(member)) = callee
      && written_name(&member.prop).as_deref() == Some("defineProperty")
      && !matches!(skip_assertions(&member.obj), Expr::Ident(id) if id.sym == "Reflect")
      && let [_, _, descriptor] = &*call.args
      && call.args.iter().all(|arg| arg.spread.is_none())
    {
      self.0 |= observable_descriptor(&descriptor.expr);
      member.obj.visit_with(self);
      return call.args.visit_with(self);
    }
    call.visit_children_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    // The functions for constant enums define no setter.
    if !class.span.is_dummy() {
      class.visit_children_with(self);
    }
  }

  fn visit_computed_prop_name(&mut self, name: &ComputedPropName) {
    if let Some(key) = constant_text(&name.expr) {
      self.read_key(&key);
      self.add_text(&key);
    } else if !name.expr.is_lit() {
      self.0 = true;
    }
    name.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    if !function.function.span.is_dummy() {
      function.visit_children_with(self);
    }
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.add_text(&id.sym);
  }

  fn visit_ident_name(&mut self, name: &IdentName) {
    self.add_text(&name.sym);
  }

  fn visit_object_pat_prop(&mut self, prop: &ObjectPatProp) {
    match prop {
      ObjectPatProp::Assign(assign) => self.read_key(&assign.key.sym),
      ObjectPatProp::KeyValue(pair) => match &pair.key {
        PropName::Ident(id) => self.read_key(&id.sym),
        PropName::Str(text) => self.read_key(&text.value.to_string_lossy()),
        _ => {}
      },
      _ => {}
    }
    prop.visit_children_with(self);
  }

  fn visit_super_prop_expr(&mut self, member: &SuperPropExpr) {
    if let SuperProp::Ident(id) = &member.prop {
      self.read_key(&id.sym);
    }
    member.visit_children_with(self);
  }

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    if let MemberProp::Ident(id) = &member.prop {
      self.read_key(&id.sym);
    }
    // The key of `N[N["A"] = 1] = "A"` is the value of a member.
    if let MemberProp::Computed(key) = &member.prop
      && key.span.is_dummy()
      && let Expr::Assign(assign) = &*key.expr
      && let AssignTarget::Simple(SimpleAssignTarget::Member(target)) = &assign.left
      && let (Expr::Ident(object), Expr::Ident(id)) = (&*member.obj, &*target.obj)
      && object.to_id() == id.to_id()
    {
      return assign.visit_with(self);
    }
    member.visit_children_with(self);
  }

  fn visit_str(&mut self, text: &Str) {
    self.add_text(&text.value.to_string_lossy());
  }

  fn visit_tpl(&mut self, template: &Tpl) {
    if let Some(text) = template_text(template) {
      return self.add_text(&text);
    }
    template.visit_children_with(self);
  }

  fn visit_tpl_element(&mut self, element: &TplElement) {
    self.add_text(&element.raw);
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

/// The object of an enum for its function, as in TypeScript.
fn enum_object(name: Ident) -> Expr {
  let create = ObjectLit::default().make_assign_to(AssignOp::Assign, name.clone().into());
  Expr::from(name).make_bin(BinaryOp::LogicalOr, create.wrap_with_paren())
}

/// `N` instead of the result of the function, which does not know the assignments to the variable.
fn without_result(call: &mut CallExpr) {
  if let Some(function) = call.callee.as_mut_expr().and_then(|callee| match &mut **callee {
    Expr::Paren(paren) => paren.expr.as_mut_fn_expr(),
    callee => callee.as_mut_fn_expr(),
  }) && let Some(body) = &mut function.function.body
  {
    body.stmts.retain(|stmt| !stmt.is_return_stmt());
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
    self.observable_writes || stmts.any(|stmt| self.value_runs_code(&stmt.expr, &object.to_id()))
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
    let (function, _) = parts(init)?;
    if !self.runs_code(function) {
      return None;
    }
    let (_, arg) = parts(init)?;
    *arg = enum_object(name);
    let mut call = *declarator.init.take()?;
    call.as_mut_call().into_iter().for_each(without_result);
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
      *arg = enum_object(id.take());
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
