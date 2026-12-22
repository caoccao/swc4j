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

//! Creates the exports of namespaces as own properties.
//!
//! SWC assigns each export to a property of the namespace object, e.g.
//! `A.x = 42`. If the object is a class with a base class, a setter or a
//! read-only property of the base class would receive the assignment.
//! Functions and classes also have read-only properties such as `name`. The
//! base class can change until the assignment runs, so the generated code
//! looks at the object only then:
//!
//! ```js
//! const _exports = {};
//! for (const name of ["x"]) Object.defineProperty(_exports, name, {
//!   get: () => A[name],
//!   set: (value) => {
//!     const own = Object.getOwnPropertyDescriptor(A, name);
//!     if (own && (own.writable || own.set)) A[name] = value;
//!     else Object.defineProperty(A, name, { value: value, enumerable: true, writable: true, configurable: true });
//!   }
//! });
//! _exports.x = 42;
//! ```

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith};

use super::transpiler::TypeScriptSyntax;

/// The object that a namespace adds its exports to.
struct Receiver {
  id: Id,
  block: Span,
  /// The generated object that creates the properties.
  exports: Ident,
  /// The exports in the order of the code.
  names: Vec<Atom>,
  seen: HashSet<Atom>,
}

/// SWC keeps the spans of the declarations and of their names in the code that it generates.
pub(super) struct NamespaceExports<'a> {
  syntax: &'a TypeScriptSyntax,
  object: &'a Expr,
  /// A name that the program does not use.
  exports: Atom,
  receivers: Vec<Receiver>,
}

impl<'a> NamespaceExports<'a> {
  pub fn new(syntax: &'a TypeScriptSyntax, object: &'a Expr, exports: Atom) -> Self {
    Self {
      syntax,
      object,
      exports,
      receivers: vec![],
    }
  }

  /// `_exports.name` instead of `N.name`, if the assignment might not create an own property.
  fn redirect(&mut self, member: &mut MemberExpr, is_child: bool) -> bool {
    let (Expr::Ident(id), MemberProp::Ident(name)) = (&*member.obj, &member.prop) else {
      return false;
    };
    let id = id.to_id();
    let Some(receiver) = self.receivers.iter_mut().rev().find(|receiver| receiver.id == id) else {
      return false;
    };
    let properties = &self.syntax.properties;
    if !(properties.needs_own_property(receiver.block, &name.sym)
      || (is_child && properties.is_constructor(receiver.block)))
    {
      return false;
    }
    if receiver.seen.insert(name.sym.clone()) {
      receiver.names.push(name.sym.clone());
    }
    *member.obj = receiver.exports.clone().into();
    true
  }

  /// Creates an enum member named `__proto__`, which an assignment would treat as the prototype.
  fn define_proto_member(&self, expr: &mut Expr, reverse: bool, span: Span) {
    let Expr::Assign(assign) = expr else { return };
    let AssignTarget::Simple(SimpleAssignTarget::Member(target)) = &mut assign.left else {
      return;
    };
    let MemberProp::Computed(key) = &mut target.prop else {
      return;
    };
    // Numeric members use the result of the inner assignment for the reverse mapping.
    if key.expr.is_assign() {
      return self.define_proto_member(&mut key.expr, true, span);
    }
    if !matches!(&*key.expr, Expr::Lit(Lit::Str(s)) if s.value == "__proto__") {
      return;
    }
    let define = define_property(
      *target.obj.take(),
      Atom::from("__proto__"),
      *assign.right.take(),
      self.object,
      span,
    );
    *expr = if reverse {
      define.make_member("__proto__".into()).into()
    } else {
      define
    };
  }
}

impl VisitMut for NamespaceExports<'_> {
  fn visit_mut_bin_expr(&mut self, bin: &mut BinExpr) {
    bin.visit_mut_children_with(self);
    // A nested namespace or enum may merge with an own member, never an inherited object.
    if bin.op == BinaryOp::LogicalOr
      && bin.span.is_dummy()
      && let Expr::Member(member) = &*bin.left
      && let MemberProp::Ident(name) = &member.prop
      && self.syntax.children.contains(&name.span)
      && let Expr::Assign(assign) = &mut *bin.right
    {
      let span = name.span;
      let own = self
        .object
        .clone()
        .with_span(span)
        .make_member("getOwnPropertyDescriptor".into())
        .as_call(
          span,
          vec![member.obj.clone().as_arg(), Str::from(name.sym.clone()).as_arg()],
        );
      let is_redirected = match &mut assign.left {
        AssignTarget::Simple(SimpleAssignTarget::Member(target)) => self.redirect(target, true),
        _ => false,
      };
      if !is_redirected {
        let define = define_property(
          *member.obj.clone(),
          name.sym.clone(),
          ObjectLit::default().into(),
          self.object,
          span,
        );
        *bin.right = define.make_member(name.clone()).into();
      }
      // Read the own member once. Object(v) === v holds only for objects and functions, so configurable primitive slots such as a function's name and length are replaced.
      let value = Ident::new_private("value".into(), DUMMY_SP);
      let reusable = self
        .object
        .clone()
        .with_span(span)
        .as_call(span, vec![value.clone().as_arg()])
        .make_eq(value.clone())
        .make_bin(BinaryOp::LogicalAnd, value.clone());
      let check = ArrowExpr {
        params: vec![value.into()],
        body: Box::new(ArrowFunctionBody::Expr(Box::new(reusable))),
        ..Default::default()
      };
      *bin.left = check.as_call(
        span,
        vec![own.make_bin(BinaryOp::LogicalAnd, *bin.left.take()).as_arg()],
      );
    }
  }

  fn visit_mut_expr_stmt(&mut self, stmt: &mut ExprStmt) {
    stmt.visit_mut_children_with(self);
    if self.syntax.proto_members.contains(&stmt.span) {
      if let Expr::Seq(seq) = &mut *stmt.expr {
        for expr in &mut seq.exprs {
          self.define_proto_member(expr, false, stmt.span);
        }
      } else {
        self.define_proto_member(&mut stmt.expr, false, stmt.span);
      }
    }
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    // SWC keeps the original module block span on the namespace wrapper.
    if let Some(body) = &function.body
      && let Some(&directives) = self.syntax.blocks.get(&body.span)
      && let [param] = function.params.as_slice()
      && let Pat::Ident(id) = &param.pat
    {
      self.receivers.push(Receiver {
        id: id.to_id(),
        block: body.span,
        exports: Ident::new_private(self.exports.clone(), DUMMY_SP),
        names: vec![],
        seen: HashSet::new(),
      });
      let object = Ident::from(id);
      function.visit_mut_children_with(self);
      if let Some(receiver) = self.receivers.pop()
        && let Some(body) = &mut function.body
        && !receiver.names.is_empty()
      {
        let index = directives.min(body.stmts.len());
        let stmts = create_exports(&object, &receiver, self.object);
        body.stmts.splice(index..index, stmts);
      }
    } else {
      function.visit_mut_children_with(self);
    }
  }

  fn visit_mut_member_expr(&mut self, member: &mut MemberExpr) {
    member.visit_mut_children_with(self);
    if matches!(&member.prop, MemberProp::Ident(name) if self.syntax.writes.contains(&name.span)) {
      self.redirect(member, false);
    }
  }
}

/// The object whose accessors create own properties of the namespace object. See the module documentation.
fn create_exports(receiver: &Ident, Receiver { exports, names, .. }: &Receiver, object: &Expr) -> [Stmt; 2] {
  let [name, own, value] = ["name", "own", "value"].map(|name| Ident::new_private(name.into(), DUMMY_SP));
  let call = |method: &str, args| object.clone().make_member(method.into()).as_call(DUMMY_SP, args);
  let property = || receiver.clone().computed_member(name.clone());
  let declare = |id: &Ident, init: Option<Expr>| VarDecl {
    kind: VarDeclKind::Const,
    decls: vec![VarDeclarator {
      span: DUMMY_SP,
      name: id.clone().into(),
      init: init.map(Box::new),
      definite: false,
    }],
    ..Default::default()
  };
  let descriptor = call(
    "getOwnPropertyDescriptor",
    vec![receiver.clone().as_arg(), name.clone().as_arg()],
  );
  let is_assignable = own.clone().make_bin(
    BinaryOp::LogicalAnd,
    own
      .clone()
      .make_member("writable".into())
      .make_bin(BinaryOp::LogicalOr, own.clone().make_member("set".into())),
  );
  let define = define_property(
    receiver.clone().into(),
    name.clone(),
    value.clone().into(),
    object,
    DUMMY_SP,
  );
  let write = vec![
    declare(&own, Some(descriptor)).into(),
    Stmt::If(IfStmt {
      span: DUMMY_SP,
      test: Box::new(is_assignable),
      cons: Box::new(
        value
          .clone()
          .make_assign_to(AssignOp::Assign, property().into())
          .into_stmt(),
      ),
      alt: Some(Box::new(define.into_stmt())),
    }),
  ];
  let getter = ArrowExpr {
    body: Box::new(ArrowFunctionBody::Expr(Box::new(property().into()))),
    ..Default::default()
  };
  let setter = ArrowExpr {
    params: vec![value.into()],
    body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody {
      stmts: write,
      ..Default::default()
    })),
    ..Default::default()
  };
  let accessor = ObjectLit {
    span: DUMMY_SP,
    props: vec![key_value("get", getter.into()), key_value("set", setter.into())],
  };
  let define = call(
    "defineProperty",
    vec![exports.clone().as_arg(), name.clone().as_arg(), accessor.as_arg()],
  );
  let names = names.iter().map(|name| Some(Str::from(name.clone()).as_arg()));
  [
    declare(exports, Some(ObjectLit::default().into())).into(),
    Stmt::ForOf(ForOfStmt {
      left: ForHead::VarDecl(Box::new(declare(&name, None))),
      right: Box::new(Expr::Array(ArrayLit {
        span: DUMMY_SP,
        elems: names.collect(),
      })),
      body: Box::new(define.into_stmt()),
      ..Default::default()
    }),
  ]
}

fn key_value(name: &str, value: Expr) -> PropOrSpread {
  PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
    key: PropName::Ident(IdentName::new(name.into(), DUMMY_SP)),
    value: Box::new(value),
  })))
}

/// `Object.defineProperty(receiver, name, { value: value, enumerable: true, writable: true, configurable: true })`
pub(super) fn define_property(receiver: Expr, name: impl Into<Expr>, value: Expr, object: &Expr, span: Span) -> Expr {
  // A descriptor's "value" key must not give an anonymous member assignment a new inferred name.
  let value = if matches!(
    value.unwrap_parens(),
    Expr::Arrow(_) | Expr::Class(ClassExpr { ident: None, .. }) | Expr::Fn(FnExpr { ident: None, .. })
  ) {
    Expr::Seq(SeqExpr {
      span: value.span(),
      exprs: vec![Box::new(0.into()), Box::new(value)],
    })
  } else {
    value
  };
  let descriptor = ObjectLit {
    span: DUMMY_SP,
    props: vec![
      key_value("value", value),
      key_value("enumerable", true.into()),
      key_value("writable", true.into()),
      key_value("configurable", true.into()),
    ],
  };
  let define = object.clone().with_span(span).make_member("defineProperty".into());
  define.as_call(span, vec![receiver.as_arg(), name.into().as_arg(), descriptor.as_arg()])
}
