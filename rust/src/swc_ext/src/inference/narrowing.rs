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

use super::builder::is_empty_array;
use super::declarations::{Value, VariableKind};
use super::facts::Facts;
use super::flow::{Assigned, Event, Mutation, Node, Paths, Place, Reference, Test, UNREACHABLE, reference_expr};
use super::references::{Query, private_name, this_id};
use super::types::{Literal, Origin, Type};
use crate::symbols::{MemberName, Symbols, computed_name};

/// A result that depends on no unfinished loop.
pub(super) const FINAL: usize = usize::MAX;
/// Each of these many steps without an effect remembers the last one that has an effect.
const SKIPPED_STEPS: usize = 32;

/// The type of a variable at a position.
#[derive(Clone)]
pub(super) struct FlowType {
  pub ty: Option<Type>,
  is_unreachable: bool,
}

impl FlowType {
  fn new(ty: Option<Type>) -> Self {
    Self {
      ty,
      is_unreachable: false,
    }
  }

  pub fn unreachable() -> Self {
    Self {
      ty: Some(Type::never()),
      is_unreachable: true,
    }
  }

  /// The same position with a narrower type.
  pub fn with(self, ty: Option<Type>) -> Self {
    Self { ty, ..self }
  }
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
  last: Node,
  paths: Paths,
  /// The number of partial results when it started.
  level: usize,
}

struct Known {
  declared: Option<Type>,
  is_copy: bool,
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
pub(super) type ConstantTest = (Id, usize, Option<Type>, Option<Type>, bool, usize);

/// The narrower types, and the outermost unfinished loops that they depend on.
pub(super) type ConstantTests = HashMap<ConstantTest, (Option<Type>, usize)>;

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

  /// What is known about a constant in a condition, and the outermost unfinished loop that it depends on.
  pub(super) fn constant(&self, test: &ConstantTest) -> Option<(Option<Type>, usize)> {
    let known = self.constants.get(test);
    known.or_else(|| self.partial_constants.get(test)).cloned()
  }

  pub(super) fn add_constant(&mut self, test: ConstantTest, narrowed: Option<Type>, origin: usize) {
    let constants = if origin == FINAL && self.selections.is_empty() {
      &mut self.constants
    } else {
      &mut self.partial_constants
    };
    constants.insert(test, (narrowed, origin));
  }

  /// Start with another condition, which has partial results of its own.
  pub(super) fn take_constants(&mut self) -> ConstantTests {
    std::mem::take(&mut self.partial_constants)
  }

  pub(super) fn restore_constants(&mut self, constants: ConstantTests) {
    self.partial_constants = constants;
  }

  pub(super) fn index(&mut self, reference: &Reference) -> usize {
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
    selections.find(|selection| (selection.label..=selection.last).contains(&node))
  }

  fn find(&mut self, node: Node, query: &Query) -> Option<FlowType> {
    let key = (node, query.index);
    let level = self.selection(node).map(|selection| selection.level);
    let known = level.is_none().then_some(&self.known);
    let partial = self.partial[level.unwrap_or(0)..].iter().rev();
    let mut found = known.into_iter().chain(partial.map(|partial| &partial.known));
    let known = found.find_map(|known| {
      known
        .get(&key)
        .filter(|known| known.is_copy == query.is_copy && known.declared == query.declared)
    })?;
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
        is_copy: query.is_copy,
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
    self.narrowed_binding(reference, declared, address, name, false)
  }

  /// A replay can supply the type at a copy's initializer before the callback has a complete signature.
  pub(super) fn narrowed_binding(
    &mut self,
    reference: &Reference,
    declared: Option<Type>,
    address: usize,
    name: Option<&Ident>,
    is_copy: bool,
  ) -> Option<Type> {
    let node = self.flow.positions.get(&address).copied().unwrap_or(UNREACHABLE);
    let (id, path) = reference;
    let kind = self.reference_kind(id);
    let is_receiver = *id == this_id();
    if node == UNREACHABLE || (path.is_empty() && kind.is_none() && !is_receiver) {
      return self.without_auto(declared);
    }
    let mut container = self.flow.steps[node].container;
    self.resolve_calls(container);
    let declaring = self.flow.declared_in.get(id).copied();
    let is_outer = declaring.is_some_and(|declaring| declaring != container);
    if let Some(name) = name {
      let is_stable = match kind {
        // An array that still grows has no type in another function.
        Some(VariableKind::Const) => declared != Some(Type::AutoArray),
        Some(VariableKind::Local) => {
          let last = self.inference.last_assignments.get(id);
          last.is_none_or(|last| *last < name.span.lo)
        }
        _ => false,
      };
      while is_stable && Some(container) != declaring && self.flow.containers[container].outer.is_some() {
        container = self.flow.containers[container].parent;
        self.resolve_calls(container);
      }
    }
    while is_receiver && path.is_empty() && self.flow.containers[container].is_arrow {
      container = self.flow.containers[container].parent;
      self.resolve_calls(container);
    }
    let initial = match &declared {
      Some(Type::Auto | Type::AutoArray) if is_outer => self.without_auto(declared.clone()),
      Some(Type::Auto | Type::AutoArray) => Some(Type::fixed(Literal::Undefined)),
      declared if path.is_empty() => match self.inference.first_types.get(id) {
        Some(first) => first.clone(),
        None => declared.clone(),
      },
      declared => declared.clone(),
    };
    let query = Query {
      address,
      index: self.flow_types.index(reference),
      reference: reference.clone(),
      declared,
      initial,
      is_copy,
      container,
    };
    let flow = self.type_at(&query, node);
    let ty = if flow.is_unreachable { query.declared } else { flow.ty };
    self.without_auto(ty.map(Type::without_conflicts))
  }

  /// The type of a variable that something reads. An array gets the elements that the code has added so far.
  fn without_auto(&mut self, ty: Option<Type>) -> Option<Type> {
    match ty? {
      Type::Auto => Some(Type::Any),
      Type::AutoArray => self.final_array(&Type::never()),
      Type::Evolving(element) => self.final_array(&element),
      ty => Some(ty),
    }
  }

  /// The type after paths that join. Arrays that still grow stay open.
  fn joined_flows(&mut self, types: Vec<Option<Type>>) -> Option<Type> {
    let is_evolving = |ty: &Option<Type>| matches!(ty, Some(Type::Evolving(_)));
    if !types.iter().any(is_evolving) {
      return Type::union(types);
    }
    let is_open = |ty: &Option<Type>| is_evolving(ty) || ty.as_ref().is_some_and(Type::is_never);
    if types.iter().all(is_open) {
      let elements = types.into_iter().flatten().map(|ty| match ty {
        Type::Evolving(element) => Some((*element).clone()),
        _ => Some(Type::never()),
      });
      return Type::union(elements).map(|element| Type::Evolving(element.into()));
    }
    let types: Vec<_> = types.into_iter().map(|ty| self.without_auto(ty)).collect();
    Type::union(types)
  }

  /// The type of a variable after code that adds elements to its array.
  fn grow(&mut self, query: &Query, node: Node, mutation: Mutation<'a>, flow: FlowType) -> FlowType {
    let Some(Type::Evolving(element)) = &flow.ty else {
      return flow;
    };
    let element = (**element).clone();
    let block = self.flow.steps[node].block;
    let object = match mutation {
      Mutation::Assign(member, _) => &*member.obj,
      Mutation::Call(object, _) => object,
    };
    if !self.matches(query, block, object) {
      return flow;
    }
    let added = self.value_of_step(node, |symbols| symbols.added_type(block, mutation));
    let element = Type::union([Some(element), added]);
    flow.with(element.map(|element| Type::Evolving(element.into())))
  }

  /// The type of a variable or a member in a place without type parameters. A type parameter that extends a union has the type
  /// of this union there.
  fn constrained_reference(&mut self, expr: &Expr, ty: Type) -> Option<Type> {
    if !matches!(expr.unwrap_parens(), Expr::Ident(_) | Expr::Member(_)) {
      return Some(ty);
    }
    let mut members = vec![];
    let mut is_union = false;
    for member in ty.members() {
      let constraint = match member {
        Type::Parameter(id) => self.constraint_or_unknown(id)?,
        member => member.clone(),
      };
      is_union |= matches!(member, Type::Parameter(_)) && (constraint.members().len() > 1 || constraint.is_nullish());
      members.push(Some(constraint));
    }
    if is_union { Type::union(members) } else { Some(ty) }
  }

  /// The type of the elements that code adds to an array.
  fn added_type(&mut self, block: usize, mutation: Mutation<'a>) -> Option<Type> {
    let mut types = vec![];
    match mutation {
      Mutation::Assign(member, value) => {
        let MemberProp::Computed(key) = &member.prop else {
          return Some(Type::never());
        };
        let is_number = |ty: &Type| ty.is_any() || matches!(ty.base(), Type::Enum(_) | Type::Number);
        if self.expression_type(block, &key.expr)?.members().iter().all(is_number) {
          let ty = self.expression_type(block, value);
          types.push(ty.and_then(|ty| self.constrained_reference(value, ty)));
        }
      }
      Mutation::Call(_, args) => {
        for arg in args {
          types.push(match arg.spread {
            Some(_) => self.element_type(block, &arg.expr, false),
            None => {
              let ty = self.expression_type(block, &arg.expr);
              ty.and_then(|ty| self.constrained_reference(&arg.expr, ty))
            }
          });
        }
      }
    }
    Type::union(types.into_iter().map(|ty| ty.map(|ty| ty.base())))
  }

  /// The type of a member of `this` after a step, if nothing has assigned it before.
  pub(super) fn type_after(&mut self, reference: &Reference, declared: Option<Type>, node: Node) -> Option<Type> {
    let container = self.flow.steps[node].container;
    self.resolve_calls(container);
    let query = Query {
      address: 0,
      index: self.flow_types.index(reference),
      reference: reference.clone(),
      declared,
      initial: Some(Type::fixed(Literal::Undefined)),
      is_copy: false,
      container,
    };
    let flow = self.type_at(&query, node);
    if flow.is_unreachable {
      return Some(Type::never());
    }
    flow.ty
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
        Event::Ended => break FlowType::unreachable(),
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
      Event::Call(call, Some(function)) => self.closed(flow, |symbols, flow| {
        symbols.after_call(query, block, call, function, flow)
      }),
      Event::Call(_, None) => flow,
      Event::Mutation(mutation) => self.grow(query, node, mutation, flow),
      Event::Condition {
        test,
        holds,
        is_presence,
      } => {
        if flow.ty.as_ref().is_some_and(Type::is_never) {
          return flow;
        }
        self.closed(flow, |symbols, flow| {
          let ty = flow.ty.clone();
          let ty = match test {
            Test::Assign(assign) => {
              let ty = symbols.narrow(query, ty, block, &assign.right, holds, 0);
              symbols.narrow_target(query, ty, block, &assign.left, holds, false)
            }
            Test::Expr(expr) if is_presence => symbols.narrow_presence(query, ty, block, expr, holds),
            Test::Expr(expr) => symbols.narrow(query, ty, block, expr, holds, 0),
            Test::Target(target) => {
              let reference = symbols.target_reference(block, target);
              symbols.narrow_reference(query, reference, ty, holds, is_presence)
            }
          };
          flow.with(ty)
        })
      }
      Event::Loop(paths) => self.repeat(query, node, &paths, flow),
      Event::Reduced {
        label,
        paths,
        end,
        last,
      } => {
        let level = self.flow_types.partial.len();
        self.flow_types.selections.push(Selection {
          label,
          last,
          paths,
          level,
        });
        self.flow_types.partial.push(Partial::default());
        let flow = self.type_at(query, end);
        // The results outside of the block still count.
        let partial = self.flow_types.partial.pop();
        let selection = self.flow_types.selections.pop();
        if let (Some(mut partial), Some(Selection { label, last, .. })) = (partial, selection) {
          partial.known.retain(|(node, _), _| !(label..=last).contains(node));
          partial.assigned.retain(|node, _| !(label..=last).contains(node));
          self.flow_types.finish(partial, FINAL);
        }
        flow
      }
      Event::Switch { switch, clauses } => self.closed(flow, |symbols, flow| {
        let ty = symbols.narrow_switch(query, flow.ty.clone(), switch, clauses);
        flow.with(ty)
      }),
      Event::Ended | Event::Start | Event::Unreachable => flow,
    }
  }

  /// Apply a test to the type that a variable has now. An array can still grow if the test tells nothing about it.
  fn closed(&mut self, flow: FlowType, test: impl FnOnce(&mut Self, FlowType) -> FlowType) -> FlowType {
    if !matches!(flow.ty, Some(Type::Evolving(_))) {
      return test(self, flow);
    }
    let ty = self.without_auto(flow.ty.clone());
    let tested = test(self, flow.clone().with(ty.clone()));
    if tested.ty == ty && !tested.is_unreachable {
      flow
    } else {
      tested
    }
  }

  fn join(&mut self, query: &Query, paths: Paths) -> FlowType {
    let mut nodes = paths.nodes;
    for thrown in paths.thrown {
      nodes.extend(self.flow.thrown[thrown].nodes(&query.reference.0));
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
    FlowType::new(self.joined_flows(types))
  }

  fn repeat(&mut self, query: &Query, node: Node, paths: &[Node], first: FlowType) -> FlowType {
    if first.ty == query.declared {
      return first;
    }
    let key = (node, query.index);
    let is_selected = self.flow_types.selection(node).is_some();
    // Go on with the result of the last round.
    let mut ty = match self.flow_types.started.get(&key) {
      Some(known) if !is_selected => {
        let known = known.clone();
        self.joined_flows(vec![first.ty.clone(), known])
      }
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
        symbols.joined_flows(types)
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
    if query.is_copy && matches!(value, Assigned::Declared) {
      // Asking for the initializer again would re-enter inference of the enclosing call.
      return Effect::Set(FlowType::new(query.initial.clone()));
    }
    if matches!(value, Assigned::Compound) {
      return Effect::Change;
    }
    Effect::Set(FlowType::new(match &query.declared {
      Some(Type::Auto | Type::AutoArray) if self.is_empty_assignment(node) => {
        Some(Type::Evolving(Type::never().into()))
      }
      Some(Type::Auto | Type::AutoArray) => {
        let ty = self.written_type(node).map(Type::widen);
        ty.map(|ty| self.normalized(ty))
      }
      Some(declared @ (Type::Enum(_) | Type::Union(_))) => {
        let value = self.written_type(node);
        value.and_then(|value| self.reduce(declared, &value))
      }
      // Only a union can get narrower.
      declared => declared.clone(),
    }))
  }

  /// Whether an assignment writes `[]`.
  fn is_empty_assignment(&self, node: Node) -> bool {
    let Event::Assignment { target, value } = &self.flow.steps[node].event else {
      return false;
    };
    match (target, value) {
      (Place::Id(id), Assigned::Declared) => self.variable_of(id).is_some_and(|variable| {
        variable.pat.is_ident() && matches!(variable.value, Value::Expr(init) if is_empty_array(init))
      }),
      (_, Assigned::Value(value)) => is_empty_array(value),
      _ => false,
    }
  }

  /// The members of a declared type that a value can have.
  fn reduce(&mut self, declared: &Type, value: &Type) -> Option<Type> {
    if value.is_never() {
      return Some(value.clone());
    }
    if value.is_any() {
      return Some(declared.clone());
    }
    let is_fresh = matches!(value, Type::Literal(Literal::Boolean(_), Origin::Fresh));
    let values = self.expand(value);
    let members = self.expand(declared);
    let count = members.len();
    if !is_fresh
      && members
        .iter()
        .all(|member| values.iter().any(|value| value.is_same(member)))
    {
      return Some(declared.clone());
    }
    let mut accepted = vec![];
    for member in members {
      if values
        .iter()
        .any(|value| self.is_assignable(value, &member) != Some(false))
      {
        accepted.push(member);
      }
    }
    if accepted.is_empty() || accepted.len() == count && !is_fresh {
      return Some(declared.clone());
    }
    // An assigned `true` can still become `boolean`, which TypeScript only allows for this type.
    let accepted = accepted.into_iter().map(|ty| match ty {
      Type::Literal(value, _) if is_fresh => Some(Type::Literal(value, Origin::Fresh)),
      ty => Some(ty.fix()),
    });
    Type::union(accepted)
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
      (Place::Expr(_) | Place::Member(_), value) => {
        let expected = self.expected_value(node);
        self.assigned_type(node, value, expected)
      }
    }
  }

  /// The type that the member in an assignment asks of the value.
  fn expected_value(&mut self, node: Node) -> Option<Type> {
    let step = &self.flow.steps[node];
    let block = step.block;
    let Event::Assignment { target, .. } = &step.event else {
      return None;
    };
    let member = match target.clone() {
      Place::Expr(expr) => reference_expr(expr).as_member()?,
      Place::Id(_) => return None,
      Place::Member(member) => member,
    };
    if let Expr::This(this) = member.obj.unwrap_parens() {
      let name = match &member.prop {
        MemberProp::Computed(_) => None,
        MemberProp::Ident(name) => Some(name.sym.clone()),
        MemberProp::PrivateName(name) => Some(private_name(name)),
      };
      if name.is_some_and(|name| self.is_assigned_field(this, &name)) {
        // The value decides about the type of the field, not the other way around.
        return Some(Type::Unknown);
      }
    }
    self.written_member_type(block, member)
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
              // Unlike `!==`, a clause does not limit a type parameter.
              ty = self.with_facts(&ty?, Facts::not_named(name));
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
      expr => {
        let mut ty = ty;
        let (operand, is_name) = match expr {
          Expr::Unary(UnaryExpr {
            op: UnaryOp::TypeOf,
            arg,
            ..
          }) => (&**arg, true),
          expr => (expr, false),
        };
        if !range.is_empty() && self.is_in_chain(query, block, operand) {
          // Each of these clauses needs a value of its own.
          let clauses = self.clauses(switch);
          let is_value = |clause: &Clause| match clause {
            Clause::Case(Some(ty)) if is_name => {
              !matches!(ty, Type::Literal(value, _) if value.text().is_some_and(|text| text == "undefined"))
            }
            Clause::Case(Some(ty)) => !matches!(ty, Type::Literal(Literal::Undefined, _)),
            Clause::Case(None) | Clause::Default => false,
          };
          if clauses[range.clone()].iter().all(is_value) {
            ty = self.with_facts(&ty?, Facts::NOT_NULLISH);
          }
        }
        match self.tested_property(query, &ty, block, expr) {
          Some(property) => self.narrow_property(ty, &property, |symbols, ty| {
            symbols.narrow_clauses(Some(ty), switch, range, has_default)
          }),
          None => ty,
        }
      }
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
      // Two objects can be equal, whatever their types are.
      let types = selected.members().iter().map(|ty| match ty {
        Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Method(..) | Type::Object(_) => {
          Some(Type::NonPrimitive)
        }
        ty => Some(ty.clone()),
      });
      return Type::union(types);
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
            rest = self.with_facts(&rest?, Facts::not_named(name));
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
    self.resolve_calls(self.flow.steps[node].container);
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
        Event::Assignment { .. } | Event::Call(..) | Event::Mutation(_) => {
          current = self.flow.head(current);
          continue;
        }
        Event::Start => break true,
        Event::Ended | Event::Unreachable => break false,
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
