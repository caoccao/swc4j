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

//! Restore notices whose anchors disappear during TypeScript erasure.

use std::collections::HashMap;

use swc_common::comments::{Comment, Comments, SingleThreadedComments};
use swc_common::{BytePos, Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

pub(super) fn attach_leading(comments: &SingleThreadedComments, span: Span, mut leading: Vec<Comment>) {
  if !leading.is_empty() {
    leading.extend(comments.take_leading(span.lo).unwrap_or_default());
    leading.sort_by_key(|c| c.span.lo);
    comments.add_leading_comments(span.lo, leading);
  }
}

#[derive(Default)]
pub(super) struct Declarations {
  blocks: HashMap<Span, Vec<Span>>,
  specifiers: HashMap<Span, (usize, BytePos)>,
  top: Vec<Span>,
}

fn erasable(stmt: &Stmt) -> Option<Span> {
  if let Stmt::Decl(decl) = stmt
    && (crate::type_only::is_type_only_decl(decl) || matches!(decl, Decl::TsEnum(e) if e.is_const))
  {
    Some(decl.span())
  } else {
    None
  }
}

fn declaration(item: &ModuleItem) -> Option<Span> {
  match item {
    ModuleItem::ModuleDecl(decl) => Some(decl.span()),
    ModuleItem::Stmt(stmt) => erasable(stmt),
  }
}

fn specifiers(item: &ModuleItem) -> Vec<Span> {
  match item {
    ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => import.specifiers.iter().map(Spanned::span).collect(),
    ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) => export.specifiers.iter().map(Spanned::span).collect(),
    _ => vec![],
  }
}

impl Declarations {
  pub fn capture(module: &Module, comments: &SingleThreadedComments) -> Self {
    let (leading, trailing) = comments.borrow_all();
    let mut result = Self::default();
    if !leading.is_empty() || !trailing.is_empty() {
      result.top.extend(module.body.iter().filter_map(declaration));
      for item in &module.body {
        let (count, end) = match item {
          ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => (import.specifiers.len(), import.src.span.lo),
          ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) => (
            export.specifiers.len(),
            export.src.as_ref().map_or(export.span.hi, |src| src.span.lo),
          ),
          _ => continue,
        };
        if count > 0 && !item.span().is_dummy() {
          result.specifiers.insert(item.span(), (count, end));
        }
      }
      module.visit_with(&mut result);
    }
    result
  }

  fn record(&mut self, block: Span, spans: impl Iterator<Item = Span>) {
    if block.is_dummy() {
      return;
    }
    for span in spans {
      self.blocks.entry(block).or_default().push(span);
    }
  }

  pub fn restore(
    mut self,
    program: &Program,
    comments: &SingleThreadedComments,
    pending: Vec<Comment>,
    variable_imports: bool,
  ) {
    if self.top.is_empty() && self.blocks.is_empty() && pending.is_empty() {
      return;
    }
    let mut restore = Restore {
      comments,
      blocks: self.blocks,
      positions: {
        let (leading, trailing) = comments.borrow_all();
        let mut positions = leading.keys().chain(trailing.keys()).copied().collect::<Vec<_>>();
        positions.sort_unstable();
        positions.dedup();
        positions
      },
    };
    if !restore.blocks.is_empty() {
      program.visit_with(&mut restore);
    }
    // Static imports and re-exports may survive with fewer specifiers or become CommonJS side-effect loads. Variable imports already moved their comments during conversion.
    let spans: Vec<_> = match program {
      Program::Module(module) => {
        if !variable_imports {
          for item in &module.body {
            if let Some((count, end)) = self.specifiers.remove(&item.span()) {
              let retained = specifiers(item);
              if retained.len() < count {
                restore.specifiers(item.span(), end, retained);
              }
            }
          }
        }
        module.body.iter().map(Spanned::span).collect()
      }
      Program::Script(script) => {
        for stmt in &script.body {
          if let Some((_, end)) = self.specifiers.remove(&stmt.span()) {
            restore.specifiers(stmt.span(), end, vec![]);
          }
        }
        script.body.iter().map(Spanned::span).collect()
      }
    };
    restore.list(None, program.span(), self.top, spans, pending);
  }
}

impl Visit for Declarations {
  noop_visit_type!();

  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.record(block.span, block.stmts.iter().filter_map(erasable));
    block.visit_children_with(self);
  }

  fn visit_function_body(&mut self, body: &FunctionBody) {
    self.record(body.span, body.stmts.iter().filter_map(erasable));
    body.visit_children_with(self);
  }

  fn visit_ts_module_block(&mut self, block: &TsModuleBlock) {
    self.record(block.span, block.body.iter().filter_map(declaration));
    block.visit_children_with(self);
  }
}

struct Restore<'a> {
  comments: &'a SingleThreadedComments,
  blocks: HashMap<Span, Vec<Span>>,
  positions: Vec<BytePos>,
}

impl Restore<'_> {
  fn block(&mut self, span: Span, stmts: &[Stmt]) {
    if let Some(declarations) = self.blocks.remove(&span) {
      self.list(
        Some(span.hi - BytePos(1)),
        span,
        declarations,
        stmts.iter().map(Spanned::span).collect(),
        vec![],
      );
    }
  }

  fn collect(&self, range: Span, pending: &mut Vec<Comment>) {
    if range.is_dummy() {
      return;
    }
    let start = self.positions.partition_point(|pos| *pos < range.lo);
    for &pos in self.positions[start..].iter().take_while(|pos| **pos <= range.hi) {
      pending.extend(self.comments.take_leading(pos).unwrap_or_default());
      pending.extend(self.comments.take_trailing(pos).unwrap_or_default());
    }
  }

  fn list(
    &self,
    closing: Option<BytePos>,
    parent: Span,
    declarations: Vec<Span>,
    mut spans: Vec<Span>,
    mut pending: Vec<Comment>,
  ) {
    // Loads may have been hoisted. Relocate in source order within this list only.
    spans.retain(|span| !span.is_dummy());
    spans.sort_by_key(|s| s.lo);
    for range in declarations {
      let i = spans.partition_point(|s| s.lo <= range.lo);
      if range.is_dummy() || (i > 0 && spans[i - 1].lo == range.lo) {
        continue;
      }
      // Adjacent statements can share an endpoint. Leave that anchor on the surviving statement, but still recover notices inside the erased one.
      let start = if i > 0 {
        range.lo.max(spans[i - 1].hi + BytePos(1))
      } else {
        range.lo
      };
      // Stripping an export can leave its declaration with a later start.
      let end = spans
        .get(i)
        .filter(|s| s.lo <= range.hi)
        .map_or(range.hi, |s| s.lo - BytePos(1));
      if start <= end {
        self.collect(Span::new(start, end), &mut pending);
      }
    }
    if pending.is_empty() {
      return;
    }
    pending.sort_by_key(|c| c.span.lo);
    let mut pending = pending.into_iter().peekable();
    for &span in &spans {
      let mut leading = vec![];
      while pending.peek().is_some_and(|c| c.span.lo < span.lo) {
        leading.push(pending.next().unwrap());
      }
      attach_leading(self.comments, span, leading);
    }
    if pending.peek().is_some() {
      if let Some(pos) = closing {
        attach_leading(self.comments, parent.with_lo(pos), pending.collect());
      } else {
        self
          .comments
          .add_trailing_comments(spans.last().unwrap_or(&parent).hi, pending.collect());
      }
    }
  }

  fn specifiers(&self, declaration: Span, end: BytePos, mut retained: Vec<Span>) {
    // Notices may attach to punctuation, including the opening brace. Only move anchors outside surviving specifiers and before the source literal.
    retained.sort_by_key(|s| s.lo);
    let mut start = declaration.lo + BytePos(1);
    let mut pending = vec![];
    for span in retained {
      if span.lo > start {
        self.collect(Span::new(start, span.lo - BytePos(1)), &mut pending);
      }
      start = start.max(span.hi + BytePos(1));
    }
    if end > start {
      self.collect(Span::new(start, end - BytePos(1)), &mut pending);
    }
    attach_leading(self.comments, declaration, pending);
  }
}

impl Visit for Restore<'_> {
  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.block(block.span, &block.stmts);
    block.visit_children_with(self);
  }

  fn visit_function_body(&mut self, body: &FunctionBody) {
    self.block(body.span, &body.stmts);
    body.visit_children_with(self);
  }
}
