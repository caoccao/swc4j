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

use std::cell::OnceCell;
use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::comments::{Comment, CommentKind, Comments, SingleThreadedComments};
use swc_common::errors::HANDLER;
use swc_common::{BytePos, DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::{Parser, StringInput, unstable::Token};
use swc_ecma_visit::{VisitMut, VisitMutWith};

use super::jsx_precompile::attr_value_expr;

// Use the same grammar as SWC's pragma parser, which panics on failure and accepts a valid prefix.
fn valid_factory(text: &str) -> bool {
  let input = StringInput::new(text, BytePos(1), BytePos(1 + text.len() as u32));
  let mut parser = Parser::new(Default::default(), input, None);
  parser.allow_module_syntax();
  parser.parse_expr().is_ok() && parser.input().cur() == Token::Eof && parser.take_errors().is_empty()
}

pub(super) fn validate_factories(
  module: &Module,
  comments: &SingleThreadedComments,
  runtime: &super::JsxRuntime,
) -> anyhow::Result<bool> {
  if let Some(classic) = runtime.classic() {
    for (name, value) in [
      ("factory", &classic.factory),
      ("fragmentFactory", &classic.fragment_factory),
    ] {
      anyhow::ensure!(
        valid_factory(value),
        "Invalid JSX {name} option. Expected a complete JavaScript expression."
      );
    }
  }
  // SWC reads program comments (e.g. after a shebang) and the first item with effective directives, even if it is later erased.
  let check = |span: Span| {
    comments.with_leading(span.lo, |group| {
      let mut found = false;
      for comment in group.iter().filter(|c| c.kind == CommentKind::Block) {
        for line in comment.text.lines() {
          let line = line.trim();
          let line = line.strip_prefix('*').unwrap_or(line).trim_start();
          if !line.starts_with("@jsx") {
            continue;
          }
          let mut words = line.split_whitespace();
          while let (Some(key), Some(value)) = (words.next(), words.next()) {
            match key {
              "@jsx" | "@jsxFrag" => {
                if !valid_factory(value) {
                  HANDLER.with(|handler| {
                    handler
                      .struct_span_err(comment.span, &format!("Invalid {key} factory expression '{value}'"))
                      .emit()
                  });
                  return None;
                }
                found |= value.starts_with(Ident::is_valid_start)
                  && value.chars().all(|c| c == '.' || Ident::is_valid_continue(c));
              }
              "@jsxImportSource" => found = true,
              "@jsxRuntime" if matches!(value, "classic" | "automatic") => found = true,
              _ => {}
            }
          }
        }
      }
      Some(found)
    })
  };
  if module.body.first().map(Spanned::span_lo) != Some(module.span.lo) && check(module.span).is_none() {
    return Ok(false);
  }
  for item in &module.body {
    match check(item.span()) {
      None => return Ok(false),
      Some(true) => break,
      Some(false) => {}
    }
  }
  Ok(true)
}

/// Classic factories are inserted with the top-level mark. Resolve the lowered tree in its original lexical scopes, including when parsing already performed scope analysis.
pub(super) struct ClearContexts;

impl VisitMut for ClearContexts {
  fn visit_mut_syntax_context(&mut self, ctxt: &mut SyntaxContext) {
    *ctxt = SyntaxContext::empty();
  }
}

pub(super) struct JsxSyntax<'a> {
  comments: &'a SingleThreadedComments,
  positions: OnceCell<Vec<BytePos>>,
  notices: Vec<Comment>,
  live_comments: Vec<BytePos>,
  root: Option<Span>,
  pub automatic: bool,
  pub development: bool,
  pub has_jsx: bool,
  pub precompile: bool,
  pub proto_attrs: HashSet<Span>,
}

impl<'a> JsxSyntax<'a> {
  fn attach_before(&mut self, start: BytePos, target: Span) {
    let count = self.notices.len();
    self.collect(start, target.lo);
    if self.notices.len() > count {
      super::comments::attach_leading(self.comments, target, self.notices.split_off(count));
    }
    if self.comments.has_leading(target.lo) {
      self.live_comments.push(target.lo);
    }
  }

  // JSX punctuation and folded template properties can have no surviving node. Group their notices on the outer call in source order without touching executable subexpressions.
  fn collect(&mut self, start: BytePos, end: BytePos) {
    if start.is_dummy() || start >= end {
      return;
    }
    let positions = self.positions.get_or_init(|| {
      let (leading, trailing) = self.comments.borrow_all();
      let mut positions = leading.keys().chain(trailing.keys()).copied().collect::<Vec<_>>();
      positions.sort_unstable();
      positions.dedup();
      positions
    });
    let i = positions.partition_point(|pos| *pos < start);
    for &pos in positions[i..].iter().take_while(|pos| **pos < end) {
      self.notices.extend(self.comments.take_leading(pos).unwrap_or_default());
      self
        .notices
        .extend(self.comments.take_trailing(pos).unwrap_or_default());
    }
  }

  fn finish(&mut self, span: Span, anchor: Span) {
    if self.root == Some(span) {
      self.root = None;
      // Preserve source order when a later delimiter notice would otherwise move ahead of a live property comment.
      if let Some(last) = self.notices.iter().map(|comment| comment.span.lo).max() {
        for &pos in &self.live_comments {
          if pos < last {
            self.notices.extend(self.comments.take_leading(pos).unwrap_or_default());
          }
        }
      }
      self.live_comments.clear();
      super::comments::attach_leading(self.comments, anchor, std::mem::take(&mut self.notices));
    }
  }

  fn move_comments(&mut self, opening: &JSXOpeningElement) {
    let folded = self.precompile
      && matches!(&opening.name, JSXElementName::Ident(id) if id.sym.starts_with(|c: char| c.is_ascii_lowercase()));
    let mut previous = opening.name.span_hi();
    for item in &opening.attrs {
      let end = match item {
        JSXAttrOrSpread::SpreadElement(spread) => spread.expr.span_lo(),
        JSXAttrOrSpread::JSXAttr(attr) => match &attr.value {
          Some(JSXAttrValue::JSXExprContainer(container)) => container.span.lo,
          Some(JSXAttrValue::JSXElement(element)) => element.span.lo,
          Some(JSXAttrValue::JSXFragment(fragment)) => fragment.span.lo,
          _ => attr.span.hi,
        },
      };
      // Leave a surviving property name's leading comments in place. The automatic runtime can extract a key, and the precompiler can fold an intrinsic tag into a string.
      if let JSXAttrOrSpread::JSXAttr(attr) = item
        && !folded
        && !(self.automatic && matches!(&attr.name, JSXAttrName::Ident(id) if id.sym == "key"))
      {
        self.attach_before(previous, attr.name.span());
        self.collect(attr.name.span_hi(), end);
      } else {
        self.collect(previous, end);
      }
      previous = item.span_hi();
    }
    self.collect(previous, opening.span.hi);
  }

  pub fn new(comments: &'a SingleThreadedComments) -> Self {
    Self {
      comments,
      positions: OnceCell::new(),
      notices: vec![],
      live_comments: vec![],
      root: None,
      automatic: false,
      development: false,
      has_jsx: false,
      precompile: false,
      proto_attrs: Default::default(),
    }
  }
}

impl VisitMut for JsxSyntax<'_> {
  fn visit_mut_jsx_element(&mut self, element: &mut JSXElement) {
    self.root.get_or_insert(element.span);
    element.visit_mut_children_with(self);
    self.finish(element.span, element.span);
  }

  fn visit_mut_jsx_expr_container(&mut self, container: &mut JSXExprContainer) {
    if self.root.is_some() {
      if let JSXExpr::Expr(expr) = &container.expr {
        if self.precompile && expr.is_lit() {
          self.collect(container.span.lo, expr.span_lo());
        } else {
          self.attach_before(container.span.lo, expr.span());
        }
        self.collect(expr.span_hi(), container.span.hi);
      } else {
        self.collect(container.span.lo, container.span.hi);
      }
    }
    container.visit_mut_children_with(self);
  }

  fn visit_mut_jsx_fragment(&mut self, fragment: &mut JSXFragment) {
    self.has_jsx = true;
    self.root.get_or_insert(fragment.span);
    fragment.visit_mut_children_with(self);
    let mut anchor = fragment.span;
    if self.precompile && self.root == Some(fragment.span) && !self.notices.is_empty() {
      // A precompiled root with one element collapses to that element, including through nested fragments.
      let mut children = fragment.children.as_slice();
      while let [JSXElementChild::JSXFragment(child)] = children {
        anchor = child.span;
        children = &child.children;
      }
      if let [JSXElementChild::JSXElement(child)] = children {
        anchor = child.span;
      }
    }
    self.finish(fragment.span, anchor);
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
    self.move_comments(opening);
    opening.visit_mut_children_with(self);
    if self.development && !self.precompile {
      // The development transform injects both attributes and panics if it encounters either twice.
      opening.attrs.retain(|item| {
        if let JSXAttrOrSpread::JSXAttr(attr) = item
          && let JSXAttrName::Ident(id) = &attr.name
          && matches!(id.sym.as_str(), "__self" | "__source")
        {
          HANDLER.with(|handler| {
            handler
              .struct_span_err(
                id.span,
                &format!("JSX development runtime already supplies '{}'", id.sym),
              )
              .emit()
          });
          return false;
        }
        true
      });
    }
    let single_classic_spread = !self.automatic && opening.attrs.len() == 1;
    let mut spread = false;
    let mut key_after_spread = false;
    let mut keys = 0;
    for item in &mut opening.attrs {
      match item {
        JSXAttrOrSpread::SpreadElement(s) => {
          spread = true;
          let copy = match s.expr.unwrap_parens() {
            Expr::Object(obj) => obj.props.iter().any(needs_object_spread),
            _ => single_classic_spread,
          };
          if !self.precompile && copy {
            // Copy own values before children are evaluated, even when SWC would pass the sole spread directly to a classic factory.
            let span = s.expr.span();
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
            // A direct JSX value would otherwise be extracted as a raw tag after the React pass visits the props.
            attr.value = match attr.value.take() {
              Some(JSXAttrValue::JSXElement(element)) => {
                let span = element.span;
                Some(expression_value(Expr::JSXElement(element), span))
              }
              Some(JSXAttrValue::JSXFragment(fragment)) => {
                let span = fragment.span;
                Some(expression_value(Expr::JSXFragment(fragment), span))
              }
              other => other,
            };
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
