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

//! The keys of members that a tool such as esbuild or Terser can rename. The code around a decorated class uses the same
//! key again, so each use has to tell so, too.

use std::collections::HashSet;

use swc_common::comments::{Comment, CommentKind, Comments, SingleThreadedComments};
use swc_common::{BytePos, DUMMY_SP, Span, Spanned};
use swc_ecma_ast::*;

use crate::emit_comments::{is_key_annotation, is_string_annotation};

pub(super) struct KeyAnnotations {
  /// The positions of the keys with an annotation.
  annotated: HashSet<BytePos>,
  comments: SingleThreadedComments,
  /// The ones where the annotation is for a string.
  strings: HashSet<BytePos>,
}

impl KeyAnnotations {
  /// Takes the annotations of the source with the positions of the tokens after them.
  pub fn new(annotations: &[(&Comment, Option<BytePos>)], comments: &SingleThreadedComments) -> Self {
    let positions = |is_known: fn(&Comment) -> bool| {
      let annotations = annotations.iter().filter(|(comment, _)| is_known(comment));
      annotations.filter_map(|(_, position)| *position).collect()
    };
    Self {
      annotated: positions(is_key_annotation),
      comments: comments.clone(),
      strings: positions(is_string_annotation),
    }
  }

  /// A new position with an annotation.
  pub fn span(&self, annotation: &str) -> Span {
    let span = Span::dummy_with_cmt();
    let comment = Comment {
      kind: CommentKind::Block,
      span: DUMMY_SP,
      text: annotation.into(),
    };
    self.comments.add_leading(span.lo, comment);
    span
  }

  /// The position of a new string that is a key.
  pub fn string_span(&self) -> Span {
    self.span("@__KEY__")
  }

  /// Counts a key at a new position.
  pub fn add(&mut self, span: Span) {
    self.annotated.insert(span.lo);
  }

  pub fn is_annotated_string(&self, value: &Str) -> bool {
    self.strings.contains(&value.span.lo)
  }

  /// Whether a key has an annotation, which can also be before the brackets or before parentheses.
  pub fn has(&self, key: &PropName) -> bool {
    if self.annotated.contains(&key.span_lo()) {
      return true;
    }
    let PropName::Computed(key) = key else { return false };
    let mut expr = &key.expr;
    loop {
      if self.annotated.contains(&expr.span_lo()) {
        return true;
      }
      expr = match &**expr {
        Expr::Paren(e) => &e.expr,
        Expr::TsAs(e) => &e.expr,
        Expr::TsConstAssertion(e) => &e.expr,
        Expr::TsNonNull(e) => &e.expr,
        Expr::TsSatisfies(e) => &e.expr,
        _ => return false,
      };
    }
  }

  /// Whether a string with the name of a member has to tell that it is a key. A name with `_` at one of its ends has a
  /// meaning for people who let a tool rename such properties, and the tool does not need an annotation for them.
  pub fn applies_to(&self, key: &PropName) -> bool {
    let is_private = |name: &str| name.starts_with('_') || name.ends_with('_');
    self.has(key) || matches!(key, PropName::Ident(id) if is_private(&id.sym))
  }
}
