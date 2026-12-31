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

//! Prints each comment once, even if the syntax that held it is gone.
//!
//! SWC keys a comment by the position of the token before or after it, and the
//! code generator prints it with the node at that position. Type erasure, JSX
//! and module transforms remove such tokens, and the generator does not look
//! at every one, e.g. at the braces of an object. So the first run records
//! where the generator can print a comment, and which ones it prints. Each
//! remaining comment goes to the next such position for a second run.
//!
//! An annotation such as `#__PURE__` allows an optimizer to remove the call
//! after it. So it is only printed right before the code that it precedes in
//! the source, and dropped with it. See `Annotations`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::mem::Discriminant;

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
  /// The starts of the keys whose annotations wait until the generator prints the key itself. For a method such as
  /// `static key() {}`, it asks for the comments of the key before `static`.
  waiting_keys: HashSet<BytePos>,
}

pub(crate) struct PrintedComments<'a> {
  comments: &'a SingleThreadedComments,
  log: RefCell<Log>,
}

impl<'a> PrintedComments<'a> {
  pub fn new(comments: &'a SingleThreadedComments, program: &Program) -> Self {
    let mut keys = MethodKeys::default();
    let has_keys = comments.borrow_all().0.values().flatten().any(is_key_annotation);
    if has_keys {
      program.visit_with(&mut keys);
    }
    let log = Log {
      waiting_keys: keys.0,
      ..Default::default()
    };
    Self {
      comments,
      log: log.into(),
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
    let is_program = log.sites.is_empty();
    log.sites.push(site);
    let is_early_key = !site.trailing && log.waiting_keys.remove(&site.pos);
    let mut list = list?;
    if is_program || is_early_key {
      // The first statement can come from somewhere else.
      let (annotations, others) = list.into_iter().partition(is_annotation);
      list = others;
      self.comments.add_leading_comments(site.pos, annotations);
    }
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

/// The annotations of Rollup, esbuild and Terser, which read them anywhere in a comment.
const ANNOTATIONS: &[&str] = &["INLINE", "KEY", "MANGLE_PROP", "NOINLINE", "NO_SIDE_EFFECTS", "PURE"];

fn is_annotation(comment: &Comment) -> bool {
  has_annotation(comment, ANNOTATIONS)
}

/// Whether a comment tells a tool that it can rename the property after it.
pub(crate) fn is_key_annotation(comment: &Comment) -> bool {
  has_annotation(comment, &["KEY", "MANGLE_PROP"])
}

/// Whether a comment tells a tool that the string after it is the name of a property.
pub(crate) fn is_string_annotation(comment: &Comment) -> bool {
  has_annotation(comment, &["KEY"])
}

/// Whether a comment has one of these annotations, e.g. `#__PURE__` or `@__PURE__`, but not `__PURE__` or `#__PURE__LY`.
fn has_annotation(comment: &Comment, names: &[&str]) -> bool {
  let is_known = |text: &str| {
    names
      .iter()
      .filter_map(|name| text.strip_prefix(name)?.strip_prefix("__"))
      .any(|rest| !rest.starts_with(Ident::is_valid_continue))
  };
  let text = &comment.text;
  ["#__", "@__"]
    .iter()
    .any(|prefix| text.split(prefix).skip(1).any(is_known))
}

/// Whether a comment is only the annotation that the JSX transform also adds.
fn is_plain_pure(comment: &Comment) -> bool {
  matches!(comment.text.trim(), "#__PURE__" | "@__PURE__")
}

/// The annotations of a file in the order of the source, with the start of the next token after each of them.
pub(crate) fn annotated_positions<'a>(text: &str, comments: &'a [Comment]) -> Vec<(&'a Comment, Option<BytePos>)> {
  if !comments.iter().any(is_annotation) {
    return vec![];
  }
  let mut comments: Vec<_> = comments.iter().collect();
  comments.sort_unstable_by_key(|comment| comment.span.lo);
  // Start at the end, because the next token of a comment is the one of a comment right after it.
  let mut next: HashMap<BytePos, Option<BytePos>> = HashMap::with_capacity(comments.len());
  let mut found = vec![];
  for comment in comments.into_iter().rev() {
    let pos = comment.span.hi;
    let rest = text.get(pos.0 as usize - 1..).unwrap_or_default();
    let token = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let start = pos + BytePos((rest.len() - token.len()) as u32);
    let start = match next.get(&start) {
      Some(known) => *known,
      None => (!token.is_empty()).then_some(start),
    };
    next.insert(comment.span.lo, start);
    if is_annotation(comment) {
      found.push((comment, start));
    }
  }
  found.reverse();
  found
}

/// Attaches the annotations of the source to the same code in the final
/// program. Other code can start at the same position, such as the program
/// itself or the function call of a namespace, so the kinds of the nodes count.
pub(crate) fn place_annotations(
  source: &Program,
  annotations: &[(&Comment, Option<BytePos>)],
  program: &Program,
  comments: &SingleThreadedComments,
) {
  if annotations.is_empty() {
    return;
  }
  {
    let (mut leading, mut trailing) = comments.borrow_all_mut();
    for map in [&mut leading, &mut trailing] {
      map.retain(|_, list| {
        list.retain(|comment| comment.span.is_dummy() || !is_annotation(comment));
        !list.is_empty()
      });
    }
  }
  let mut before = Annotated::new(annotations.iter().filter_map(|(_, pos)| *pos));
  source.visit_with(&mut before);
  let mut after = Annotated::new(before.kinds.keys().copied());
  program.visit_with(&mut after);
  let mut placed: HashMap<BytePos, Vec<Comment>> = HashMap::new();
  for (comment, pos) in annotations {
    let Some(pos) = pos else { continue };
    let survives = |pos: &BytePos| match (before.kinds.get(pos), after.kinds.get(pos)) {
      (Some(before), Some(after)) => {
        // Never describe generated code, e.g. of a decorator helper.
        let is_generated = [Kind::Binding, Kind::Call]
          .iter()
          .any(|kind| after.contains(kind) && !before.contains(kind));
        !is_generated && before.iter().any(|kind| after.contains(kind))
      }
      _ => false,
    };
    let positions = [Some(*pos), before.moves.get(pos).copied()];
    if let Some(pos) = positions.into_iter().flatten().find(survives) {
      let pos = after.brackets.get(&pos).copied().unwrap_or(pos);
      placed.entry(pos).or_default().push((*comment).clone());
    }
  }
  let (mut leading, _) = comments.borrow_all_mut();
  for (pos, mut list) in placed {
    let known = leading.entry(pos).or_default();
    // The JSX transform adds an annotation of its own. Print one of them, and rather the one with more to say.
    let is_pure = |comment: &Comment| has_annotation(comment, &["PURE"]);
    let is_generated = |comment: &Comment| comment.span.is_dummy() && is_pure(comment);
    if known.iter().any(is_generated) {
      list.retain(|comment| !is_plain_pure(comment));
      if list.iter().any(is_pure) {
        known.retain(|comment| !is_generated(comment));
      }
    }
    known.extend(list);
  }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
  Binding,
  Call,
  Class,
  Declaration(Discriminant<ModuleDecl>),
  Expr(Discriminant<Expr>),
  Function,
  Key,
  Stmt(Discriminant<Stmt>),
  Variable,
}

/// Whether something comes before the key of a method.
fn has_modifiers(method: &ClassMethod) -> bool {
  let Function {
    decorators,
    is_async,
    is_generator,
    ..
  } = &*method.function;
  method.is_static || method.kind != MethodKind::Method || *is_async || *is_generator || !decorators.is_empty()
}

/// The starts of the keys of methods with something before them.
#[derive(Default)]
struct MethodKeys(HashSet<BytePos>);

impl Visit for MethodKeys {
  noop_visit_type!();

  fn visit_class_method(&mut self, method: &ClassMethod) {
    if !method.key.is_computed() && has_modifiers(method) {
      self.0.insert(method.key.span_lo());
    }
    method.visit_children_with(self);
  }
}

/// The nodes that start at some positions.
struct Annotated {
  /// The keys in brackets where the generator prints no comment before the bracket. It does before the expression.
  brackets: HashMap<BytePos, BytePos>,
  kinds: HashMap<BytePos, Vec<Kind>>,
  /// Parentheses, type assertions and `export` can disappear before the annotated node.
  moves: HashMap<BytePos, BytePos>,
}

impl Annotated {
  fn new(positions: impl Iterator<Item = BytePos>) -> Self {
    Self {
      brackets: HashMap::new(),
      kinds: positions.map(|pos| (pos, vec![])).collect(),
      moves: HashMap::new(),
    }
  }

  /// `has_modifiers` tells whether something comes before the key.
  fn add_member(&mut self, key: &PropName, has_modifiers: bool) {
    if let PropName::Computed(key) = key
      && has_modifiers
      && !key.expr.span_lo().is_dummy()
    {
      self.brackets.insert(key.span.lo, key.expr.span_lo());
    }
  }

  fn add(&mut self, pos: BytePos, kind: Kind) {
    if let Some(kinds) = self.kinds.get_mut(&pos) {
      kinds.push(kind);
    }
  }

  fn add_exported(&mut self, pos: BytePos, node: &impl Spanned, kind: Kind) {
    self.add(pos, kind);
    self.move_to(pos, node.span_lo());
  }

  fn move_to(&mut self, from: BytePos, to: BytePos) {
    if from != to && self.kinds.contains_key(&from) {
      self.moves.insert(from, to);
      self.kinds.entry(to).or_default();
    }
  }
}

fn expression_kind(expr: &Expr) -> Kind {
  match expr {
    Expr::Arrow(_) | Expr::Fn(_) => Kind::Function,
    Expr::Call(_) | Expr::JSXElement(_) | Expr::JSXFragment(_) | Expr::New(_) | Expr::TaggedTpl(_) => Kind::Call,
    Expr::Class(_) => Kind::Class,
    Expr::OptChain(chain) if chain.base.is_call() => Kind::Call,
    expr => Kind::Expr(std::mem::discriminant(expr)),
  }
}

fn declaration_kind(decl: &Decl) -> Option<Kind> {
  match decl {
    Decl::Class(_) => Some(Kind::Class),
    Decl::Fn(_) => Some(Kind::Function),
    Decl::Var(_) => Some(Kind::Variable),
    _ => None,
  }
}

impl Visit for Annotated {
  noop_visit_type!();

  fn visit_assign_pat_prop(&mut self, prop: &AssignPatProp) {
    self.add(prop.key.span.lo, Kind::Key);
    prop.visit_children_with(self);
  }

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    if let swc_ecma_ast::Key::Public(key) = &accessor.key {
      self.add_member(key, true);
    }
    accessor.visit_children_with(self);
  }

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.add(id.span.lo, Kind::Binding);
  }

  fn visit_class_method(&mut self, method: &ClassMethod) {
    self.add_member(&method.key, has_modifiers(method));
    method.visit_children_with(self);
  }

  fn visit_class_prop(&mut self, prop: &ClassProp) {
    self.add_member(&prop.key, prop.span.lo != prop.key.span_lo());
    prop.visit_children_with(self);
  }

  fn visit_decl(&mut self, decl: &Decl) {
    if let Some(kind) = declaration_kind(decl) {
      self.add(decl.span_lo(), kind);
    }
    decl.visit_children_with(self);
  }

  fn visit_expr(&mut self, expr: &Expr) {
    let pos = expr.span_lo();
    self.add(pos, expression_kind(expr));
    if self.kinds.contains_key(&pos) {
      let inner = crate::type_only::value_expr(expr);
      if !matches!(expression_kind(inner), Kind::Expr(_)) || inner.is_lit() {
        self.move_to(pos, inner.span_lo());
      }
    }
    expr.visit_children_with(self);
  }

  fn visit_getter_prop(&mut self, getter: &GetterProp) {
    self.add_member(&getter.key, true);
    getter.visit_children_with(self);
  }

  fn visit_jsx_attr_name(&mut self, name: &JSXAttrName) {
    self.add(name.span_lo(), Kind::Key);
  }

  fn visit_member_prop(&mut self, prop: &MemberProp) {
    if let MemberProp::Ident(name) = prop {
      self.add(name.span.lo, Kind::Key);
    }
    prop.visit_children_with(self);
  }

  fn visit_method_prop(&mut self, method: &MethodProp) {
    self.add_member(&method.key, method.function.is_async || method.function.is_generator);
    method.visit_children_with(self);
  }

  fn visit_module_decl(&mut self, decl: &ModuleDecl) {
    let pos = decl.span_lo();
    match decl {
      ModuleDecl::ExportDecl(export) => {
        if let Some(kind) = declaration_kind(&export.decl) {
          self.add_exported(pos, &export.decl, kind);
        }
      }
      ModuleDecl::ExportDefaultDecl(export) => match &export.decl {
        DefaultDecl::Class(class) => self.add_exported(pos, class, Kind::Class),
        DefaultDecl::Fn(function) => self.add_exported(pos, function, Kind::Function),
        DefaultDecl::TsInterfaceDecl(_) => {}
      },
      decl => self.add(pos, Kind::Declaration(std::mem::discriminant(decl))),
    }
    decl.visit_children_with(self);
  }

  /// The name of a shorthand is also the one of the property.
  fn visit_prop(&mut self, prop: &Prop) {
    if let Prop::Shorthand(id) = prop {
      self.add(id.span.lo, Kind::Key);
    }
    prop.visit_children_with(self);
  }

  fn visit_prop_name(&mut self, name: &PropName) {
    self.add(name.span_lo(), Kind::Key);
    name.visit_children_with(self);
  }

  fn visit_setter_prop(&mut self, setter: &SetterProp) {
    self.add_member(&setter.key, true);
    setter.visit_children_with(self);
  }

  fn visit_super_prop(&mut self, prop: &SuperProp) {
    if let SuperProp::Ident(name) = prop {
      self.add(name.span.lo, Kind::Key);
    }
    prop.visit_children_with(self);
  }

  fn visit_stmt(&mut self, stmt: &Stmt) {
    if !stmt.is_decl() {
      self.add(stmt.span_lo(), Kind::Stmt(std::mem::discriminant(stmt)));
    }
    stmt.visit_children_with(self);
  }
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
