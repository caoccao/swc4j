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

//! Prints each comment once, even if the syntax that held it is gone.
//!
//! SWC keys a comment by the position of the token before or after it, and the
//! code generator prints it with the node at that position. Type erasure, JSX
//! and module transforms remove such tokens, and the generator does not look
//! at every one, e.g. at the braces of an object. So the first run records
//! where the generator can print a comment, and which ones it prints. Each
//! remaining comment goes to the next such position for a second run.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use swc_common::comments::{Comment, CommentKind, Comments, SingleThreadedComments};
use swc_common::{BytePos, Spanned};
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

/// A position where the code generator prints comments, before or after a node.
/// The start of a node comes first, because generated nodes also end there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Site {
  pos: BytePos,
  trailing: bool,
}

#[derive(Default)]
struct Log {
  /// The comments of each site in the order of the output.
  lists: Vec<(Site, Vec<Comment>)>,
  /// The starts of the comments. A transform can copy a node with its position, and the parser can read a token twice.
  printed: HashSet<BytePos>,
  sites: Vec<Site>,
}

pub(crate) struct PrintedComments<'a> {
  comments: &'a SingleThreadedComments,
  log: RefCell<Log>,
}

impl<'a> PrintedComments<'a> {
  pub fn new(comments: &'a SingleThreadedComments) -> Self {
    Self {
      comments,
      log: Default::default(),
    }
  }

  /// Moves the source comments that were not printed. Returns whether there are
  /// any, in which case the printed ones are back for another run. The source
  /// file ends at `end`, and generated expressions can have positions after it.
  pub fn relocate(self, program: &Program, source: &[Comment], end: BytePos) -> bool {
    let mut log = self.log.into_inner();
    let mut missing: Vec<_> = source
      .iter()
      .filter(|comment| !log.printed.contains(&comment.span.lo) && !is_annotation(comment))
      .collect();
    if missing.is_empty() {
      return false;
    }
    missing.sort_by_key(|comment| comment.span.lo);
    log.sites.retain(|site| site.pos <= end);
    log.sites.sort_unstable();
    log.sites.dedup();
    // A plugin can create a whole program without positions.
    let Some(last) = log.sites.iter().rfind(|site| site.trailing).copied() else {
      return false;
    };
    let mut same_line = SameLine::default();
    if missing.iter().any(|comment| has_line_break(comment)) {
      program.visit_with(&mut same_line);
    }
    // Merge the lists of a site once, however many comments it gets.
    let mut lists: HashMap<Site, Vec<Comment>> = HashMap::new();
    for (site, list) in log.lists {
      lists.entry(site).or_default().extend(list);
    }
    let mut moved = HashSet::new();
    for comment in missing {
      let next = log.sites.partition_point(|site| site.pos < comment.span.lo);
      let site = log.sites[next..]
        .iter()
        .find(|site| !(has_line_break(comment) && same_line.0.contains(site)))
        .copied()
        .unwrap_or(last);
      lists.entry(site).or_default().push(comment.clone());
      moved.insert(site);
    }
    let (mut leading, mut trailing) = self.comments.borrow_all_mut();
    leading.clear();
    trailing.clear();
    for (site, mut list) in lists {
      if moved.contains(&site) {
        // A generated annotation has no position and stays next to its call.
        list.sort_by_key(|comment| (comment.span.is_dummy(), comment.span.lo));
      }
      let map = if site.trailing { &mut trailing } else { &mut leading };
      map.insert(site.pos, list);
    }
    true
  }

  fn take(&self, site: Site, list: Option<Vec<Comment>>) -> Option<Vec<Comment>> {
    let mut log = self.log.borrow_mut();
    log.sites.push(site);
    let mut list = list?;
    list.retain(|comment| comment.span.is_dummy() || log.printed.insert(comment.span.lo));
    log.lists.push((site, list.clone()));
    Some(list)
  }
}

impl Comments for PrintedComments<'_> {
  fn add_leading(&self, pos: BytePos, comment: Comment) {
    self.comments.add_leading(pos, comment);
  }

  fn add_leading_comments(&self, pos: BytePos, comments: Vec<Comment>) {
    self.comments.add_leading_comments(pos, comments);
  }

  fn add_pure_comment(&self, pos: BytePos) {
    self.comments.add_pure_comment(pos);
  }

  fn add_trailing(&self, pos: BytePos, comment: Comment) {
    self.comments.add_trailing(pos, comment);
  }

  fn add_trailing_comments(&self, pos: BytePos, comments: Vec<Comment>) {
    self.comments.add_trailing_comments(pos, comments);
  }

  fn get_leading(&self, pos: BytePos) -> Option<Vec<Comment>> {
    self.comments.get_leading(pos)
  }

  fn get_trailing(&self, pos: BytePos) -> Option<Vec<Comment>> {
    self.comments.get_trailing(pos)
  }

  fn has_leading(&self, pos: BytePos) -> bool {
    self.comments.has_leading(pos)
  }

  fn has_trailing(&self, pos: BytePos) -> bool {
    self.comments.has_trailing(pos)
  }

  fn move_leading(&self, from: BytePos, to: BytePos) {
    self.comments.move_leading(from, to);
  }

  fn move_trailing(&self, from: BytePos, to: BytePos) {
    self.comments.move_trailing(from, to);
  }

  fn take_leading(&self, pos: BytePos) -> Option<Vec<Comment>> {
    self.take(Site { pos, trailing: false }, self.comments.take_leading(pos))
  }

  fn take_trailing(&self, pos: BytePos) -> Option<Vec<Comment>> {
    self.take(Site { pos, trailing: true }, self.comments.take_trailing(pos))
  }
}

/// An annotation such as `#__PURE__` describes the call after it, and must not
/// move to another one.
fn is_annotation(comment: &Comment) -> bool {
  let text = comment.text.trim_start();
  text.starts_with("#__") || text.starts_with("@__")
}

fn has_line_break(comment: &Comment) -> bool {
  comment.kind == CommentKind::Line || comment.text.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

/// The sites where a line break would change the code, e.g. after `break` and
/// before its label. SWC wraps the argument of `return`, `throw` and `yield`
/// in parentheses.
#[derive(Default)]
struct SameLine(HashSet<Site>);

impl SameLine {
  fn before(&mut self, pos: BytePos) {
    self.0.insert(Site { pos, trailing: false });
  }
}

impl Visit for SameLine {
  noop_visit_type!();

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    self.before(Spanned::span_lo(&accessor.key));
    accessor.visit_children_with(self);
  }

  fn visit_break_stmt(&mut self, stmt: &BreakStmt) {
    if let Some(label) = &stmt.label {
      self.before(label.span.lo);
    }
  }

  fn visit_continue_stmt(&mut self, stmt: &ContinueStmt) {
    if let Some(label) = &stmt.label {
      self.before(label.span.lo);
    }
  }

  fn visit_method_prop(&mut self, method: &MethodProp) {
    if method.function.is_async {
      self.before(Spanned::span_lo(&method.key));
    }
    method.visit_children_with(self);
  }

  fn visit_private_method(&mut self, method: &PrivateMethod) {
    if method.function.is_async {
      self.before(method.key.span.lo);
    }
    method.visit_children_with(self);
  }

  fn visit_update_expr(&mut self, update: &UpdateExpr) {
    if !update.prefix {
      let pos = Spanned::span_hi(&update.arg);
      self.0.insert(Site { pos, trailing: true });
    }
    update.visit_children_with(self);
  }

  fn visit_using_decl(&mut self, using: &UsingDecl) {
    if let Some(decl) = using.decls.first() {
      self.before(Spanned::span_lo(&decl.name));
    }
    using.visit_children_with(self);
  }
}
