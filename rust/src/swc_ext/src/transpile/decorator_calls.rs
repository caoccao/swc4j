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

//! Keeps the positions of annotated calls and functions in legacy decorators.
//!
//! The transform of SWC drops the positions of the arguments of a decorator.
//! An annotation such as `/*#__PURE__*/` before a call could then not find it
//! again. A mark on the call survives the transform and identifies it.

use std::collections::{HashMap, HashSet};

use swc_common::{BytePos, Mark, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_visit::{VisitMut, VisitMutWith};

pub(super) struct DecoratorCalls {
  /// The positions after the annotations.
  annotated: HashSet<BytePos>,
  spans: HashMap<SyntaxContext, Span>,
}

impl DecoratorCalls {
  pub fn new(annotated: HashSet<BytePos>) -> Self {
    Self {
      annotated,
      spans: HashMap::new(),
    }
  }

  pub fn mark(&mut self, module: &mut Module) {
    if !self.annotated.is_empty() {
      module.visit_mut_with(&mut MarkCalls {
        calls: self,
        in_decorator: false,
      });
    }
  }

  pub fn restore(&self, program: &mut Program) {
    if !self.spans.is_empty() {
      program.visit_mut_with(&mut RestoreSpans(&self.spans));
    }
  }
}

struct MarkCalls<'a> {
  calls: &'a mut DecoratorCalls,
  in_decorator: bool,
}

impl MarkCalls<'_> {
  fn mark(&mut self, span: Span, ctxt: &mut SyntaxContext) {
    if self.in_decorator && self.calls.annotated.contains(&span.lo) {
      *ctxt = ctxt.apply_mark(Mark::new());
      self.calls.spans.insert(*ctxt, span);
    }
  }
}

impl VisitMut for MarkCalls<'_> {
  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    self.mark(arrow.span, &mut arrow.ctxt);
    arrow.visit_mut_children_with(self);
  }

  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    self.mark(call.span, &mut call.ctxt);
    call.visit_mut_children_with(self);
  }

  fn visit_mut_decorator(&mut self, decorator: &mut Decorator) {
    let parent = std::mem::replace(&mut self.in_decorator, true);
    decorator.visit_mut_children_with(self);
    self.in_decorator = parent;
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    self.mark(function.span, &mut function.ctxt);
    function.visit_mut_children_with(self);
  }

  fn visit_mut_new_expr(&mut self, new: &mut NewExpr) {
    self.mark(new.span, &mut new.ctxt);
    new.visit_mut_children_with(self);
  }

  fn visit_mut_tagged_tpl(&mut self, template: &mut TaggedTpl) {
    self.mark(template.span, &mut template.ctxt);
    template.visit_mut_children_with(self);
  }
}

struct RestoreSpans<'a>(&'a HashMap<SyntaxContext, Span>);

impl RestoreSpans<'_> {
  fn restore(&self, span: &mut Span, ctxt: SyntaxContext) {
    if let Some(original) = self.0.get(&ctxt) {
      *span = *original;
    }
  }
}

impl VisitMut for RestoreSpans<'_> {
  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    self.restore(&mut arrow.span, arrow.ctxt);
    arrow.visit_mut_children_with(self);
  }

  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    self.restore(&mut call.span, call.ctxt);
    call.visit_mut_children_with(self);
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    self.restore(&mut function.span, function.ctxt);
    function.visit_mut_children_with(self);
  }

  fn visit_mut_new_expr(&mut self, new: &mut NewExpr) {
    self.restore(&mut new.span, new.ctxt);
    new.visit_mut_children_with(self);
  }

  fn visit_mut_tagged_tpl(&mut self, template: &mut TaggedTpl) {
    self.restore(&mut template.span, template.ctxt);
    template.visit_mut_children_with(self);
  }
}
