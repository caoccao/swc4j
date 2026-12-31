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

use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_utils::number::ToJsString;

use super::helpers::Helper;
use super::scan::{anonymous_class, anonymous_class_mut, has_static_name};
use super::transform::Classes;

/// `id = value`
pub(super) fn assign(id: Ident, value: Expr) -> Expr {
  value.make_assign_to(AssignOp::Assign, id.into())
}

/// The value for a variable of the transform, whose name an anonymous class must not get.
pub(super) fn without_name(class: Expr) -> Expr {
  if gets_name(&class) {
    sequence([0.into()], class)
  } else {
    class
  }
}

pub(super) fn call(callee: impl Into<Expr>, args: impl IntoIterator<Item = Expr>) -> Expr {
  let args = args.into_iter().map(|arg| ExprOrSpread::from(Box::new(arg))).collect();
  callee.into().as_call(DUMMY_SP, args)
}

pub(super) fn computed(span: Span, expr: Expr) -> PropName {
  PropName::Computed(ComputedPropName {
    span,
    expr: Box::new(expr),
  })
}

/// A declaration of one statement.
pub(super) fn declare(kind: VarDeclKind, variables: impl IntoIterator<Item = (Ident, Option<Expr>)>) -> Stmt {
  let decls = variables.into_iter().map(|(id, init)| VarDeclarator {
    span: DUMMY_SP,
    name: id.into(),
    init: init.map(Box::new),
    definite: false,
  });
  VarDecl {
    kind,
    decls: decls.collect(),
    ..Default::default()
  }
  .into()
}

/// Whether an assignment to a variable gives an anonymous function or class the name of the variable.
pub(super) fn names_value(op: AssignOp) -> bool {
  matches!(
    op,
    AssignOp::Assign | AssignOp::AndAssign | AssignOp::NullishAssign | AssignOp::OrAssign
  )
}

/// Whether a value gets the name of its variable or property.
pub(super) fn gets_name(value: &Expr) -> bool {
  match value.unwrap_parens() {
    Expr::Arrow(_) => true,
    Expr::Class(class) => class.ident.is_none(),
    Expr::Fn(function) => function.ident.is_none(),
    _ => false,
  }
}

/// The text of a key whose evaluation does nothing.
pub(super) fn literal_key(key: &PropName) -> Option<Str> {
  let text = |text: &str| Some(Str::from(text));
  let plain = |value: &Str| {
    Some(Str {
      span: DUMMY_SP,
      value: value.value.clone(),
      raw: None,
    })
  };
  match key {
    PropName::BigInt(value) => text(&value.value.to_string()),
    PropName::Computed(ComputedPropName { expr, .. }) => match expr.unwrap_parens() {
      Expr::Lit(Lit::Num(value)) => text(&value.value.to_js_string()),
      Expr::Lit(Lit::Str(value)) => plain(value),
      _ => None,
    },
    PropName::Ident(id) => text(&id.sym),
    PropName::Num(value) => text(&value.value.to_js_string()),
    PropName::Str(value) => plain(value),
  }
}

/// `(first, second, value)`
pub(super) fn sequence(exprs: impl IntoIterator<Item = Expr>, value: Expr) -> Expr {
  let mut all: Vec<Box<Expr>> = vec![];
  for expr in exprs.into_iter().chain([value]) {
    match expr {
      Expr::Seq(seq) => all.extend(seq.exprs),
      expr => all.push(Box::new(expr)),
    }
  }
  if all.len() == 1 {
    return *all.remove(0);
  }
  SeqExpr {
    span: DUMMY_SP,
    exprs: all,
  }
  .into()
}

pub(super) fn static_block(stmts: Vec<Stmt>) -> ClassMember {
  StaticBlock {
    span: DUMMY_SP,
    body: BlockStmt {
      stmts,
      ..Default::default()
    },
  }
  .into()
}

pub(super) fn this() -> Expr {
  ThisExpr { span: DUMMY_SP }.into()
}

/// The name of a class or a function, or the key of a member.
#[derive(Clone)]
pub(super) struct Name {
  /// Whether an annotation tells that a tool can rename the property with this name.
  is_annotated: bool,
  /// A string, or the variable of a computed key.
  pub value: Expr,
}

impl Name {
  pub fn new(value: impl Into<Expr>, is_annotated: bool) -> Self {
    let value = value.into();
    Self { is_annotated, value }
  }

  /// Another use of the name, which has to stay the same as the one of the property.
  pub fn arg(&self, classes: &Classes) -> Expr {
    let mut arg = self.value.clone();
    if let Expr::Lit(Lit::Str(name)) = &mut arg
      && self.is_annotated
    {
      name.span = classes.annotations.string_span();
    }
    arg
  }

  /// Whether a property with this name in an object literal needs a computed key.
  pub fn needs_computed_key(&self) -> bool {
    !matches!(&self.value, Expr::Lit(Lit::Str(name)) if name.value != "__proto__")
  }
}

impl Classes {
  /// `{ "name": value }["name"]`, which names an anonymous function or class. Engines disagree about the names of
  /// classes with a computed key, so such a class names itself.
  pub fn with_name(&mut self, mut value: Expr, name: &Name) -> Expr {
    if name.needs_computed_key()
      && let Some(class) = anonymous_class_mut(&mut value)
    {
      if !has_static_name(class) {
        let set_name = call(self.helper(Helper::SetName), [this(), name.arg(self)]);
        class.body.insert(0, static_block(vec![set_name.into_stmt()]));
      }
      return value;
    }
    if anonymous_class(&value).is_some_and(has_static_name) {
      return value;
    }
    let key = match name.arg(self) {
      Expr::Lit(Lit::Str(text)) if !name.needs_computed_key() => PropName::Str(text),
      name => computed(DUMMY_SP, name),
    };
    let prop = KeyValueProp {
      key,
      value: Box::new(value),
    };
    let object = ObjectLit {
      span: DUMMY_SP,
      props: vec![PropOrSpread::Prop(Box::new(Prop::KeyValue(prop)))],
    };
    object.computed_member(name.arg(self)).into()
  }
}
