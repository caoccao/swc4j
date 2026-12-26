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

use std::fmt::Write;

use swc_common::util::take::Take;
use swc_common::{Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::number::ToJsString;
use swc_ecma_visit::{VisitMut, VisitMutWith};

/// Prepare an emission tree without changing the AST returned to Java.
/// JSX strings and signed numbers have different grammars from JS literals.
pub(crate) fn prepare_for_emit(
  program: &mut Program,
  minify: bool,
  ascii_only: bool,
  target: EsVersion,
) -> Result<(), (Span, &'static str)> {
  let mut literals = EmitLiterals {
    error: None,
    minify,
    ascii_only,
    target,
  };
  program.visit_mut_with(&mut literals);
  literals.error.map_or(Ok(()), Err)
}

/// Whether SWC prints a base class without the parentheses that it needs.
pub(crate) fn is_bare_base(base: &Expr) -> bool {
  matches!(base, Expr::Arrow(_) | Expr::Update(_))
}

/// `class A extends (() => {}) {}` always fails at runtime, but the code around it can still run.
pub(crate) struct BaseClassParens;

impl VisitMut for BaseClassParens {
  fn visit_mut_class(&mut self, class: &mut Class) {
    class.visit_mut_children_with(self);
    if let Some(base) = &mut class.super_class
      && is_bare_base(base)
    {
      let expr = base.take();
      **base = ParenExpr {
        span: expr.span(),
        expr,
      }
      .into();
    }
  }
}

struct EmitLiterals {
  error: Option<(Span, &'static str)>,
  minify: bool,
  ascii_only: bool,
  target: EsVersion,
}

fn non_ascii_attr(name: &JSXAttrName) -> bool {
  match name {
    JSXAttrName::Ident(id) => !id.sym.is_ascii(),
    JSXAttrName::JSXNamespacedName(n) => !n.ns.sym.is_ascii() || !n.name.sym.is_ascii(),
  }
}

fn property_string(number: &Number) -> Str {
  Str {
    span: number.span,
    value: number.value.to_js_string().into(),
    raw: None,
  }
}

impl VisitMut for EmitLiterals {
  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if let Expr::Lit(Lit::Num(number)) = expr
      && number.value.is_sign_negative()
      && !number.value.is_nan()
    {
      // A plugin can supply a signed double, including -0. Parentheses
      // keep the unary expression legal on the left of ** and in members.
      let mut magnitude = number.clone();
      let span = magnitude.span;
      magnitude.value = -magnitude.value;
      magnitude.raw = magnitude.raw.and_then(|raw| raw.strip_prefix('-').map(Into::into));
      if magnitude.value.is_infinite() && magnitude.raw.is_none() {
        magnitude.raw = Some("1e999".into());
      }
      *expr = Expr::Paren(ParenExpr {
        span,
        expr: Box::new(Expr::Unary(UnaryExpr {
          span,
          op: UnaryOp::Minus,
          arg: magnitude.into(),
        })),
      });
    } else {
      expr.visit_mut_children_with(self);
    }
  }

  fn visit_mut_expr_stmt(&mut self, stmt: &mut ExprStmt) {
    // A standalone number has no enclosing operator. Preserve its spelling,
    // including the minifier's compact forms for non-finite values.
    stmt.expr.visit_mut_children_with(self);
  }

  fn visit_mut_jsx_attr_or_spread(&mut self, item: &mut JSXAttrOrSpread) {
    if self.ascii_only
      && let JSXAttrOrSpread::JSXAttr(attr) = item
      && non_ascii_attr(&attr.name)
    {
      let name = match &attr.name {
        JSXAttrName::Ident(id) => id.sym.clone(),
        JSXAttrName::JSXNamespacedName(n) => format!("{}:{}", n.ns.sym, n.name.sym).into(),
      };
      // JSX names cannot contain escapes. A single-property spread keeps the value in its original evaluation order.
      let value: Expr = match attr.value.take() {
        None => true.into(),
        Some(JSXAttrValue::Str(mut s)) => {
          s.raw = None;
          s.into()
        }
        Some(JSXAttrValue::JSXExprContainer(container)) => match container.expr {
          JSXExpr::Expr(expr) => *expr,
          JSXExpr::JSXEmptyExpr(_) => true.into(),
        },
        Some(JSXAttrValue::JSXElement(element)) => Expr::JSXElement(element),
        Some(JSXAttrValue::JSXFragment(fragment)) => Expr::JSXFragment(fragment),
      };
      // A property initializer accepts an assignment expression, so a sequence needs explicit grouping.
      let value = match value {
        Expr::Seq(seq) => Expr::Paren(ParenExpr {
          span: seq.span,
          expr: Box::new(Expr::Seq(seq)),
        }),
        other => other,
      };
      *item = JSXAttrOrSpread::SpreadElement(SpreadElement {
        dot3_token: attr.span,
        expr: Box::new(Expr::Object(ObjectLit {
          span: attr.span,
          props: vec![PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
            key: PropName::Str(Str {
              span: attr.span,
              value: name.into(),
              raw: None,
            }),
            value: Box::new(value),
          })))],
        })),
      });
    }
    item.visit_mut_children_with(self);
  }

  fn visit_mut_jsx_attr_value(&mut self, value: &mut JSXAttrValue) {
    let JSXAttrValue::Str(string) = value else {
      return value.visit_mut_children_with(self);
    };
    // Preserve an original quoted spelling when the emitter will use it.
    if !self.minify
      && let Some(raw) = &string.raw
      && (!self.ascii_only || raw.is_ascii())
      && (self.target >= EsVersion::Es2015 || !raw.contains("\\u{"))
    {
      return;
    }
    // A JS backslash escape is literal text in a JSX attribute. Give the
    // string printer an entity spelling it can quote without JS escapes.
    let mut encoded = String::new();
    for point in string.value.code_points() {
      match point.to_char() {
        Some(c @ ' '..='~') if !matches!(c, '&' | '"' | '\'' | '\\') => encoded.push(c),
        _ => write!(encoded, "&#{};", point.to_u32()).unwrap(),
      }
    }
    string.value = encoded.into();
    string.raw = None;
  }

  fn visit_mut_jsx_element_name(&mut self, name: &mut JSXElementName) {
    if !self.ascii_only {
      return;
    }
    let ascii = match name {
      JSXElementName::Ident(id) => id.sym.is_ascii(),
      JSXElementName::JSXNamespacedName(n) => n.ns.sym.is_ascii() && n.name.sym.is_ascii(),
      JSXElementName::JSXMemberExpr(member) => {
        let mut part = &*member;
        loop {
          if !part.prop.sym.is_ascii() {
            break false;
          }
          match &part.obj {
            JSXObject::Ident(id) => break id.sym.is_ascii(),
            JSXObject::JSXMemberExpr(parent) => part = parent,
          }
        }
      }
    };
    if !ascii {
      self.error.get_or_insert((
        name.span(),
        "Cannot emit a non-ASCII JSX tag name with asciiOnly enabled",
      ));
    }
  }

  fn visit_mut_jsx_opening_element(&mut self, opening: &mut JSXOpeningElement) {
    // A new spread before a key selects createElement and moves key evaluation ahead of subsequent props and children.
    let is_key = |item: &JSXAttrOrSpread| matches!(item, JSXAttrOrSpread::JSXAttr(JSXAttr {name: JSXAttrName::Ident(id), ..}) if id.sym == "key");
    if self.ascii_only
      && let Some(key) = opening.attrs.iter().rposition(is_key)
    {
      let before = &opening.attrs[..key];
      if !before.iter().any(|a| matches!(a, JSXAttrOrSpread::SpreadElement(_)))
        && let Some(attr) = before
          .iter()
          .filter_map(|a| match a {
            JSXAttrOrSpread::JSXAttr(attr) => Some(attr),
            _ => None,
          })
          .find(|a| non_ascii_attr(&a.name))
      {
        self.error.get_or_insert((
          attr.name.span(),
          "Cannot emit a non-ASCII JSX attribute before key without changing evaluation order with asciiOnly enabled",
        ));
      }
    }
    opening.visit_mut_children_with(self);
  }

  fn visit_mut_jsx_text(&mut self, text: &mut JSXText) {
    if self.ascii_only && !text.raw.is_ascii() {
      let mut encoded = String::new();
      for c in text.raw.chars() {
        if c.is_ascii() {
          encoded.push(c);
        } else {
          write!(encoded, "&#{};", c as u32).unwrap();
        }
      }
      text.raw = encoded.into();
    }
  }

  fn visit_mut_prop_name(&mut self, key: &mut PropName) {
    if let PropName::Num(number) = key
      && (number.value.is_sign_negative() || !number.value.is_finite())
    {
      // JS property keys use ToString, including "0" for negative zero.
      *key = PropName::Str(property_string(number));
    } else {
      key.visit_mut_children_with(self);
    }
  }

  fn visit_mut_ts_lit(&mut self, lit: &mut TsLit) {
    if let TsLit::Number(number) = lit {
      if number.value.is_nan() {
        self.error.get_or_insert((
          number.span,
          "A plugin cannot use NaN as a TypeScript numeric literal type",
        ));
      } else if number.value.is_infinite() && number.raw.is_none() {
        number.raw = Some(
          if number.value.is_sign_negative() {
            "-1e999"
          } else {
            "1e999"
          }
          .into(),
        );
      }
    } else {
      lit.visit_mut_children_with(self);
    }
  }

  fn visit_mut_ts_type_element(&mut self, element: &mut TsTypeElement) {
    let key = match element {
      TsTypeElement::TsPropertySignature(s) if !s.computed => Some(&mut s.key),
      TsTypeElement::TsMethodSignature(s) if !s.computed => Some(&mut s.key),
      TsTypeElement::TsGetterSignature(s) if !s.computed => Some(&mut s.key),
      TsTypeElement::TsSetterSignature(s) if !s.computed => Some(&mut s.key),
      _ => None,
    };
    if let Some(key) = key
      && let Expr::Lit(Lit::Num(number)) = &**key
      && (number.value.is_sign_negative() || !number.value.is_finite())
    {
      **key = property_string(number).into();
    }
    element.visit_mut_children_with(self);
  }
}
