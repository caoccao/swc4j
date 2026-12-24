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

//! Follows the graph of `flow` backwards to find the type of a variable at a
//! position, as the control flow analysis of TypeScript does.
//!
//! The type of a variable at the start of a loop depends on the assignments
//! in the loop, which can depend on this type again, also through other
//! variables and loops. It starts with what is known before the loop, and
//! each round adds the types that follow from the last one, until nothing
//! changes. A result that depends on such a loop is provisional. It counts
//! for the current round only, and it is final when the loop is.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::builder::is_logical_assignment;
use super::declarations::{Property, Value, VariableKind, pattern_annotation};
use super::flow::{Assigned, Event, Node, Paths, Place, Reference, Test, UNREACHABLE, reference_expr};
use super::signatures::SignatureKind;
use super::types::{Literal, Type};
use crate::symbols::{MemberName, Symbols, computed_name};

/// A result that depends on no unfinished loop.
pub(super) const FINAL: usize = usize::MAX;
/// Each of these many steps without an effect remembers the last one that has an effect.
const SKIPPED_STEPS: usize = 32;
/// A constant such as `const isX = k === "x"` can stand for a condition, up to this depth.
const MAX_ALIASES: usize = 5;

/// The type of a variable at a position.
#[derive(Clone)]
struct FlowType {
  ty: Option<Type>,
  is_unreachable: bool,
}

impl FlowType {
  fn new(ty: Option<Type>) -> Self {
    Self {
      ty,
      is_unreachable: false,
    }
  }

  fn unreachable() -> Self {
    Self {
      ty: Some(Type::never()),
      is_unreachable: true,
    }
  }

  /// The same position with a narrower type.
  fn with(self, ty: Option<Type>) -> Self {
    Self { ty, ..self }
  }
}

/// What to find out about a variable or a member.
struct Query {
  reference: Reference,
  /// The index of the reference.
  index: usize,
  declared: Option<Type>,
  /// The type before the first statement.
  initial: Option<Type>,
  /// The outermost function to follow the variable to.
  container: usize,
}

/// A loop that is being followed for a variable.
struct Loop {
  node: Node,
  reference: usize,
  /// What is known about the type so far.
  ty: Option<Type>,
}

/// The paths into a `finally` block that continue after it.
struct Selection {
  label: Node,
  end: Node,
  paths: Paths,
  /// The number of partial results when it started.
  level: usize,
}

struct Known {
  declared: Option<Type>,
  flow: FlowType,
  /// The outermost unfinished loop that it depends on.
  origin: usize,
}

/// Results that only count while a loop or a `finally` block is being followed.
#[derive(Default)]
struct Partial {
  assigned: HashMap<Node, (Option<Type>, usize)>,
  exhaustive: HashMap<usize, (Option<bool>, usize)>,
  known: HashMap<(Node, usize), Known>,
  reachable: HashMap<Node, (bool, usize)>,
}

/// A constant whose value is a condition, the variable with its declared and its current type, whether the condition
/// holds, and how many constants lead to this one.
type ConstantTest = (Id, usize, Option<Type>, Option<Type>, bool, usize);

/// The narrower types, and the outermost unfinished loops that they depend on.
type ConstantTests = HashMap<ConstantTest, (Option<Type>, usize)>;

/// What is known about the variables at the positions that were read.
#[derive(Default)]
pub(crate) struct FlowTypes {
  clauses: HashMap<usize, Rc<[Clause]>>,
  /// What the constants in conditions tell about a variable.
  constants: ConstantTests,
  exhaustive: HashMap<usize, Option<bool>>,
  /// Whether an unfinished loop got another type in the current round.
  has_changed: bool,
  known: HashMap<(Node, usize), Known>,
  /// The same for the condition that is being read, if it depends on an unfinished loop or a `finally` block.
  partial_constants: ConstantTests,
  loops: Vec<Loop>,
  /// The outermost unfinished loop that the current result depends on.
  origin: Option<usize>,
  partial: Vec<Partial>,
  reachable: HashMap<Node, bool>,
  references: HashMap<Reference, usize>,
  selections: Vec<Selection>,
  /// The last step that affects a reference, for positions that were read.
  skipped: HashMap<(Node, usize), Node>,
  /// The results of the loops in the last round.
  started: HashMap<(Node, usize), Option<Type>>,
  /// The number of steps that can still be followed.
  work: usize,
}

impl FlowTypes {
  pub fn forget(&mut self) {
    self.clauses.clear();
    self.constants.clear();
    self.exhaustive.clear();
    self.known.clear();
    self.started.clear();
  }

  /// Allow the analysis some work for each step of the program. Only dependent variables in deeply nested loops need more.
  pub fn set_work(&mut self, steps: usize) {
    self.work = steps * 100 + 100_000;
  }

  /// Record that the current result depends on an unfinished loop.
  pub(super) fn depend(&mut self, origin: usize) {
    if origin != FINAL {
      self.origin = Some(self.origin.map_or(origin, |known| known.min(origin)));
    }
  }

  fn index(&mut self, reference: &Reference) -> usize {
    if let Some(index) = self.references.get(reference) {
      return *index;
    }
    let index = self.references.len();
    self.references.insert(reference.clone(), index);
    index
  }

  /// The innermost `finally` block around a position whose paths are selected.
  fn selection(&self, node: Node) -> Option<&Selection> {
    let mut selections = self.selections.iter().rev();
    selections.find(|selection| (selection.label..=selection.end).contains(&node))
  }

  fn find(&mut self, node: Node, query: &Query) -> Option<FlowType> {
    let key = (node, query.index);
    let level = self.selection(node).map(|selection| selection.level);
    let known = level.is_none().then_some(&self.known);
    let partial = self.partial[level.unwrap_or(0)..].iter().rev();
    let mut found = known.into_iter().chain(partial.map(|partial| &partial.known));
    let known = found.find_map(|known| known.get(&key).filter(|known| known.declared == query.declared))?;
    let (flow, origin) = (known.flow.clone(), known.origin);
    self.depend(origin);
    Some(flow)
  }

  fn store(&mut self, node: Node, query: &Query, flow: &FlowType) {
    let origin = self.origin.unwrap_or(FINAL);
    let is_partial = origin != FINAL || self.selection(node).is_some();
    let known = match self.partial.last_mut() {
      Some(partial) if is_partial => &mut partial.known,
      _ => &mut self.known,
    };
    known.insert(
      (node, query.index),
      Known {
        declared: query.declared.clone(),
        flow: flow.clone(),
        origin,
      },
    );
  }

  /// Keep the partial results of a loop that ended: for good if its types are final, or else for the rest of the round of the loops that it depends on.
  fn finish(&mut self, partial: Partial, origin: usize) {
    let change = |known: usize| {
      if known == FINAL || origin == FINAL {
        FINAL
      } else {
        known.min(origin)
      }
    };
    let known = partial.known.into_iter().map(|(key, known)| {
      let origin = change(known.origin);
      (key, Known { origin, ..known })
    });
    let known: Vec<_> = known.collect();
    let is_selected: Vec<_> = known.iter().map(|(key, _)| self.selection(key.0).is_some()).collect();
    for ((key, known), is_selected) in known.into_iter().zip(is_selected) {
      match self.partial.last_mut() {
        Some(outer) if known.origin != FINAL || is_selected => drop(outer.known.insert(key, known)),
        _ => drop(self.known.insert(key, known)),
      }
    }
    let Some(outer) = self.partial.last_mut() else {
      self.exhaustive.extend(
        partial
          .exhaustive
          .into_iter()
          .map(|(switch, (known, _))| (switch, known)),
      );
      self
        .reachable
        .extend(partial.reachable.into_iter().map(|(node, (known, _))| (node, known)));
      return;
    };
    let assigned = partial.assigned.into_iter();
    outer
      .assigned
      .extend(assigned.map(|(node, (ty, origin))| (node, (ty, change(origin)))));
    let exhaustive = partial.exhaustive.into_iter();
    outer
      .exhaustive
      .extend(exhaustive.map(|(switch, (known, origin))| (switch, (known, change(origin)))));
    let reachable = partial.reachable.into_iter();
    outer
      .reachable
      .extend(reachable.map(|(node, (known, origin))| (node, (known, change(origin)))));
  }
}

/// A clause of a `switch` statement.
enum Clause {
  Case(Option<Type>),
  Default,
}

/// What an assignment does with a variable.
enum Effect {
  /// The new value depends on the previous one.
  Change,
  None,
  Set(FlowType),
}

impl<'a> Symbols<'a> {
  /// Read something, and find out whether the result depends on an unfinished loop or comparison.
  pub(super) fn track<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> (T, usize) {
    let outer = self.flow_types.origin.take();
    let assumed = std::mem::replace(&mut self.inference.assumed, FINAL);
    let value = read(self);
    self.inference.last_assumed = self.inference.assumed;
    self.inference.assumed = assumed.min(self.inference.last_assumed);
    let origin = std::mem::replace(&mut self.flow_types.origin, outer).unwrap_or(FINAL);
    self.flow_types.depend(origin);
    (value, origin)
  }

  /// The value of an assignment in a `finally` block of which only some paths count. Otherwise, returns the function that reads it.
  pub(super) fn selected_value<R: FnOnce(&mut Self) -> Option<Type>>(
    &mut self,
    node: Node,
    read: R,
  ) -> Result<Option<Type>, R> {
    let Some(level) = self.flow_types.selection(node).map(|selection| selection.level) else {
      return Err(read);
    };
    let mut partial = self.flow_types.partial[level..].iter().rev();
    if let Some((ty, origin)) = partial.find_map(|partial| partial.assigned.get(&node)).cloned() {
      self.flow_types.depend(origin);
      return Ok(ty);
    }
    let (ty, origin) = self.track(read);
    if let Some(partial) = self.flow_types.partial.last_mut() {
      partial.assigned.insert(node, (ty.clone(), origin));
    }
    Ok(ty)
  }

  /// The type of a variable or its member at the position with this address. `name` is given for a variable.
  pub(super) fn narrowed(
    &mut self,
    reference: &Reference,
    declared: Option<Type>,
    address: usize,
    name: Option<&Ident>,
  ) -> Option<Type> {
    let without_auto = |ty: Option<Type>| match ty {
      Some(Type::Auto) => Some(Type::Any),
      ty => ty,
    };
    let node = self.flow.positions.get(&address).copied().unwrap_or(UNREACHABLE);
    let (id, path) = reference;
    let kind = self.variable_of(id).map(|variable| variable.kind);
    if node == UNREACHABLE || (path.is_empty() && kind.is_none()) {
      return without_auto(declared);
    }
    let mut container = self.flow.steps[node].container;
    let declaring = self.flow.declared_in.get(id).copied();
    let is_outer = declaring.is_some_and(|declaring| declaring != container);
    if let Some(name) = name {
      let is_stable = match kind {
        Some(VariableKind::Const) => true,
        Some(VariableKind::Local) => {
          let last = self.inference.last_assignments.get(id);
          last.is_none_or(|last| *last < name.span.lo)
        }
        _ => false,
      };
      while is_stable && Some(container) != declaring && self.flow.containers[container].outer.is_some() {
        container = self.flow.containers[container].parent;
      }
    }
    let initial = match &declared {
      Some(Type::Auto) if is_outer => Some(Type::Any),
      Some(Type::Auto) => Some(Type::fixed(Literal::Undefined)),
      declared => declared.clone(),
    };
    let query = Query {
      index: self.flow_types.index(reference),
      reference: reference.clone(),
      declared,
      initial,
      container,
    };
    let flow = self.type_at(&query, node);
    without_auto(if flow.is_unreachable { query.declared } else { flow.ty })
  }

  fn type_at(&mut self, query: &Query, node: Node) -> FlowType {
    self
      .nested(|symbols| Some(symbols.trace(query, node)))
      .unwrap_or(FlowType::new(None))
  }

  /// The last step before a position that can affect a variable. Many positions can follow each other without one.
  fn last_step(&mut self, query: &Query, mut node: Node) -> Node {
    let mut passed = vec![];
    while let Some(previous) = match self.flow_types.skipped.get(&(node, query.index)) {
      Some(known) => Some(*known),
      None => self.flow.previous(node, &query.reference),
    } {
      passed.push(node);
      node = previous;
    }
    if passed.len() > 1 {
      // Some of them are enough to find the way again.
      let passed = passed.into_iter().step_by(SKIPPED_STEPS);
      let passed = passed.map(|passed| ((passed, query.index), node));
      self.flow_types.skipped.extend(passed);
    }
    node
  }

  /// Go back to a position with a known type, and then follow the steps in the order of execution. So the length of the program does not matter for the depth of the calls.
  fn trace(&mut self, query: &Query, node: Node) -> FlowType {
    self.track(|symbols| symbols.follow_back(query, node)).0
  }

  fn follow_back(&mut self, query: &Query, mut node: Node) -> FlowType {
    let mut steps = vec![];
    let mut flow = loop {
      node = self.last_step(query, node);
      if let Some(flow) = self.flow_types.find(node, query) {
        break flow;
      }
      if !self.spend_step() {
        return FlowType::new(None);
      }
      let step = &self.flow.steps[node];
      let before = step.before;
      match &step.event {
        Event::Assignment { .. } => match self.assignment_effect(query, node) {
          Effect::Change => steps.push(node),
          Effect::None => {}
          Effect::Set(flow) => {
            self.flow_types.store(node, query, &flow);
            break flow;
          }
        },
        Event::Loop(_) => {
          let mut loops = self.flow_types.loops.iter();
          if let Some(index) = loops.position(|known| known.node == node && known.reference == query.index) {
            let ty = self.flow_types.loops[index].ty.clone();
            self.flow_types.depend(index);
            break FlowType::new(ty);
          }
          steps.push(node);
        }
        Event::Start => {
          let container = &self.flow.containers[step.container];
          match container.outer {
            Some(outer) if step.container != query.container && query.reference.1.is_empty() => {
              node = outer;
              continue;
            }
            _ => break FlowType::new(query.initial.clone()),
          }
        }
        Event::Unreachable => break FlowType::new(query.declared.clone()),
        _ => steps.push(node),
      }
      node = before;
    };
    while let Some(node) = steps.pop() {
      if !self.spend_step() {
        return FlowType::new(None);
      }
      flow = self.follow(query, node, flow);
      self.flow_types.store(node, query, &flow);
    }
    flow
  }

  /// Count a step. Without this limit, dependent variables in nested loops and `finally` blocks could take very long.
  fn spend_step(&mut self) -> bool {
    match self.flow_types.work.checked_sub(1) {
      Some(work) => self.flow_types.work = work,
      None => self.inference.set_too_deep(),
    }
    self.flow_types.work > 0
  }

  /// The type after a step. For a branch, the given type is the one before the whole statement.
  fn follow(&mut self, query: &Query, node: Node, flow: FlowType) -> FlowType {
    let step = &self.flow.steps[node];
    let block = step.block;
    match step.event.clone() {
      Event::Assignment { .. } => {
        let ty = flow.ty.as_ref().map(Type::base);
        flow.with(ty)
      }
      Event::Branch(paths) => {
        let paths = match self.flow_types.selection(node) {
          Some(selection) if selection.label == node => selection.paths.clone(),
          _ => paths,
        };
        self.join(query, paths)
      }
      Event::Call(call, function) => self.after_call(query, block, call, function, flow),
      Event::Condition {
        test,
        holds,
        is_presence,
      } => {
        if flow.ty.as_ref().is_some_and(Type::is_never) {
          return flow;
        }
        let ty = flow.ty.clone();
        let ty = match test {
          Test::Assign(assign) => {
            let ty = self.narrow(query, ty, block, &assign.right, holds, 0);
            self.narrow_target(query, ty, block, &assign.left, holds, false)
          }
          Test::Expr(expr) if is_presence => self.narrow_presence(query, ty, block, expr, holds),
          Test::Expr(expr) => self.narrow(query, ty, block, expr, holds, 0),
          Test::Target(target) => {
            let reference = self.target_reference(block, target);
            narrow_reference(query, reference, ty, holds, is_presence)
          }
        };
        flow.with(ty)
      }
      Event::Loop(paths) => self.repeat(query, node, &paths, flow),
      Event::Reduced { label, paths, end } => {
        let level = self.flow_types.partial.len();
        self.flow_types.selections.push(Selection {
          label,
          end,
          paths,
          level,
        });
        self.flow_types.partial.push(Partial::default());
        let flow = self.type_at(query, end);
        // The results outside of the block still count.
        let partial = self.flow_types.partial.pop();
        let selection = self.flow_types.selections.pop();
        if let (Some(mut partial), Some(Selection { label, end, .. })) = (partial, selection) {
          partial.known.retain(|(node, _), _| !(label..=end).contains(node));
          partial.assigned.retain(|node, _| !(label..=end).contains(node));
          self.flow_types.finish(partial, FINAL);
        }
        flow
      }
      Event::Switch { switch, clauses } => {
        let ty = self.narrow_switch(query, flow.ty.clone(), switch, clauses);
        flow.with(ty)
      }
      Event::Start | Event::Unreachable => flow,
    }
  }

  fn join(&mut self, query: &Query, paths: Paths) -> FlowType {
    let mut nodes = paths.nodes;
    for thrown in paths.thrown {
      nodes.extend(self.flow.thrown[thrown].get(&query.reference.0).into_iter().flatten());
    }
    let mut types: Vec<Option<Type>> = vec![];
    let mut unmatched = None;
    let mut is_unreachable = true;
    for node in nodes {
      if let Event::Switch { switch, clauses } = &self.flow.steps[node].event
        && clauses.is_empty()
      {
        unmatched = Some((node, *switch));
        continue;
      }
      let flow = self.type_at(query, node);
      if flow.is_unreachable {
        continue;
      }
      is_unreachable = false;
      if flow.ty == query.declared && query.declared == query.initial {
        return flow;
      }
      types.push(flow.ty);
    }
    if let Some((node, switch)) = unmatched {
      let flow = self.type_at(query, node);
      let is_new = !flow.ty.as_ref().is_some_and(Type::is_never) && !types.contains(&flow.ty);
      if is_new && !flow.is_unreachable {
        match self.is_exhaustive(switch) {
          Some(true) => {}
          Some(false) => types.push(flow.ty),
          None => types.push(None),
        }
      }
      is_unreachable = false;
    }
    if is_unreachable {
      return FlowType::unreachable();
    }
    FlowType::new(Type::union(types))
  }

  fn repeat(&mut self, query: &Query, node: Node, paths: &[Node], first: FlowType) -> FlowType {
    if first.ty == query.declared {
      return first;
    }
    let key = (node, query.index);
    let is_selected = self.flow_types.selection(node).is_some();
    // Go on with the result of the last round.
    let mut ty = match self.flow_types.started.get(&key) {
      Some(known) if !is_selected => Type::union([first.ty.clone(), known.clone()]),
      _ => first.ty.clone(),
    };
    let index = self.flow_types.loops.len();
    self.flow_types.loops.push(Loop {
      node,
      reference: query.index,
      ty: ty.clone(),
    });
    self.flow_types.partial.push(Partial::default());
    let start = self.inference.unsettled_count();
    let mut has_changed = std::mem::take(&mut self.flow_types.has_changed);
    let outer = self.flow_types.origin;
    let mut is_first_round = true;
    let origin = loop {
      let paths = if is_first_round { &paths[1..] } else { paths };
      is_first_round = false;
      let (next, origin) = self.track(|symbols| {
        let mut types = vec![ty.clone()];
        for path in paths {
          let flow = symbols.type_at(query, *path);
          if !flow.is_unreachable {
            types.push(flow.ty);
          }
        }
        Type::union(types)
      });
      self.flow_types.has_changed |= next != ty;
      ty = next;
      self.flow_types.loops[index].ty = ty.clone();
      if origin < index {
        // An outer loop decides whether there is another round.
        has_changed |= self.flow_types.has_changed;
        if !is_selected {
          self.flow_types.started.insert(key, ty.clone());
        }
        break origin;
      }
      if origin == FINAL || !self.flow_types.has_changed {
        break FINAL;
      }
      self.flow_types.has_changed = false;
      self.inference.forget(start);
      if let Some(partial) = self.flow_types.partial.last_mut() {
        *partial = Partial::default();
      }
    };
    self.flow_types.has_changed = has_changed;
    // The result no longer depends on this loop itself.
    self.flow_types.origin = outer;
    self.flow_types.depend(origin);
    self.flow_types.loops.pop();
    self.inference.settle(start, origin);
    if let Some(partial) = self.flow_types.partial.pop() {
      self.flow_types.finish(partial, origin);
    }
    first.with(ty)
  }

  fn assignment_effect(&mut self, query: &Query, node: Node) -> Effect {
    let Some((id, path)) = self.place(node) else {
      return Effect::None;
    };
    let (query_id, query_path) = &query.reference;
    if id != *query_id || !query_path.starts_with(&path) {
      return Effect::None;
    }
    if !self.is_reachable(node) {
      return Effect::Set(FlowType::unreachable());
    }
    // An assignment to an object also replaces its members.
    if path.len() < query_path.len() {
      return Effect::Set(FlowType::new(query.declared.clone()));
    }
    let Event::Assignment { value, .. } = self.flow.steps[node].event else {
      return Effect::None;
    };
    if matches!(value, Assigned::Compound) {
      return Effect::Change;
    }
    Effect::Set(FlowType::new(match &query.declared {
      Some(Type::Auto) => self.written_type(node).map(Type::widen),
      Some(declared @ (Type::Enum(_) | Type::Union(_))) => {
        let value = self.written_type(node);
        value.and_then(|value| self.reduce(declared, &value))
      }
      // Only a union can get narrower.
      declared => declared.clone(),
    }))
  }

  /// The members of a declared type that a value can have.
  fn reduce(&mut self, declared: &Type, value: &Type) -> Option<Type> {
    if value.is_never() {
      return Some(value.clone());
    }
    if value.is_any() {
      return Some(declared.clone());
    }
    let values = self.expand(value);
    let members = self.expand(declared);
    let count = members.len();
    let mut accepted = vec![];
    for member in members {
      if values
        .iter()
        .any(|value| self.is_assignable(value, &member) != Some(false))
      {
        accepted.push(member);
      }
    }
    if accepted.is_empty() || accepted.len() == count {
      return Some(declared.clone());
    }
    Type::union(accepted.into_iter().map(|ty| Some(ty.fix())))
  }

  /// The type of the value that an assignment writes.
  pub(super) fn written_type(&mut self, node: Node) -> Option<Type> {
    let Event::Assignment { target, value } = self.flow.steps[node].event.clone() else {
      return None;
    };
    match (target, value) {
      (Place::Id(id), Assigned::Declared) => self.initial(&id),
      (Place::Id(id), value) => {
        let expected = self.declared(&id);
        self.assigned_type(node, value, expected)
      }
      (_, value) => {
        let expected = self.place(node).and_then(|(id, path)| {
          let mut ty = self.declared(&id)?;
          for name in path {
            ty = self.member(&ty, &name)?;
          }
          Some(ty)
        });
        self.assigned_type(node, value, expected)
      }
    }
  }

  /// The variable or the member that an assignment writes.
  fn place(&mut self, node: Node) -> Option<Reference> {
    let step = &self.flow.steps[node];
    let block = step.block;
    let Event::Assignment { target, .. } = &step.event else {
      return None;
    };
    match target.clone() {
      Place::Expr(expr) => self.reference(block, expr),
      Place::Id(id) => Some((id, vec![])),
      Place::Member(member) => self.member_reference(block, member),
    }
  }

  /// The variable or its member that an expression reads or writes.
  fn reference(&mut self, block: usize, expr: &'a Expr) -> Option<Reference> {
    match reference_expr(expr) {
      Expr::Ident(id) => Some((self.binding(block, id)?, vec![])),
      Expr::Member(member) => self.member_reference(block, member),
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Member(member) => self.member_reference(block, member),
        OptChainBase::Call(_) => None,
      },
      _ => None,
    }
  }

  fn member_reference(&mut self, block: usize, mut member: &'a MemberExpr) -> Option<Reference> {
    let mut path = vec![];
    loop {
      path.push(self.accessed_name(block, member)?);
      member = match reference_expr(&member.obj) {
        Expr::Ident(id) => {
          path.reverse();
          return Some((self.binding(block, id)?, path));
        }
        Expr::Member(member) => member,
        Expr::OptChain(chain) => match &*chain.base {
          OptChainBase::Member(member) => member,
          OptChainBase::Call(_) => return None,
        },
        _ => return None,
      };
    }
  }

  /// The name of a member if it is the same for each access: a literal, a constant or the member of an enum.
  fn accessed_name(&mut self, block: usize, member: &'a MemberExpr) -> Option<Atom> {
    match &member.prop {
      MemberProp::Computed(key) => match computed_name(&key.expr) {
        MemberName::Known(name) => Some(name),
        MemberName::Entity(expr) => {
          let is_constant = match expr {
            Expr::Ident(id) => {
              let id = self.binding(block, id)?;
              self.variable_of(&id)?.kind == VariableKind::Const
            }
            _ => true,
          };
          match self.expression_type(block, expr)? {
            Type::Literal(value, _) if is_constant => value.name(),
            _ => None,
          }
        }
        MemberName::Other => None,
      },
      MemberProp::Ident(name) => Some(name.sym.clone()),
      MemberProp::PrivateName(_) => None,
    }
  }

  fn target_reference(&mut self, block: usize, target: &'a SimpleAssignTarget) -> Option<Reference> {
    match target {
      SimpleAssignTarget::Ident(id) => Some((self.binding(block, id)?, vec![])),
      SimpleAssignTarget::Member(member) => self.member_reference(block, member),
      SimpleAssignTarget::Paren(e) => self.reference(block, &e.expr),
      SimpleAssignTarget::TsNonNull(e) => self.reference(block, &e.expr),
      _ => None,
    }
  }

  /// Whether an expression has the value of the variable, also as an assignment or the end of a sequence.
  fn matches(&mut self, query: &Query, block: usize, mut expr: &'a Expr) -> bool {
    let reference = loop {
      expr = match reference_expr(expr) {
        Expr::Assign(assign) => match &assign.left {
          AssignTarget::Simple(target) if assign.op == AssignOp::Assign || is_logical_assignment(assign.op) => {
            break self.target_reference(block, target);
          }
          _ => break None,
        },
        Expr::Seq(seq) => match seq.exprs.last() {
          Some(expr) => expr,
          None => break None,
        },
        expr => break self.reference(block, expr),
      };
    };
    reference.is_some_and(|reference| reference == query.reference)
  }

  /// Whether an optional chain such as `a?.b` can only have a value if the variable is not nullish.
  fn is_in_chain(&mut self, query: &Query, block: usize, mut expr: &'a Expr) -> bool {
    while let Expr::OptChain(chain) = reference_expr(expr) {
      expr = match &*chain.base {
        OptChainBase::Call(call) => &call.callee,
        OptChainBase::Member(member) => &member.obj,
      };
      if self.matches(query, block, expr) {
        return true;
      }
    }
    false
  }

  /// What a condition tells about a variable if it holds or if it does not.
  fn narrow(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    let known = ty.clone();
    self
      .nested(|symbols| Some(symbols.nested_narrow(query, ty, block, expr, holds, depth)))
      .unwrap_or(if known.as_ref().is_some_and(Type::is_never) {
        known
      } else {
        None
      })
  }

  fn nested_narrow(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    match expr {
      Expr::Assign(assign) if assign.op == AssignOp::Assign => {
        let ty = self.narrow(query, ty, block, &assign.right, holds, depth);
        self.narrow_target(query, ty, block, &assign.left, holds, false)
      }
      Expr::Bin(bin) => self.narrow_binary(query, ty, block, bin, holds, depth),
      Expr::Call(call) => self.narrow_call(query, ty, block, call, holds),
      Expr::Ident(id) => {
        if !self.matches(query, block, expr)
          && depth < MAX_ALIASES
          && let Some(id) = self.binding(block, id)
          && let Some(variable) = self.variable_of(&id).copied()
          && let (VariableKind::Const, Value::Expr(init)) = (variable.kind, variable.value)
          && variable.pat.is_ident()
          && pattern_annotation(variable.pat).is_none()
        {
          // `const isX = k === "x"` stands for its condition if `k` cannot change.
          let narrowed = self.narrow_constant(query, ty.clone(), (id, variable.block, init), holds, depth);
          if narrowed == ty {
            return self.narrow_truthiness(query, ty, block, expr, holds);
          }
          return if !query.reference.1.is_empty() {
            None
          } else if self.is_constant(&query.reference.0) {
            narrowed
          } else {
            ty
          };
        }
        self.narrow_truthiness(query, ty, block, expr, holds)
      }
      Expr::Member(_) | Expr::OptChain(_) => self.narrow_truthiness(query, ty, block, expr, holds),
      Expr::Paren(e) => self.narrow(query, ty, block, &e.expr, holds, depth),
      Expr::Seq(seq) => match seq.exprs.last() {
        Some(expr) => self.narrow(query, ty, block, expr, holds, depth),
        None => ty,
      },
      Expr::TsNonNull(e) => self.narrow(query, ty, block, &e.expr, holds, depth),
      Expr::TsSatisfies(e) => self.narrow(query, ty, block, &e.expr, holds, depth),
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Bang, arg, ..
      }) => self.narrow(query, ty, block, arg, !holds, depth),
      _ => ty,
    }
  }

  /// Read the value of a constant once for the same variable, because others can use it many times.
  fn narrow_constant(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    (id, block, init): (Id, usize, &'a Expr),
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    let test = (id, query.index, query.declared.clone(), ty.clone(), holds, depth);
    let types = &self.flow_types;
    if let Some((known, origin)) = types
      .constants
      .get(&test)
      .or_else(|| types.partial_constants.get(&test))
      .cloned()
    {
      self.flow_types.depend(origin);
      return known;
    }
    let outer = (depth == 0).then(|| std::mem::take(&mut self.flow_types.partial_constants));
    let (narrowed, origin) = self.track(|symbols| symbols.narrow(query, ty, block, init, holds, depth + 1));
    let types = &mut self.flow_types;
    let known = (narrowed.clone(), origin);
    if origin == FINAL && types.selections.is_empty() {
      types.constants.insert(test, known);
    } else {
      types.partial_constants.insert(test, known);
    }
    if let Some(outer) = outer {
      types.partial_constants = outer;
    }
    narrowed
  }

  /// Whether nothing assigns a variable after its declaration.
  fn is_constant(&self, id: &Id) -> bool {
    match self.variable_of(id).map(|variable| variable.kind) {
      Some(VariableKind::Const) => true,
      Some(VariableKind::Local) => !self.inference.last_assignments.contains_key(id),
      _ => false,
    }
  }

  fn narrow_target(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    target: &'a AssignTarget,
    holds: bool,
    is_presence: bool,
  ) -> Option<Type> {
    let AssignTarget::Simple(target) = target else {
      return ty;
    };
    let reference = self.target_reference(block, target);
    narrow_reference(query, reference, ty, holds, is_presence)
  }

  fn narrow_presence(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
  ) -> Option<Type> {
    if self.matches(query, block, expr) {
      return narrow_reference(query, Some(query.reference.clone()), ty, holds, true);
    }
    if holds && self.is_in_chain(query, block, expr) {
      return ty.map(|ty| ty.without_nullish());
    }
    match self.discriminant(query, &ty, block, expr) {
      Some(name) => self.narrow_property(ty, &name, |_, ty| {
        Some(if holds {
          ty.without_nullish()
        } else {
          ty.without(|ty| !ty.is_nullish())
        })
      }),
      None => ty,
    }
  }

  fn narrow_truthiness(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
  ) -> Option<Type> {
    if self.matches(query, block, expr) {
      let members = self.expand(&ty?);
      return Some(Type::from_members(members).with_truthiness(holds));
    }
    let ty = if holds && self.is_in_chain(query, block, expr) {
      ty.map(|ty| ty.without_nullish())
    } else {
      ty
    };
    match self.discriminant(query, &ty, block, expr) {
      Some(name) => self.narrow_property(ty, &name, |_, ty| Some(ty.with_truthiness(holds))),
      None => ty,
    }
  }

  /// The property that a condition tests and that tells the members of a union apart.
  fn discriminant(&mut self, query: &Query, ty: &Option<Type>, block: usize, expr: &'a Expr) -> Option<Atom> {
    let has_members = |ty: &Option<Type>| ty.as_ref().is_some_and(|ty| ty.members().len() > 1);
    if !has_members(ty) && !has_members(&query.declared) {
      return None;
    }
    let object = |symbols: &mut Self, block, expr: &'a Expr| {
      let member = match reference_expr(expr) {
        Expr::Member(member) => member,
        Expr::OptChain(chain) => chain.base.as_member()?,
        _ => return None,
      };
      if !symbols.matches(query, block, &member.obj) {
        return None;
      }
      symbols.accessed_name(block, member)
    };
    if let Some(name) = object(self, block, expr) {
      return Some(name);
    }
    // A constant can hold the property.
    let Expr::Ident(id) = reference_expr(expr) else {
      return None;
    };
    let id = self.binding(block, id)?;
    let variable = *self.variable_of(&id)?;
    let (VariableKind::Const, Value::Expr(init), None) =
      (variable.kind, variable.value, pattern_annotation(variable.pat))
    else {
      return None;
    };
    match variable.pat {
      Pat::Ident(_) => object(self, variable.block, init),
      Pat::Object(pat) if self.matches(query, variable.block, init) => pat.props.iter().find_map(|prop| match prop {
        ObjectPatProp::Assign(assign) if assign.value.is_none() && assign.key.to_id() == id => {
          Some(assign.key.sym.clone())
        }
        ObjectPatProp::KeyValue(KeyValuePatProp { key, value })
          if matches!(&**value, Pat::Ident(name) if name.to_id() == id) =>
        {
          match crate::symbols::member_name(key) {
            MemberName::Known(name) => Some(name),
            _ => None,
          }
        }
        _ => None,
      }),
      _ => None,
    }
  }

  /// Keep the members of a union whose property can have the narrowed type.
  fn narrow_property(
    &mut self,
    ty: Option<Type>,
    name: &Atom,
    narrow: impl FnOnce(&mut Self, Type) -> Option<Type>,
  ) -> Option<Type> {
    let ty = ty?;
    let mut properties = vec![];
    for member in ty.members() {
      properties.push(if member.is_nullish() {
        Type::fixed(Literal::Undefined)
      } else {
        self.member(member, name)?
      });
    }
    let all = Type::union(properties.iter().cloned().map(Some))?;
    let is_uniform = properties.iter().all(|property| property.is_same(&properties[0]));
    let has_unit = properties.iter().any(|ty| self.expand(ty).iter().any(Type::is_unit));
    if is_uniform || !has_unit {
      return Some(ty);
    }
    let narrowed = narrow(self, all)?;
    let mut members = vec![];
    for (member, property) in ty.members().iter().zip(&properties) {
      if self.is_comparable(&narrowed, property) {
        members.push(member.clone());
      }
    }
    Some(Type::from_members(members))
  }

  fn narrow_binary(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    bin: &'a BinExpr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    match bin.op {
      BinaryOp::EqEq | BinaryOp::EqEqEq | BinaryOp::NotEq | BinaryOp::NotEqEq => {
        let holds = holds == matches!(bin.op, BinaryOp::EqEq | BinaryOp::EqEqEq);
        self.narrow_equality(query, ty, block, bin, holds, depth)
      }
      BinaryOp::In => {
        if !self.matches(query, block, &bin.right) {
          return ty;
        }
        let name = match self.expression_type(block, &bin.left)? {
          Type::Literal(value, _) => value.name()?,
          _ => return ty,
        };
        let mut members = vec![];
        for member in ty?.members() {
          let property = match member {
            Type::Object(scope) => self.find_property(*scope, &name),
            _ => return None,
          };
          let is_kept = match property {
            Property::Known(ty) => holds || ty.members().iter().any(Type::is_undefined),
            Property::Missing => !holds,
            Property::Unknown => return None,
          };
          if is_kept {
            members.push(member.clone());
          }
        }
        Some(Type::from_members(members))
      }
      BinaryOp::InstanceOf => {
        if !self.matches(query, block, &bin.left) {
          return ty;
        }
        let ty = ty?;
        let has_objects = |ty: &Type| {
          !matches!(
            ty.plain(),
            Type::BigInt | Type::Literal(..) | Type::Number | Type::String | Type::Template(_)
          )
        };
        if ty.members().iter().any(has_objects) {
          return None;
        }
        Some(if holds { Type::never() } else { ty })
      }
      BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
        // The operands of a condition have steps of their own. This is the value of a constant.
        let left = self.narrow(query, ty.clone(), block, &bin.left, holds, depth);
        if holds == (bin.op == BinaryOp::LogicalAnd) {
          return self.narrow(query, left, block, &bin.right, holds, depth);
        }
        let right = self.narrow(query, ty, block, &bin.right, holds, depth);
        Type::union([left, right])
      }
      _ => ty,
    }
  }

  /// The operands are equal if `holds`, also for `!=` and `!==`.
  fn narrow_equality(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    bin: &'a BinExpr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    let (left, right) = (bin.left.unwrap_parens(), bin.right.unwrap_parens());
    let is_strict = matches!(bin.op, BinaryOp::EqEqEq | BinaryOp::NotEqEq);
    for (operand, value) in [(left, right), (right, left)] {
      if let Expr::Unary(UnaryExpr {
        op: UnaryOp::TypeOf,
        arg,
        ..
      }) = operand
        && let MemberName::Known(name) = computed_name(value)
        && !matches!(value, Expr::Lit(Lit::Num(_)))
      {
        if self.matches(query, block, arg) {
          return self.narrow_type_name(ty, &name, holds);
        }
        let ty = if holds == (name != "undefined") && self.is_in_chain(query, block, arg) {
          ty.map(|ty| ty.without_nullish())
        } else {
          ty
        };
        return match self.discriminant(query, &ty, block, arg) {
          Some(property) => self.narrow_property(ty, &property, |symbols, ty| {
            symbols.narrow_type_name(Some(ty), &name, holds)
          }),
          None => ty,
        };
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if self.matches(query, block, operand) {
        let value = self.expression_type(block, value);
        return self.narrow_value(ty, value, holds, is_strict);
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if self.is_in_chain(query, block, operand) {
        // Only a value of its own can be equal to an optional chain that ends early.
        let value = self.expression_type(block, value)?;
        let is_missing = |ty: &Type| ty.is_undefined() || (!is_strict && ty.is_nullish());
        let has_missing = value.members().iter().any(|ty| is_missing(ty) || ty.is_any());
        if (holds && !has_missing) || (!holds && value.members().iter().all(is_missing)) {
          return ty.map(|ty| ty.without_nullish());
        }
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if let Some(name) = self.discriminant(query, &ty, block, operand) {
        let value = self.expression_type(block, value);
        return self.narrow_property(ty, &name, |symbols, ty| {
          symbols.narrow_value(Some(ty), value, holds, is_strict)
        });
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if let Expr::Lit(Lit::Bool(value)) = value
        && !matches!(operand, Expr::Member(_) | Expr::OptChain(_))
      {
        return self.narrow(query, ty, block, operand, holds == value.value, depth);
      }
    }
    ty
  }

  /// Whether two types can have the same value. A type that is not known can.
  fn is_comparable(&mut self, left: &Type, right: &Type) -> bool {
    if left.is_never() || right.is_never() {
      return true;
    }
    let (left, right) = (self.expand(left), self.expand(right));
    left.iter().any(|left| {
      right.iter().any(|right| match (left.plain(), right.plain()) {
        (Type::Literal(a, x), Type::Literal(b, y)) => {
          a.is_comparable(b) && (x.owner().is_none() || y.owner().is_none() || x.owner() == y.owner())
        }
        (Type::Template(_), Type::Literal(value, _)) | (Type::Literal(value, _), Type::Template(_)) => {
          value.is_string()
        }
        (Type::Literal(value, _), ty) | (ty, Type::Literal(value, _))
          if matches!(ty, Type::BigInt | Type::Number | Type::String) =>
        {
          match ty {
            Type::BigInt => matches!(value, Literal::BigInt(_)),
            Type::Number => value.is_number(),
            _ => value.is_string(),
          }
        }
        (
          Type::BigInt
          | Type::Function(_)
          | Type::Literal(..)
          | Type::Number
          | Type::Object(_)
          | Type::String
          | Type::Template(_),
          Type::BigInt | Type::Literal(..) | Type::Number | Type::String | Type::Template(_),
        )
        | (
          Type::BigInt | Type::Literal(..) | Type::Number | Type::String | Type::Template(_),
          Type::Function(_) | Type::Object(_),
        ) => left.base().is_same(&right.base()),
        _ => true,
      })
    })
  }

  /// The members of a type that can be equal to a value, or that can differ from it.
  fn narrow_value(&mut self, ty: Option<Type>, value: Option<Type>, holds: bool, is_strict: bool) -> Option<Type> {
    let Some(ty) = ty else {
      // Only a string or a union with this value can be compared to it.
      return value.filter(|value| holds && value.is_unit());
    };
    if ty.is_any() || ty.is_never() {
      return Some(ty);
    }
    let value = value?;
    if value.is_nullish() {
      if ty == Type::Unknown {
        return Some(if holds { value } else { ty });
      }
      let is_undefined = value.is_undefined();
      let is_equal = |ty: &Type| match is_strict {
        true if is_undefined => ty.is_undefined(),
        true => ty.is_same(&value),
        false => ty.is_nullish(),
      };
      return Some(
        ty.without(|ty| is_equal(ty) != holds && ty.is_nullish() || (holds && !ty.is_nullish() && *ty != Type::Other)),
      );
    }
    let members = self.expand(&ty);
    if !holds {
      if !value.is_unit() {
        return Some(ty);
      }
      let mut different = vec![];
      for member in members {
        if !(member.is_unit() && self.is_comparable(&member, &value)) {
          different.push(member);
        }
      }
      return Some(Type::from_members(different));
    }
    if ty == Type::Unknown {
      return is_strict.then_some(value);
    }
    let mut equal = vec![];
    for member in members {
      if self.is_comparable(&member, &value) || (!is_strict && !member.is_nullish() && !member.is_unit()) {
        equal.push(member);
      }
    }
    self.with_literals(Type::from_members(equal), &value)
  }

  /// `string` and `number` become the literal types of the same kind in another type.
  fn with_literals(&mut self, ty: Type, literals: &Type) -> Option<Type> {
    let literals = self.expand(literals);
    let types = ty.members().iter().map(|ty| {
      let is_kind = |literal: &&Type| match ty {
        Type::BigInt => matches!(literal, Type::BigInt | Type::Literal(Literal::BigInt(_), _)),
        Type::Number => match literal {
          Type::Literal(value, _) => value.is_number(),
          literal => **literal == Type::Number,
        },
        Type::String => matches!(
          literal,
          Type::Literal(Literal::String(_), _) | Type::String | Type::Template(_)
        ),
        _ => false,
      };
      let same: Vec<_> = literals.iter().filter(is_kind).cloned().collect();
      Some(if same.is_empty() {
        ty.clone()
      } else {
        Type::from_members(same)
      })
    });
    Type::union(types)
  }

  /// The members of a type for which `typeof` gives this name, or another one.
  fn narrow_type_name(&mut self, ty: Option<Type>, name: &str, holds: bool) -> Option<Type> {
    // The type of all values with this name.
    let named = match name {
      "bigint" => Type::BigInt,
      "boolean" => Type::boolean(),
      "number" => Type::Number,
      "object" => Type::NonPrimitive,
      "string" => Type::String,
      "symbol" => Type::Symbol,
      "undefined" => Type::fixed(Literal::Undefined),
      _ => Type::Other,
    };
    let mut members = vec![];
    for ty in self.expand(&ty?) {
      let plain = match ty.plain() {
        Type::Branded(primitive, _) => primitive,
        plain => plain,
      };
      let known = match plain {
        Type::Function(_) => "function",
        Type::Global(_) | Type::Library(_) => return None,
        Type::Literal(value, _) => value.type_name(),
        Type::BigInt => "bigint",
        Type::Number => "number",
        Type::String | Type::Template(_) => "string",
        Type::Symbol | Type::Unique(_) => "symbol",
        Type::Any | Type::Unknown if holds => return Some(if name == "object" { Type::Other } else { named }),
        Type::Parameter(_) => return None,
        Type::Other if !matches!(name, "bigint" | "boolean" | "number" | "string") => {
          members.push(ty);
          continue;
        }
        Type::Object(scope) if self.inference.is_callable(*scope) => "function",
        Type::Object(scope) if holds => {
          // A value that is no object can have all members of the type, too, e.g. for `{}` or `{ length: number }`.
          match name {
            "function" if self.has_other_members(*scope)? => {}
            "function" => members.push(ty),
            "object" if !self.is_empty_object(*scope) => members.push(ty),
            _ if self.is_assignable(&named, plain)? => members.push(named.clone()),
            _ => {}
          }
          continue;
        }
        Type::NonPrimitive if matches!(name, "function" | "object") => {
          members.push(ty);
          continue;
        }
        _ => "",
      };
      if (known == name) == holds {
        members.push(ty);
      }
    }
    Type::union(members.into_iter().map(Some))
  }

  /// Whether an object has a member that no function has.
  fn has_other_members(&mut self, scope: usize) -> Option<bool> {
    let keys = self.all_keys(scope)?;
    let is_other = |name: &Atom| !super::library::is_function_member(name) && !self.is_optional(scope, name);
    Some(!keys.lists.is_empty() || keys.names.iter().any(is_other))
  }

  fn narrow_call(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    call: &'a CallExpr,
    holds: bool,
  ) -> Option<Type> {
    let Callee::Expr(callee) = &call.callee else {
      return ty;
    };
    let mut index = None;
    for (position, arg) in call.args.iter().enumerate() {
      if self.matches(query, block, &arg.expr) {
        index = Some(position);
        break;
      }
    }
    let Some(index) = index else { return ty };
    match self.expression_type(block, callee) {
      Some(Type::Any | Type::Global(_) | Type::Literal(..) | Type::Method(..) | Type::Other | Type::String) => {
        return ty;
      }
      Some(Type::Function(_) | Type::Object(_)) => {}
      // The function can test the type of its argument.
      _ => return None,
    }
    let function = self.signature_of(block, callee)?;
    if index >= self.inference.functions[function].params.len() {
      return ty;
    }
    match self.tested_parameter(function, index)? {
      (_, Some(expected)) => self.narrow_to(ty, expected, holds),
      (_, None) => ty,
    }
  }

  /// The type of a parameter for which an expression is truthy, if any other value makes it falsy.
  pub(super) fn refined_type(&mut self, block: usize, id: &Id, expr: &'a Expr) -> Option<Option<Type>> {
    let reference = (id.clone(), vec![]);
    let declared = self.declared(id);
    if !self.is_constant(id) {
      return Some(None);
    }
    let query = Query {
      index: self.flow_types.index(&reference),
      reference,
      initial: declared.clone(),
      declared: declared.clone(),
      container: 0,
    };
    let truthy = self.narrow(&query, declared.clone(), block, expr, true, 0)?;
    if Some(&truthy) == declared.as_ref() {
      return Some(None);
    }
    let rest = self.narrow(&query, Some(truthy.clone()), block, expr, false, 0)?;
    Some(rest.is_never().then_some(truthy))
  }

  /// The members of a type that belong to another type, or that do not.
  pub(super) fn narrow_to(&mut self, ty: Option<Type>, expected: Type, holds: bool) -> Option<Type> {
    let Some(ty) = ty else {
      return holds.then_some(expected);
    };
    if holds && matches!(ty, Type::Any | Type::Unknown) {
      return Some(expected);
    }
    let mut members = vec![];
    for member in self.expand(&ty) {
      if let Type::Parameter(name) = &member
        && self.inference.has_constraints
      {
        // `T & "x"` only has the values of the constraint that belong to both types.
        let constraint = self.constraint_of(name)?;
        let narrowed = self.nested(|symbols| symbols.narrow_to(Some(constraint), expected.clone(), holds))?;
        if holds {
          members.extend(narrowed.members().iter().cloned());
        } else if !narrowed.is_never() {
          members.push(member);
        }
        continue;
      }
      if self.is_assignable(&member, &expected)? {
        if holds {
          members.push(member);
        }
      } else if !holds {
        members.push(member);
      } else {
        for expected in self.expand(&expected) {
          if self.is_assignable(&expected, &member)? {
            members.push(expected);
          }
        }
      }
    }
    Type::union(members.into_iter().map(Some))
  }

  /// The only signature of a function that a call refers to.
  fn signature_of(&mut self, block: usize, callee: &'a Expr) -> Option<usize> {
    let ty = self.expression_type(block, callee)?;
    match self.signatures_of(&ty, SignatureKind::Call)?.as_slice() {
      [function] => Some(*function),
      _ => None,
    }
  }

  /// A call as a statement can assert something about an argument.
  fn after_call(
    &mut self,
    query: &Query,
    block: usize,
    call: &'a CallExpr,
    function: usize,
    flow: FlowType,
  ) -> FlowType {
    let signature = &self.inference.functions[function];
    let scope = signature.block;
    let Some(TsType::TsTypePredicate(TsTypePredicate {
      param_name: TsThisTypeOrIdent::Ident(name),
      type_ann,
      ..
    })) = signature.annotation
    else {
      return flow;
    };
    let mut params = signature.params.iter();
    let index = params.position(|param| param.name.map(|name| &name.sym) == Some(&name.sym));
    let Some(arg) = index.and_then(|index| call.args.get(index)) else {
      return flow;
    };
    let ty = flow.ty.clone();
    let ty = match type_ann {
      Some(annotation) => {
        if !self.matches(query, block, &arg.expr) {
          return flow;
        }
        let expected = self.type_of(scope, &annotation.type_ann);
        expected.and_then(|expected| self.narrow_to(ty, expected, true))
      }
      None => match arg.expr.unwrap_parens() {
        Expr::Lit(Lit::Bool(value)) if !value.value => return FlowType::unreachable(),
        expr => self.narrow(query, ty, block, expr, true, 0),
      },
    };
    flow.with(ty)
  }

  fn clauses(&mut self, switch: usize) -> Rc<[Clause]> {
    if let Some(clauses) = self.flow_types.clauses.get(&switch) {
      return clauses.clone();
    }
    let (block, stmt) = (self.flow.switches[switch].block, self.flow.switches[switch].stmt);
    let (clauses, origin) = self.track(|symbols| {
      let clauses = stmt.cases.iter().map(|case| match &case.test {
        Some(test) => Clause::Case(symbols.expression_type(block, test).map(Type::fix)),
        None => Clause::Default,
      });
      clauses.collect::<Rc<[Clause]>>()
    });
    if origin == FINAL {
      self.flow_types.clauses.insert(switch, clauses.clone());
    }
    clauses
  }

  fn narrow_switch(&mut self, query: &Query, ty: Option<Type>, switch: usize, range: Range<usize>) -> Option<Type> {
    let (block, stmt) = (self.flow.switches[switch].block, self.flow.switches[switch].stmt);
    let has_default = range.is_empty() || stmt.cases[range.clone()].iter().any(|case| case.test.is_none());
    let expr = stmt.discriminant.unwrap_parens();
    if self.matches(query, block, expr) {
      return self.narrow_clauses(ty, switch, range, has_default);
    }
    match expr {
      Expr::Lit(Lit::Bool(value)) if value.value => {
        let mut ty = ty;
        let others = if has_default { range.end..stmt.cases.len() } else { 0..0 };
        for case in stmt.cases[..range.start].iter().chain(&stmt.cases[others]) {
          if let Some(test) = &case.test {
            ty = self.narrow(query, ty, block, test, false, 0);
          }
        }
        if has_default {
          return ty;
        }
        let tests = stmt.cases[range].iter().filter_map(|case| case.test.as_deref());
        let types: Vec<_> = tests
          .map(|test| self.narrow(query, ty.clone(), block, test, true, 0))
          .collect();
        Type::union(types)
      }
      Expr::Unary(UnaryExpr {
        op: UnaryOp::TypeOf,
        arg,
        ..
      }) if self.matches(query, block, arg) => {
        let Some(names) = type_names(stmt) else { return ty };
        if has_default {
          let mut ty = ty;
          for (index, name) in names.iter().enumerate() {
            if let Some(name) = name
              && !range.contains(&index)
            {
              ty = self.narrow_type_name(ty, name, false);
            }
          }
          return ty;
        }
        let types: Vec<_> = names[range]
          .iter()
          .flatten()
          .map(|name| self.narrow_type_name(ty.clone(), name, true))
          .collect();
        Type::union(types)
      }
      expr => match self.discriminant(query, &ty, block, expr) {
        Some(name) => self.narrow_property(ty, &name, |symbols, ty| {
          symbols.narrow_clauses(Some(ty), switch, range, has_default)
        }),
        None => ty,
      },
    }
  }

  /// The members of a type that some clauses accept.
  fn narrow_clauses(
    &mut self,
    ty: Option<Type>,
    switch: usize,
    range: Range<usize>,
    has_default: bool,
  ) -> Option<Type> {
    let clauses = self.clauses(switch);
    let cases = |clauses: &[Clause]| {
      let types = clauses.iter().filter_map(|clause| match clause {
        Clause::Case(ty) => Some(ty.clone()),
        Clause::Default => None,
      });
      types.collect::<Vec<_>>()
    };
    let selected = Type::union(cases(&clauses[range]))?;
    let Some(ty) = ty else {
      return (!has_default && selected.members().iter().all(Type::is_unit)).then_some(selected);
    };
    if ty == Type::Unknown && !has_default {
      return Some(selected);
    }
    if ty.is_any() {
      return Some(ty);
    }
    let members = self.expand(&ty);
    let mut accepted = vec![];
    for member in &members {
      if !selected.is_never() && self.is_comparable(&selected, member) {
        accepted.push(member.clone());
      }
    }
    let accepted = self.with_literals(Type::from_members(accepted), &selected)?;
    if !has_default {
      return Some(accepted);
    }
    let all = cases(&clauses);
    // The member of an enum has another type than a string with the same value.
    let is_listed = |ty: &Type| all.iter().flatten().any(|case| case.is_same(ty));
    if all.iter().any(Option::is_none) {
      return None;
    }
    let rest = members
      .into_iter()
      .filter(|ty| !(ty.is_unit() && is_listed(ty)))
      .map(Some);
    Type::union(std::iter::once(Some(accepted)).chain(rest))
  }

  /// Whether a clause of a `switch` statement matches each value, if that is known.
  fn is_exhaustive(&mut self, switch: usize) -> Option<bool> {
    if let Some(known) = self.flow_types.exhaustive.get(&switch) {
      return *known;
    }
    let mut partial = self.flow_types.partial.iter().rev();
    if let Some((known, origin)) = partial.find_map(|partial| partial.exhaustive.get(&switch)).copied() {
      self.flow_types.depend(origin);
      return known;
    }
    // A cycle does not make it exhaustive.
    self.flow_types.exhaustive.insert(switch, Some(false));
    let (is_exhaustive, origin) = self.track(|symbols| symbols.has_all_cases(switch));
    self.flow_types.exhaustive.remove(&switch);
    match self.flow_types.partial.last_mut() {
      Some(partial) if origin != FINAL => drop(partial.exhaustive.insert(switch, (is_exhaustive, origin))),
      _ => drop(self.flow_types.exhaustive.insert(switch, is_exhaustive)),
    }
    is_exhaustive
  }

  fn has_all_cases(&mut self, switch: usize) -> Option<bool> {
    let (block, stmt) = (self.flow.switches[switch].block, self.flow.switches[switch].stmt);
    if let Expr::Unary(UnaryExpr {
      op: UnaryOp::TypeOf,
      arg,
      ..
    }) = &*stmt.discriminant
    {
      match (type_names(stmt), self.expression_type(block, arg)) {
        (None, _) => Some(false),
        (Some(_), None) => None,
        (Some(names), Some(ty)) => {
          let mut rest = Some(ty);
          for name in names.iter().flatten() {
            rest = self.narrow_type_name(rest, name, false);
          }
          rest.map(|rest| rest.is_never())
        }
      }
    } else {
      let ty = self.expression_type(block, &stmt.discriminant);
      ty.map(|ty| self.expand(&ty)).and_then(|members| {
        if !members.iter().all(Type::is_unit) {
          return Some(false);
        }
        let clauses = self.clauses(switch);
        let mut cases = vec![];
        for clause in clauses.iter() {
          let Clause::Case(ty) = clause else { return Some(false) };
          cases.push(ty.as_ref()?);
        }
        let is_exhaustive = !cases.is_empty()
          && cases.iter().all(|ty| ty.is_unit())
          && members.iter().all(|ty| cases.iter().any(|case| case.is_same(ty)));
        Some(is_exhaustive)
      })
    }
  }

  /// Whether a path from the start of the function leads to a step.
  pub(super) fn is_reachable(&mut self, node: Node) -> bool {
    self.track(|symbols| symbols.find_reachable(node)).0
  }

  fn find_reachable(&mut self, node: Node) -> bool {
    // Go back statement by statement, so that a long program does not nest the calls.
    let mut steps = vec![];
    let mut current = node;
    let mut reachable = loop {
      if let Some(known) = self.flow_types.reachable.get(&current) {
        break *known;
      }
      let mut partial = self.flow_types.partial.iter().rev();
      if let Some((known, origin)) = partial.find_map(|partial| partial.reachable.get(&current)).copied() {
        self.flow_types.depend(origin);
        break known;
      }
      let step = &self.flow.steps[current];
      match &step.event {
        Event::Assignment { .. } | Event::Call(..) => {
          current = step.head;
          continue;
        }
        Event::Start => break true,
        Event::Unreachable => break false,
        _ => steps.push(current),
      }
      current = step.before;
    };
    while let Some(node) = steps.pop() {
      let step = &self.flow.steps[node];
      reachable = match step.event.clone() {
        Event::Branch(paths) => {
          // A statement cannot make its end reachable if its start is not.
          let mut nodes = paths.nodes.into_iter();
          reachable && nodes.any(|node| self.nested(|symbols| Some(symbols.is_reachable(node))).unwrap_or(true))
        }
        Event::Reduced { paths, end, .. } => {
          let mut nodes = paths.nodes.into_iter();
          let mut is_reachable = |node| self.nested(|symbols| Some(symbols.is_reachable(node))).unwrap_or(true);
          reachable && nodes.any(&mut is_reachable) && is_reachable(end)
        }
        Event::Switch { switch, clauses } => {
          reachable && !(clauses.is_empty() && self.is_exhaustive(switch) == Some(true))
        }
        _ => reachable,
      };
      let origin = self.flow_types.origin.unwrap_or(FINAL);
      match self.flow_types.partial.last_mut() {
        Some(partial) if origin != FINAL => drop(partial.reachable.insert(node, (reachable, origin))),
        _ => drop(self.flow_types.reachable.insert(node, reachable)),
      }
    }
    reachable
  }
}

/// The type of a variable whose own value decides a condition.
fn narrow_reference(
  query: &Query,
  reference: Option<Reference>,
  ty: Option<Type>,
  holds: bool,
  is_presence: bool,
) -> Option<Type> {
  if reference.is_none_or(|reference| reference != query.reference) {
    return ty;
  }
  let ty = ty?;
  Some(if !is_presence {
    ty.with_truthiness(holds)
  } else if holds {
    ty.without_nullish()
  } else {
    ty.without(|ty| {
      matches!(
        ty.plain(),
        Type::BigInt
          | Type::Enum(_)
          | Type::Function(_)
          | Type::Global(_)
          | Type::Library(_)
          | Type::Number
          | Type::Object(_)
          | Type::String
          | Type::Template(_)
      ) || matches!(ty, Type::Literal(value, _) if !value.is_nullish())
    })
  })
}

/// The names in `switch (typeof k)`, without the one of the default clause. Another case has no names.
fn type_names(stmt: &SwitchStmt) -> Option<Vec<Option<Atom>>> {
  let names = stmt.cases.iter().map(|case| match &case.test {
    Some(test) => match (&**test, computed_name(test)) {
      (Expr::Lit(Lit::Str(_)) | Expr::Tpl(_), MemberName::Known(name)) => Some(Some(name)),
      _ => None,
    },
    None => Some(None),
  });
  names.collect()
}
