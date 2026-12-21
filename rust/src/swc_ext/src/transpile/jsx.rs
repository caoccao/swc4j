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

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::errors::HANDLER;
use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_visit::{VisitMut, VisitMutWith};

use super::jsx_precompile::attr_value_expr;

#[derive(Default)]
pub(super) struct JsxSyntax {
  pub automatic: bool,
  pub has_jsx: bool,
  pub precompile: bool,
  pub proto_attrs: HashSet<Span>,
}

impl VisitMut for JsxSyntax {
  fn visit_mut_jsx_fragment(&mut self, fragment: &mut JSXFragment) {
    self.has_jsx = true;
    fragment.visit_mut_children_with(self);
  }

  fn visit_mut_jsx_opening_element(&mut self, opening: &mut JSXOpeningElement) {
    self.has_jsx = true;
    // JSX permits hyphens in names, but a component reference must be a JavaScript expression.
    let check = |name: &Atom, span, root: bool| {
      if name.contains('-') || (root && name != "this" && (name.is_reserved() || name.is_reserved_in_strict_mode(true)))
      {
        HANDLER.with(|handler| {
          handler
            .struct_span_err(span, &format!("Invalid JSX component identifier '{name}'"))
            .emit()
        });
      }
    };
    match &opening.name {
      JSXElementName::Ident(id) if !id.sym.starts_with(|c: char| c.is_ascii_lowercase()) => {
        check(&id.sym, id.span, true)
      }
      JSXElementName::JSXMemberExpr(member) => {
        let mut member = member;
        loop {
          check(&member.prop.sym, member.prop.span, false);
          match &member.obj {
            JSXObject::Ident(id) => {
              check(&id.sym, id.span, true);
              break;
            }
            JSXObject::JSXMemberExpr(parent) => member = parent,
          }
        }
      }
      _ => {}
    }
    opening.visit_mut_children_with(self);
    let mut spread = false;
    let mut key_after_spread = false;
    let mut keys = 0;
    for item in &mut opening.attrs {
      match item {
        JSXAttrOrSpread::SpreadElement(s) => {
          spread = true;
          if !self.precompile
            && let Expr::Object(obj) = s.expr.unwrap_parens()
            && obj.props.iter().any(needs_object_spread)
          {
            // SWC flattens a literal directly into props, or passes the only spread straight to a classic factory. Keep the copy that invokes getters and binds methods to their home object.
            let span = obj.span;
            let source = std::mem::take(&mut s.expr);
            *s.expr = Expr::Object(ObjectLit {
              span,
              props: vec![PropOrSpread::Spread(SpreadElement {
                dot3_token: s.dot3_token,
                expr: source,
              })],
            });
          }
        }
        JSXAttrOrSpread::JSXAttr(attr) => {
          let JSXAttrName::Ident(id) = &attr.name else { continue };
          if id.sym == "__proto__" && !self.precompile {
            self.proto_attrs.insert(id.span);
          }
          if self.automatic && id.sym == "key" {
            if matches!(
              &attr.value,
              None
                | Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
                  expr: JSXExpr::JSXEmptyExpr(_),
                  ..
                }))
            ) {
              HANDLER.with(|handler| {
                handler
                  .struct_span_err(id.span, "The value of property 'key' should not be empty")
                  .emit()
              });
              // Avoid a second diagnostic from SWC for the same key.
              attr.value = Some(expression_value(true.into(), id.span));
            }
            key_after_spread |= spread;
            keys += 1;
          }
        }
      }
    }
    // A key after a spread stays in the props for createElement. Otherwise all explicit keys are evaluated together as the last argument.
    if keys > 1 && !key_after_spread {
      let mut exprs = Vec::with_capacity(keys);
      opening.attrs.retain_mut(|item| {
        if let JSXAttrOrSpread::JSXAttr(attr) = item
          && matches!(&attr.name, JSXAttrName::Ident(id) if id.sym == "key")
        {
          if let Some(value) = attr.value.as_ref().and_then(attr_value_expr) {
            exprs.push(Box::new(value));
          }
          keys -= 1;
          if keys > 0 {
            return false;
          }
          attr.value = Some(expression_value(
            Expr::Seq(SeqExpr {
              span: DUMMY_SP,
              exprs: std::mem::take(&mut exprs),
            }),
            attr.span,
          ));
        }
        true
      });
    }
  }
}

fn expression_value(expr: Expr, span: Span) -> JSXAttrValue {
  JSXAttrValue::JSXExprContainer(JSXExprContainer {
    span,
    expr: JSXExpr::Expr(Box::new(expr)),
  })
}

fn needs_object_spread(prop: &PropOrSpread) -> bool {
  let PropOrSpread::Prop(prop) = prop else { return false };
  match &**prop {
    Prop::Getter(_) | Prop::Setter(_) | Prop::Method(_) => true,
    Prop::KeyValue(pair) => match &pair.key {
      PropName::Ident(id) => id.sym == "__proto__",
      PropName::Str(s) => s.value == "__proto__",
      _ => false,
    },
    _ => false,
  }
}

/// Only keys originating from explicit JSX attributes are data properties. Keep JavaScript prototype initializers intact.
pub(super) struct ProtoAttributes(pub HashSet<Span>);

impl VisitMut for ProtoAttributes {
  fn visit_mut_prop_name(&mut self, name: &mut PropName) {
    if let PropName::Ident(id) = name
      && id.sym == "__proto__"
      && self.0.contains(&id.span)
    {
      *name = PropName::Computed(ComputedPropName {
        span: id.span,
        expr: Box::new(Str::from(id.sym.clone()).into()),
      });
    } else {
      name.visit_mut_children_with(self);
    }
  }
}
