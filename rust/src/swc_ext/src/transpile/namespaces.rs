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
//! const _exports = {}, names = ["x"];
//! for (let i = 0; i < names.length; i++) {
//!   const name = names[i];
//!   Object.defineProperty(_exports, name, {
//!     __proto__: null,
//!     get: () => A[name],
//!     set: (value) => {
//!       const own = Object.getOwnPropertyDescriptor(A, name);
//!       if (own) A[name] = value;
//!       else Object.defineProperty(A, name, {
//!         __proto__: null, value: value, enumerable: true, writable: true, configurable: true
//!       });
//!     }
//!   });
//! }
//! _exports.x = 42;
//! ```
//!
//! An existing property receives an ordinary assignment, so that it can be
//! read-only. Only the ones that each function has, e.g. `name`, are
//! replaced, unless the program changed them before. The code does not use
//! the iterator of arrays or inherited fields of the descriptors, which a
//! program can change.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::transpiler::TypeScriptSyntax;
use crate::symbols::NamespaceProperties;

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
  /// Whether the generated code compares the name of a function.
  pub has_names: bool,
}

impl<'a> NamespaceExports<'a> {
  pub fn new(syntax: &'a TypeScriptSyntax, object: &'a Expr, exports: Atom) -> Self {
    Self {
      syntax,
      object,
      exports,
      receivers: vec![],
      has_names: false,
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
      let own = own_descriptor(self.object, *member.obj.clone(), Str::from(name.sym.clone()), span);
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
        // An existing property can be read-only or have a setter.
        *bin.right = CondExpr {
          span,
          test: Box::new(own.clone()),
          cons: bin.right.take(),
          alt: Box::new(define.make_member(name.clone()).into()),
        }
        .into();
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
        self.has_names |= receiver.names.iter().any(|name| name == "name");
        let index = directives.min(body.stmts.len());
        let stmts = create_exports(&object, &receiver, self.object, &self.syntax.properties);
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
fn create_exports(
  receiver: &Ident,
  Receiver {
    block, exports, names, ..
  }: &Receiver,
  object: &Expr,
  properties: &NamespaceProperties,
) -> [Stmt; 2] {
  let [name, list, index, own, value] =
    ["name", "names", "i", "own", "value"].map(|name| Ident::new_private(name.into(), DUMMY_SP));
  let call = |method: &str, args| object.clone().make_member(method.into()).as_call(DUMMY_SP, args);
  let property = || receiver.clone().computed_member(name.clone());
  let declarator = |id: &Ident, init: Expr| VarDeclarator {
    span: DUMMY_SP,
    name: id.clone().into(),
    init: Some(Box::new(init)),
    definite: false,
  };
  let declare = |kind, decls| VarDecl {
    kind,
    decls,
    ..Default::default()
  };
  let descriptor = own_descriptor(object, receiver.clone().into(), name.clone(), DUMMY_SP);
  // An export replaces the name and the length that each function has.
  let mut is_assignable: Expr = own.clone().into();
  for built_in in names {
    let Some(value) = properties.replaced_built_in(*block, built_in) else {
      continue;
    };
    let is_changed = name
      .clone()
      .make_bin(BinaryOp::NotEqEq, Str::from(built_in.clone()))
      .make_bin(BinaryOp::LogicalOr, is_not_built_in(object, &own, value.into()));
    is_assignable = is_assignable.make_bin(BinaryOp::LogicalAnd, is_changed);
  }
  let define = define_property(
    receiver.clone().into(),
    name.clone(),
    value.clone().into(),
    object,
    DUMMY_SP,
  );
  let write = vec![
    declare(VarDeclKind::Const, vec![declarator(&own, descriptor)]).into(),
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
  let accessor = descriptor_object(vec![key_value("get", getter.into()), key_value("set", setter.into())]);
  let define = call(
    "defineProperty",
    vec![exports.clone().as_arg(), name.clone().as_arg(), accessor.as_arg()],
  );
  let elems = names.iter().map(|name| Some(Str::from(name.clone()).as_arg()));
  let elems = ArrayLit {
    span: DUMMY_SP,
    elems: elems.collect(),
  };
  let declarators = vec![
    declarator(exports, ObjectLit::default().into()),
    declarator(&list, elems.into()),
  ];
  let next = UpdateExpr {
    span: DUMMY_SP,
    op: UpdateOp::PlusPlus,
    prefix: false,
    arg: Box::new(index.clone().into()),
  };
  let current = declarator(&name, list.clone().computed_member(index.clone()).into());
  [
    declare(VarDeclKind::Const, declarators).into(),
    Stmt::For(ForStmt {
      span: DUMMY_SP,
      init: Some(VarDeclOrExpr::VarDecl(Box::new(declare(
        VarDeclKind::Let,
        vec![declarator(&index, 0.into())],
      )))),
      test: Some(Box::new(
        index.make_bin(BinaryOp::Lt, list.make_member("length".into())),
      )),
      update: Some(Box::new(next.into())),
      body: Box::new(Stmt::Block(BlockStmt {
        stmts: vec![declare(VarDeclKind::Const, vec![current]).into(), define.into_stmt()],
        ..Default::default()
      })),
    }),
  ]
}

/// `Object.getOwnPropertyDescriptor(receiver, name)`
pub(super) fn own_descriptor(object: &Expr, receiver: Expr, name: impl Into<Expr>, span: Span) -> Expr {
  let method = object
    .clone()
    .with_span(span)
    .make_member("getOwnPropertyDescriptor".into());
  method.as_call(span, vec![receiver.as_arg(), name.into().as_arg()])
}

/// Whether a descriptor differs from the one that a function has for `name` or `length` at first, which has this value
/// and is neither writable nor enumerable. The prototype of the descriptor could add a field that it does not have.
pub(super) fn is_not_built_in(object: &Expr, own: &Ident, value: Expr) -> Expr {
  let flag = |name: &str| own.clone().make_member(name.into());
  let null = Lit::Null(Null { span: DUMMY_SP });
  object
    .clone()
    .make_member("setPrototypeOf".into())
    .as_call(DUMMY_SP, vec![own.clone().as_arg(), null.as_arg()])
    .make_member("value".into())
    .make_bin(BinaryOp::NotEqEq, value)
    .make_bin(BinaryOp::LogicalOr, flag("writable"))
    .make_bin(BinaryOp::LogicalOr, flag("enumerable"))
}

/// Compares with the final names of the functions and classes. SWC can rename them after the code for them exists, which
/// also changes their properties `name`.
#[derive(Default)]
pub(super) struct BuiltInNames(HashMap<Span, Atom>);

impl BuiltInNames {
  /// Find the names in the final program. The generated strings have the positions of the declarations.
  pub fn update(program: &mut Program) {
    let mut names = Self::default();
    program.visit_with(&mut names);
    program.visit_mut_with(&mut names);
  }
}

impl Visit for BuiltInNames {
  noop_visit_type!();

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.0.insert(class.ident.span, class.ident.sym.clone());
    class.visit_children_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    self.0.extend(class.ident.iter().map(|id| (id.span, id.sym.clone())));
    class.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    self.0.insert(function.ident.span, function.ident.sym.clone());
    function.visit_children_with(self);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    self.0.extend(function.ident.iter().map(|id| (id.span, id.sym.clone())));
    function.visit_children_with(self);
  }
}

impl VisitMut for BuiltInNames {
  noop_visit_mut_type!();

  fn visit_mut_str(&mut self, value: &mut Str) {
    if let Some(name) = self.0.get(&value.span)
      && !value.span.is_dummy()
    {
      *value = Str::from(name.clone());
    }
  }
}

/// A property descriptor that ignores the fields of `Object.prototype`.
pub(super) fn descriptor_object(props: Vec<PropOrSpread>) -> ObjectLit {
  let prototype = key_value("__proto__", Lit::Null(Null { span: DUMMY_SP }).into());
  ObjectLit {
    span: DUMMY_SP,
    props: std::iter::once(prototype).chain(props).collect(),
  }
}

pub(super) fn key_value(name: &str, value: Expr) -> PropOrSpread {
  PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
    key: PropName::Ident(IdentName::new(name.into(), DUMMY_SP)),
    value: Box::new(value),
  })))
}

/// `Object.defineProperty(receiver, name, { __proto__: null, value: value, enumerable: true, writable: true, configurable: true })`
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
  let descriptor = descriptor_object(vec![
    key_value("value", value),
    key_value("enumerable", true.into()),
    key_value("writable", true.into()),
    key_value("configurable", true.into()),
  ]);
  let define = object.clone().with_span(span).make_member("defineProperty".into());
  define.as_call(span, vec![receiver.as_arg(), name.into().as_arg(), descriptor.as_arg()])
}
