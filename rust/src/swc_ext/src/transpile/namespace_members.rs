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
//! The variables of the enums and namespaces in a namespace.
//!
//! SWC reads an exported enum from the object of its namespace each time, e.g. `N.E.A` instead of `E.A`, so that the code
//! sees all changes of this object. In TypeScript, the code has a variable for the enum, which has no value before the
//! declaration:
//!
//! ```js
//! (function(N) {
//!   let E;
//!   (function(E) {
//!     E[E["A"] = 42] = "A";
//!   })(E = N.E || (N.E = {}));
//!   N.x = E.A;
//! })(N || (N = {}));
//! ```
//!
//! The variable of an enum that nothing else in the namespace uses is not necessary.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::names::is_direct_eval;
use super::transpiler::TypeScriptSyntax;

/// What a namespace knows about its enums and namespaces.
struct Members {
  object: Id,
  /// Whether other code can use all names.
  has_eval: bool,
  /// The variables of the exported ones.
  locals: HashMap<Atom, Ident>,
  /// The classes and functions that the namespace also exports with these names. Their declarations are the variables.
  declared: HashSet<Atom>,
  used: HashSet<Atom>,
}

/// SWC keeps the positions of the declarations and of their names in the code that it generates.
pub(super) struct NamespaceMembers<'a> {
  syntax: &'a TypeScriptSyntax,
  namespaces: Vec<Members>,
}

/// The object that the function in `(function(E) { ... })(object)` gets.
fn object_of_call(stmt: &mut Stmt) -> Option<&mut Expr> {
  let call = stmt.as_mut_expr()?.expr.as_mut_call()?;
  let callee = match &**call.callee.as_expr()? {
    Expr::Paren(paren) => &paren.expr,
    callee => callee,
  };
  match (callee, &mut *call.args) {
    (Expr::Fn(_), [arg]) => Some(&mut arg.expr),
    _ => None,
  }
}

/// The object of a declaration that can already exist, e.g. of `E || (E = {})`.
fn existing_object(object: &Expr) -> &Expr {
  match object {
    Expr::Bin(bin) if bin.op == BinaryOp::LogicalOr => &bin.left,
    object => object,
  }
}

/// The names of `N.E` if it was only `E` in the source.
fn generated_member(member: &MemberExpr) -> Option<(&Ident, &IdentName)> {
  let (object, name) = (member.obj.as_ident()?, member.prop.as_ident()?);
  (object.span.is_dummy() || object.span == name.span).then_some((object, name))
}

fn variable(id: Ident) -> Stmt {
  let declarator = VarDeclarator {
    span: DUMMY_SP,
    name: id.into(),
    init: None,
    definite: false,
  };
  Stmt::Decl(Decl::Var(Box::new(VarDecl {
    kind: VarDeclKind::Let,
    decls: vec![declarator],
    ..Default::default()
  })))
}

impl<'a> NamespaceMembers<'a> {
  pub fn new(syntax: &'a TypeScriptSyntax) -> Self {
    Self {
      syntax,
      namespaces: vec![],
    }
  }

  /// The name of an enum or a namespace whose declaration gets this object.
  fn exported_name<'e>(&self, object: &'e Expr, namespace: &Id) -> Option<&'e IdentName> {
    let (object, name) = generated_member(existing_object(object).as_member()?)?;
    (object.to_id() == *namespace && self.syntax.children.contains(&name.span)).then_some(name)
  }

  fn members(&self, object: Id, body: &mut FunctionBody) -> Members {
    let mut locals = HashMap::new();
    for stmt in &mut body.stmts {
      if let Some(call) = object_of_call(stmt)
        && let Some(name) = self.exported_name(call, &object)
      {
        locals.insert(name.sym.clone(), Ident::new_private(name.sym.clone(), DUMMY_SP));
      }
    }
    let mut declared = HashSet::new();
    for stmt in &body.stmts {
      let id = match stmt {
        Stmt::Decl(Decl::Class(class)) => &class.ident,
        Stmt::Decl(Decl::Fn(function)) => &function.ident,
        _ => continue,
      };
      if let Some(local) = locals.get_mut(&id.sym) {
        *local = Ident::new(id.sym.clone(), DUMMY_SP, id.ctxt);
        declared.insert(id.sym.clone());
      }
    }
    Members {
      object,
      has_eval: false,
      locals,
      declared,
      used: HashSet::new(),
    }
  }

  /// Declares the variables right before the first declaration that gives them a value.
  fn declare(&self, mut members: Members, body: &mut FunctionBody) {
    // SWC declares the variables of namespaces without an export at the end, so that they exist before.
    let mut hidden: HashMap<Id, Ident> = HashMap::new();
    body.stmts.retain_mut(|stmt| {
      let Stmt::Decl(Decl::Var(variables)) = stmt else {
        return true;
      };
      if variables.kind != VarDeclKind::Var || !variables.span.is_dummy() {
        return true;
      }
      variables.decls.retain(|declarator| match &declarator.name {
        Pat::Ident(id) if declarator.init.is_none() => {
          hidden.insert(id.to_id(), id.into());
          false
        }
        _ => true,
      });
      !variables.decls.is_empty()
    });
    let mut stmts = Vec::with_capacity(body.stmts.len());
    for mut stmt in body.stmts.take() {
      if let Some(object) = object_of_call(&mut stmt) {
        if let Expr::Ident(id) = existing_object(object) {
          stmts.extend(hidden.remove(&id.to_id()).map(variable));
        } else if let Some(name) = self.exported_name(object, &members.object).cloned() {
          if let Expr::Member(member) = &*object {
            // SWC expects that the object of an earlier declaration still exists.
            let create = ObjectLit::default().make_assign_to(AssignOp::Assign, member.clone().into());
            *object = object.take().make_bin(BinaryOp::LogicalOr, create.wrap_with_paren());
          }
          if let Some(local) = members.locals.get(&name.sym)
            && (members.has_eval || members.declared.contains(&name.sym) || members.used.contains(&name.sym))
          {
            if members.declared.insert(name.sym) {
              stmts.push(variable(local.clone()));
            }
            *object = object.take().make_assign_to(AssignOp::Assign, local.clone().into());
          }
        }
      }
      stmts.push(stmt);
    }
    stmts.extend(hidden.into_values().map(variable));
    body.stmts = stmts;
  }

  /// The variable for `N.E` if it was only `E` in the source.
  fn local(&mut self, member: &MemberExpr) -> Option<Ident> {
    let (object, name) = generated_member(member)?;
    self.local_of(object, name)
  }

  fn local_of(&mut self, object: &Ident, name: &IdentName) -> Option<Ident> {
    if self.syntax.children.contains(&name.span) {
      return None;
    }
    let id = object.to_id();
    let members = self.namespaces.iter_mut().rev().find(|members| members.object == id)?;
    // Only the export of a class or a function uses the object.
    if members.declared.contains(&name.sym) {
      return None;
    }
    let mut local = members.locals.get(&name.sym)?.clone();
    members.used.insert(name.sym.clone());
    local.span = name.span;
    Some(local)
  }
}

impl VisitMut for NamespaceMembers<'_> {
  noop_visit_mut_type!();

  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    if is_direct_eval(call) {
      self.namespaces.iter_mut().for_each(|members| members.has_eval = true);
    }
    call.visit_mut_children_with(self);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    expr.visit_mut_children_with(self);
    if let Expr::Member(member) = expr
      && let Some(local) = self.local(member)
    {
      *expr = local.into();
    }
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    // SWC keeps the original module block span on the namespace wrapper.
    if let Some(body) = &mut function.body
      && self.syntax.blocks.contains_key(&body.span)
      && let [param] = function.params.as_slice()
      && let Pat::Ident(id) = &param.pat
    {
      let members = self.members(id.to_id(), body);
      self.namespaces.push(members);
      body.visit_mut_children_with(self);
      if let Some(members) = self.namespaces.pop() {
        self.declare(members, body);
      }
    } else {
      function.visit_mut_children_with(self);
    }
  }

  fn visit_mut_jsx_object(&mut self, object: &mut JSXObject) {
    object.visit_mut_children_with(self);
    if let JSXObject::JSXMemberExpr(member) = object
      && let JSXObject::Ident(id) = &member.obj
      && id.span() == member.prop.span
      && let Some(local) = self.local_of(id, &member.prop)
    {
      *object = local.into();
    }
  }

  fn visit_mut_simple_assign_target(&mut self, target: &mut SimpleAssignTarget) {
    target.visit_mut_children_with(self);
    if let SimpleAssignTarget::Member(member) = target
      && let Some(local) = self.local(member)
    {
      *target = local.into();
    }
  }
}
