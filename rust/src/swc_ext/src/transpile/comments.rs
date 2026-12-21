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
use swc_ecma_visit::{Visit, VisitWith};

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
  braces: Vec<BytePos>,
  owner: Span,
  annotations: Vec<(Span, Span)>,
  specifiers: HashMap<Span, Vec<Span>>,
  top: Vec<Span>,
}

fn erasable(stmt: &Stmt) -> Option<Span> {
  if let Stmt::Decl(decl) = stmt
    && (crate::type_only::is_type_only_decl(decl)
      || matches!(decl, Decl::TsEnum(e) if e.is_const)
      || matches!(decl, Decl::Fn(f) if f.function.body.is_none()))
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
  fn assertion(&mut self, span: Span, expr: &Expr) {
    expr.visit_with(self);
    let erased = if span.lo < expr.span_lo() {
      span.with_hi(expr.span_lo() - BytePos(1))
    } else {
      span.with_lo(expr.span_hi() + BytePos(1))
    };
    self.annotations.push((self.owner, erased));
  }

  pub fn capture(module: &Module, comments: &SingleThreadedComments, text: &str) -> Self {
    let (leading, trailing) = comments.borrow_all();
    let mut result = Self::default();
    if !leading.is_empty() || !trailing.is_empty() {
      result.top.extend(module.body.iter().filter_map(declaration));
      // Same-line comments after an opening brace are attached to the brace itself. Class spans start at the declaration, so record the actual delimiter positions.
      result.braces.extend(
        trailing
          .keys()
          .copied()
          .filter(|pos| pos.0 >= 2 && text.as_bytes().get(pos.0 as usize - 2) == Some(&b'{')),
      );
      result.braces.sort_unstable();
      drop((leading, trailing));
      for item in &module.body {
        let (source, attributes) = match item {
          ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => (Some(&import.src), &import.with),
          ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) => (export.src.as_ref(), &export.with),
          ModuleItem::ModuleDecl(ModuleDecl::ExportAll(export)) => (Some(&export.src), &export.with),
          _ => continue,
        };
        if !item.span().is_dummy() {
          let mut retained = vec![];
          if let Some(src) = source
            && !src.span.is_dummy()
          {
            retained.push(src.span.with_hi(src.span.hi - BytePos(1)));
          }
          if let Some(attrs) = attributes
            && !attrs.span.is_dummy()
          {
            // The attribute object survives both static and variable imports, but the opening brace has no trailing emission site.
            if let Some(notices) = comments.take_trailing(attrs.span.lo + BytePos(1)) {
              let target = attrs.props.first().map_or(item.span(), Spanned::span);
              attach_leading(comments, target, notices);
            }
            retained.push(attrs.span.with_hi(attrs.span.hi - BytePos(1)));
          }
          result.specifiers.insert(item.span(), retained);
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

  fn record_brace(&mut self, block: Span, end: BytePos) {
    let i = self.braces.partition_point(|pos| *pos <= end);
    if i > 0 && self.braces[i - 1] > block.lo {
      let pos = self.braces[i - 1];
      self.record(block, std::iter::once(Span::new(pos, pos)));
    }
  }

  pub fn restore(
    mut self,
    program: &Program,
    comments: &SingleThreadedComments,
    pending: Vec<Comment>,
    variable_imports: bool,
  ) {
    if self.top.is_empty() && self.blocks.is_empty() && self.annotations.is_empty() && pending.is_empty() {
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
    let mut moved = vec![];
    for (owner, mut range) in self.annotations {
      if !owner.is_dummy() && !range.is_dummy() && range.lo <= range.hi {
        let mut notices = vec![];
        // A trailing comment on a statement without a semicolon still has a live anchor.
        if range.hi == owner.hi {
          range.hi = range.hi - BytePos(1);
        }
        restore.collect(range, &mut notices);
        if !notices.is_empty() {
          moved.push(owner.lo);
          attach_leading(comments, owner, notices);
        }
      }
    }
    // A namespace export may itself be replaced by an assignment with a later start.
    if !moved.is_empty() {
      restore.positions.extend(moved);
      restore.positions.sort_unstable();
      restore.positions.dedup();
    }
    if !restore.blocks.is_empty() {
      program.visit_with(&mut restore);
    }
    // Static imports and re-exports may survive with fewer specifiers or become CommonJS side-effect loads. Variable imports already moved their comments during conversion.
    let spans: Vec<_> = match program {
      Program::Module(module) => {
        if !variable_imports {
          for item in &module.body {
            if let Some(mut retained) = self.specifiers.remove(&item.span()) {
              for span in specifiers(item) {
                // Both names survive an alias but the anchors around 'as' do not.
                if !span.is_dummy() && span.hi > span.lo + BytePos(1) {
                  let mut notices = vec![];
                  restore.collect(Span::new(span.lo + BytePos(1), span.hi - BytePos(1)), &mut notices);
                  attach_leading(comments, span, notices);
                }
                retained.push(span);
              }
              restore.specifiers(item.span(), retained);
            }
          }
        }
        module.body.iter().map(Spanned::span).collect()
      }
      Program::Script(script) => {
        for stmt in &script.body {
          if let Some(retained) = self.specifiers.remove(&stmt.span()) {
            restore.specifiers(stmt.span(), retained);
          }
        }
        script.body.iter().map(Spanned::span).collect()
      }
    };
    restore.list(None, program.span(), self.top, spans, pending);
  }
}

impl Visit for Declarations {
  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.record_brace(block.span, block.span.lo + BytePos(1));
    self.record(block.span, block.stmts.iter().filter_map(erasable));
    block.visit_children_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    if let Some(last) = class.implements.last() {
      // Include the implements keyword and its trailing comments, excluding the executable superclass.
      let start = class
        .super_type_params
        .as_deref()
        .map(Spanned::span_hi)
        .or_else(|| class.super_class.as_deref().map(Spanned::span_hi))
        .or_else(|| class.type_params.as_deref().map(Spanned::span_hi))
        .or_else(|| class.decorators.last().map(Spanned::span_hi))
        .unwrap_or(class.span.lo);
      self
        .annotations
        .push((self.owner, Span::new(start + BytePos(1), last.span.hi)));
    }
    if !class.span.is_dummy()
      && class
        .body
        .iter()
        .any(|member| matches!(member, ClassMember::ClassProp(_) | ClassMember::PrivateProp(_)))
    {
      self.blocks.entry(class.span).or_default();
    }
    self.record_brace(class.span, class.body.first().map_or(class.span.hi, Spanned::span_lo));
    self.record(
      class.span,
      class
        .body
        .iter()
        .filter(|member| super::var_decl_imports::erased_member(member))
        .map(Spanned::span),
    );
    class.visit_children_with(self);
  }

  fn visit_class_member(&mut self, member: &ClassMember) {
    let parent = std::mem::replace(&mut self.owner, member.span());
    member.visit_children_with(self);
    self.owner = parent;
  }

  fn visit_function_body(&mut self, body: &FunctionBody) {
    self.record_brace(body.span, body.span.lo + BytePos(1));
    self.record(body.span, body.stmts.iter().filter_map(erasable));
    body.visit_children_with(self);
  }

  fn visit_module_item(&mut self, item: &ModuleItem) {
    let parent = std::mem::replace(&mut self.owner, item.span());
    item.visit_children_with(self);
    self.owner = parent;
  }

  fn visit_stmt(&mut self, stmt: &Stmt) {
    let parent = std::mem::replace(&mut self.owner, stmt.span());
    stmt.visit_children_with(self);
    self.owner = parent;
  }

  fn visit_switch_case(&mut self, case: &SwitchCase) {
    if !case.span.is_dummy()
      && case
        .cons
        .iter()
        .any(|stmt| matches!(stmt, Stmt::Break(_) | Stmt::Continue(_)))
    {
      self.blocks.entry(case.span).or_default();
    }
    self.record(case.span, case.cons.iter().filter_map(erasable));
    case.visit_children_with(self);
  }

  fn visit_ts_as_expr(&mut self, assertion: &TsAsExpr) {
    self.assertion(assertion.span, &assertion.expr);
  }

  fn visit_ts_const_assertion(&mut self, assertion: &TsConstAssertion) {
    self.assertion(assertion.span, &assertion.expr);
  }

  fn visit_ts_module_block(&mut self, block: &TsModuleBlock) {
    self.record_brace(block.span, block.span.lo + BytePos(1));
    self.record(block.span, block.body.iter().filter_map(declaration));
    block.visit_children_with(self);
  }

  fn visit_ts_satisfies_expr(&mut self, assertion: &TsSatisfiesExpr) {
    self.assertion(assertion.span, &assertion.expr);
  }

  fn visit_ts_this_param(&mut self, param: &TsThisParam) {
    self.annotations.push((self.owner, param.span));
  }

  fn visit_ts_type_ann(&mut self, ann: &TsTypeAnn) {
    self.annotations.push((self.owner, ann.span));
  }

  fn visit_ts_type_assertion(&mut self, assertion: &TsTypeAssertion) {
    self.assertion(assertion.span, &assertion.expr);
  }

  fn visit_ts_type_param_decl(&mut self, params: &TsTypeParamDecl) {
    self.annotations.push((self.owner, params.span));
  }

  fn visit_ts_type_param_instantiation(&mut self, args: &TsTypeParamInstantiation) {
    self.annotations.push((self.owner, args.span));
  }
}

struct Restore<'a> {
  comments: &'a SingleThreadedComments,
  blocks: HashMap<Span, Vec<Span>>,
  positions: Vec<BytePos>,
}

impl Restore<'_> {
  fn block(&mut self, span: Span, stmts: &[Stmt]) {
    if !span.is_dummy()
      && let Some(declarations) = self.blocks.remove(&span)
    {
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

  fn specifiers(&self, declaration: Span, mut retained: Vec<Span>) {
    // Punctuation can disappear even when the specifier list is unchanged. Leave the statement boundaries, retained specifiers and source literal in place.
    let end = declaration.hi;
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

  fn visit_class(&mut self, class: &Class) {
    if let Some(declarations) = self.blocks.remove(&class.span) {
      // A field semicolon is not a trailing emission site, even when both fields survive.
      let mut pending = vec![];
      for member in &class.body {
        if matches!(member, ClassMember::ClassProp(_) | ClassMember::PrivateProp(_)) && !member.span().is_dummy() {
          pending.extend(self.comments.take_trailing(member.span_hi()).unwrap_or_default());
        }
      }
      // Class and case lists have no emitted closing comment position. Use a surviving member or the enclosing declaration when the list is empty.
      self.list(
        Some(class.body.last().map_or(class.span.lo, Spanned::span_lo)),
        class.span,
        declarations,
        class.body.iter().map(Spanned::span).collect(),
        pending,
      );
    }
    class.visit_children_with(self);
  }

  fn visit_function_body(&mut self, body: &FunctionBody) {
    self.block(body.span, &body.stmts);
    body.visit_children_with(self);
  }

  fn visit_switch_case(&mut self, case: &SwitchCase) {
    if let Some(declarations) = self.blocks.remove(&case.span) {
      self.list(
        case.cons.is_empty().then_some(case.span.lo),
        case.span,
        declarations,
        case.cons.iter().map(Spanned::span).collect(),
        vec![],
      );
    }
    // SWC omits leading comments on jump statements. The case label survives even if the jump is its only statement.
    for stmt in &case.cons {
      if matches!(stmt, Stmt::Break(_) | Stmt::Continue(_))
        && let Some(notices) = self.comments.take_leading(stmt.span_lo())
      {
        attach_leading(self.comments, case.span, notices);
      }
    }
    case.visit_children_with(self);
  }
}
