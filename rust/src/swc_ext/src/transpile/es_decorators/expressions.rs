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

use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_transforms_base::helper_expr;
use swc_ecma_utils::ExprFactory;
use swc_ecma_utils::number::ToJsString;

/// `id = value`
pub(super) fn assign(id: Ident, value: Expr) -> Expr {
  value.make_assign_to(AssignOp::Assign, id.into())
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

pub(super) fn this() -> Expr {
  ThisExpr { span: DUMMY_SP }.into()
}

/// The conversion of a key happens once, although the class and its decorators use it.
pub(super) fn to_property_key(expr: Expr) -> Expr {
  if matches!(expr.unwrap_parens(), Expr::Tpl(_)) {
    return expr;
  }
  helper_expr!(to_property_key).as_call(DUMMY_SP, vec![expr.as_arg()])
}

/// `{ [name]: value }[name]`, which names an anonymous class before its static blocks run.
pub(super) fn with_name(value: Expr, name: Expr) -> Expr {
  let prop = KeyValueProp {
    key: computed(DUMMY_SP, name.clone()),
    value: Box::new(value),
  };
  let object = ObjectLit {
    span: DUMMY_SP,
    props: vec![PropOrSpread::Prop(Box::new(Prop::KeyValue(prop)))],
  };
  object.computed_member(name).into()
}
