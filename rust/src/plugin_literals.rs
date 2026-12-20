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

//! Reconcile literal values on the way back from a Java plugin. The parser
//! supplies both a value and a source spelling. An unchanged spelling is
//! stale only if the plugin changed the value of the same source node.

use std::collections::HashMap;
use std::fmt::Write;

use swc_ext::swc::ast::{JSXText, Number, Str, TplElement};
use swc_ext::swc::atoms::Wtf8Atom;
use swc_ext::swc::common::Span;
use swc_ext::swc::visit::{Visit, VisitMut, VisitMutWith, VisitWith};

enum Original {
  Jsx(JSXText),
  Number(Number),
  String(Str),
  Template(TplElement),
}

#[derive(Default)]
pub(crate) struct PluginLiterals(HashMap<Span, Original>);

/// Match by original span so that moving or deleting a node does not
/// affect its neighbors. New nodes keep the spelling supplied by the plugin.
pub(crate) fn reconcile<T>(original: &T, mut edited: T) -> T
where
  T: VisitWith<PluginLiterals> + VisitMutWith<PluginLiterals>,
{
  let mut literals = PluginLiterals::default();
  original.visit_with(&mut literals);
  if !literals.0.is_empty() {
    edited.visit_mut_with(&mut literals);
  }
  edited
}

impl Visit for PluginLiterals {
  fn visit_jsx_text(&mut self, node: &JSXText) {
    self.0.insert(node.span, Original::Jsx(node.clone()));
  }

  fn visit_number(&mut self, node: &Number) {
    self.0.insert(node.span, Original::Number(node.clone()));
  }

  fn visit_str(&mut self, node: &Str) {
    self.0.insert(node.span, Original::String(node.clone()));
  }

  fn visit_tpl_element(&mut self, node: &TplElement) {
    self.0.insert(node.span, Original::Template(node.clone()));
  }
}

impl VisitMut for PluginLiterals {
  fn visit_mut_jsx_text(&mut self, node: &mut JSXText) {
    if let Some(Original::Jsx(old)) = self.0.get(&node.span)
      && node.raw == old.raw
      && node.value != old.value
    {
      node.raw = jsx_text(&node.value).into();
    }
  }

  fn visit_mut_number(&mut self, node: &mut Number) {
    if let Some(Original::Number(old)) = self.0.get(&node.span)
      && node.raw == old.raw
      && node.value.to_bits() != old.value.to_bits()
    {
      node.raw = None;
    }
  }

  fn visit_mut_str(&mut self, node: &mut Str) {
    if let Some(Original::String(old)) = self.0.get(&node.span)
      && node.raw == old.raw
      && node.value != old.value
    {
      node.raw = None;
    }
  }

  fn visit_mut_tpl_element(&mut self, node: &mut TplElement) {
    if let Some(Original::Template(old)) = self.0.get(&node.span)
      && node.raw == old.raw
      && node.cooked != old.cooked
      && let Some(cooked) = &node.cooked
    {
      node.raw = template_text(cooked).into();
    }
  }
}

// JSX text and template quasis require raw text even when the plugin
// supplies only the decoded value. Both can contain lone UTF-16 units.
fn jsx_text(value: &Wtf8Atom) -> String {
  let mut raw = String::new();
  for point in value.code_points() {
    match point.to_char() {
      Some('&') => raw.push_str("&amp;"),
      Some('<') => raw.push_str("&lt;"),
      Some('>') => raw.push_str("&gt;"),
      Some('{' | '}' | '\\') | None => write!(raw, "&#{};", point.to_u32()).unwrap(),
      Some(c) => raw.push(c),
    }
  }
  raw
}

fn template_text(value: &Wtf8Atom) -> String {
  let mut raw = String::new();
  let mut points = value.code_points().peekable();
  while let Some(point) = points.next() {
    match point.to_char() {
      Some(c @ ('\\' | '`')) => {
        raw.push('\\');
        raw.push(c);
      }
      Some('$') if points.peek().is_some_and(|p| p.to_char() == Some('{')) => raw.push_str("\\$"),
      Some('\r') => raw.push_str("\\r"),
      Some(c) => raw.push(c),
      None => write!(raw, "\\u{:04x}", point.to_u32()).unwrap(),
    }
  }
  raw
}
