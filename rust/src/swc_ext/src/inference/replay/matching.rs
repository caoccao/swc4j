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

//! Matches the type of an argument with the type of its parameter, and chooses the type argument.

use super::nodes::{MappedNode, Node, NodeId, Reduction, Replay, ReplayParameter, TupleElement};
use super::relations::{Relation, tuple_ends, tuple_length};

/// How good the source of a type argument is. The best one has no flag.
const ONLY_PARAMETER: u16 = 1 << 0;
const REVERSED: u16 = 1 << 3;
const MAPPED_KEYS: u16 = 1 << 5;

/// The priority if nothing matched.
const NOTHING: u16 = 1 << 11;

/// What the arguments tell about a type parameter.
#[derive(Default)]
pub(super) struct Inferred {
  pub candidates: Vec<NodeId>,
  /// Whether one of them comes from a part of an argument.
  has_parts: bool,
  priority: Option<u16>,
}

/// The state of one match.
struct Match {
  /// The best priority of the last part.
  found: u16,
  /// The type of the parameter.
  place: NodeId,
  priority: u16,
}

impl Replay {
  /// Matches the type of the argument with the type of the parameter.
  pub fn match_argument(&mut self, source: NodeId, target: NodeId) -> Option<()> {
    let mut state = Match {
      found: NOTHING,
      place: target,
      priority: 0,
    };
    self.match_types(&mut state, source, target)
  }

  fn match_types(&mut self, state: &mut Match, source: NodeId, target: NodeId) -> Option<()> {
    self.spend()?;
    if !self.is_generic(target) || matches!(self.nodes[target], Node::NoInfer(_)) {
      return Some(());
    }
    let (mut source, mut target) = (source, target);
    match self.nodes[target].clone() {
      Node::Union(targets) => {
        let sources = self.members(source);
        let (sources, targets) = self.match_equal(state, sources, targets)?;
        let (sources, targets) = self.match_similar(state, sources, targets)?;
        if targets.is_empty() {
          return Some(());
        }
        target = self.union(&targets, Reduction::Literal)?;
        if sources.is_empty() {
          return self.match_with(state, source, target, ONLY_PARAMETER);
        }
        source = self.union(&sources, Reduction::Literal)?;
      }
      Node::Intersection(targets)
        if !matches!(self.nodes[source], Node::Union(_)) && !targets.iter().all(|ty| self.is_plain_object(*ty)) =>
      {
        let sources = match &self.nodes[source] {
          Node::Intersection(types) => types.clone(),
          _ => vec![source],
        };
        let (sources, targets) = self.match_equal(state, sources, targets)?;
        if sources.is_empty() || targets.is_empty() {
          return Some(());
        }
        source = self.intersection(&sources)?;
        target = self.intersection(&targets)?;
      }
      _ => {}
    }
    match self.nodes[target].clone() {
      Node::Intersection(targets) => self.match_parts(state, source, &targets),
      Node::Member(..) => None,
      Node::NoInfer(_) => Some(()),
      Node::Parameter(index) => {
        if !self.has_skipped(source) {
          self.add_candidate(state, index, source);
        }
        Some(())
      }
      Node::Union(targets) => self.match_members(state, source, &targets),
      _ => match self.nodes[source].clone() {
        Node::Union(sources) => {
          for source in sources {
            self.match_types(state, source, target)?;
          }
          Some(())
        }
        Node::Plain(ty) if matches!(self.nodes[target], Node::Mapped(_)) && !ty.is_nullish() => {
          // The type argument has the members of the interface for the primitive value.
          let unknown = self.add(Node::Opaque(usize::MAX));
          let saved = state.priority;
          state.priority |= REVERSED;
          for index in 0..self.params.len() {
            self.add_candidate(state, index, unknown);
          }
          state.priority = saved;
          Some(())
        }
        // A primitive value has the members of its interface, none of which is generic here.
        Node::Never | Node::Plain(_) | Node::Unknown => Some(()),
        Node::Opaque(_) => None,
        Node::Any => None,
        _ => self.match_objects(state, source, target),
      },
    }
  }

  fn is_plain_object(&self, id: NodeId) -> bool {
    self.is_object(id) && !matches!(self.nodes[id], Node::Mapped(_))
  }

  fn match_with(&mut self, state: &mut Match, source: NodeId, target: NodeId, priority: u16) -> Option<()> {
    let saved = state.priority;
    state.priority |= priority;
    self.match_types(state, source, target)?;
    state.priority = saved;
    Some(())
  }

  fn add_candidate(&mut self, state: &mut Match, index: usize, source: NodeId) {
    let inferred = &mut self.inferred[index];
    if inferred.priority.is_none_or(|priority| state.priority < priority) {
      inferred.candidates.clear();
      inferred.priority = Some(state.priority);
    }
    if inferred.priority == Some(state.priority) && !inferred.candidates.contains(&source) {
      inferred.candidates.push(source);
    }
    state.found = state.found.min(state.priority);
    let has_parameter = |ty: &NodeId| self.nodes[*ty] == Node::Parameter(index);
    let is_whole = has_parameter(&state.place)
      || match &self.nodes[state.place] {
        Node::Intersection(types) | Node::Union(types) => types.iter().any(|ty| {
          has_parameter(ty) || matches!(&self.nodes[*ty], Node::Intersection(types) if types.iter().any(has_parameter))
        }),
        _ => false,
      };
    self.inferred[index].has_parts |= !is_whole;
  }

  /// Matches the parts that are the same, and returns the other ones.
  fn match_equal(
    &mut self,
    state: &mut Match,
    sources: Vec<NodeId>,
    targets: Vec<NodeId>,
  ) -> Option<(Vec<NodeId>, Vec<NodeId>)> {
    let mut pairs = vec![];
    for target in &targets {
      for source in &sources {
        let is_equal = self.is_related(*source, *target, Relation::Identity)? || self.is_base(*source, *target);
        if is_equal {
          self.match_types(state, *source, *target)?;
          pairs.push((*source, *target));
        }
      }
    }
    Some(without_pairs(sources, targets, &pairs))
  }

  fn is_base(&self, source: NodeId, target: NodeId) -> bool {
    match (&self.nodes[source], &self.nodes[target]) {
      (Node::Plain(source), Node::Plain(target)) => {
        source.is_unit() && !source.is_nullish() && source.base() == *target
      }
      _ => false,
    }
  }

  /// The same for types of the same declaration, e.g. two arrays.
  fn match_similar(
    &mut self,
    state: &mut Match,
    sources: Vec<NodeId>,
    targets: Vec<NodeId>,
  ) -> Option<(Vec<NodeId>, Vec<NodeId>)> {
    let mut pairs = vec![];
    for target in &targets {
      for source in &sources {
        let is_similar = match (&self.nodes[*source], &self.nodes[*target]) {
          (
            Node::Array { is_readonly, .. },
            Node::Array {
              is_readonly: is_other_readonly,
              ..
            },
          ) => is_readonly == is_other_readonly,
          _ => false,
        };
        if is_similar {
          self.match_types(state, *source, *target)?;
          pairs.push((*source, *target));
        }
      }
    }
    Some(without_pairs(sources, targets, &pairs))
  }

  /// Matches a type with the members of an intersection.
  fn match_parts(&mut self, state: &mut Match, source: NodeId, targets: &[NodeId]) -> Option<()> {
    let is_parameter = |replay: &Self, ty: &NodeId| matches!(replay.nodes[*ty], Node::Parameter(_));
    let mut parameters = vec![];
    for target in targets {
      if is_parameter(self, target) {
        parameters.push(*target);
      } else {
        self.match_types(state, source, *target)?;
      }
    }
    if let [parameter] = parameters.as_slice() {
      self.match_with(state, source, *parameter, ONLY_PARAMETER)?;
    }
    Some(())
  }

  /// Matches a type with the members of a union. A type parameter gets what no other member matches.
  fn match_members(&mut self, state: &mut Match, source: NodeId, targets: &[NodeId]) -> Option<()> {
    let sources = self.members(source);
    let mut is_matched = vec![false; sources.len()];
    let mut parameters = vec![];
    for target in targets {
      if matches!(self.nodes[*target], Node::Parameter(_)) {
        parameters.push(*target);
        continue;
      }
      for (index, source) in sources.iter().enumerate() {
        let saved = std::mem::replace(&mut state.found, NOTHING);
        self.match_types(state, *source, *target)?;
        is_matched[index] |= state.found == state.priority;
        state.found = state.found.min(saved);
      }
    }
    match parameters.as_slice() {
      [] => {
        // `T & A | T & B` still tells something about `T`.
        let mut common = None;
        for target in targets {
          let Node::Intersection(types) = &self.nodes[*target] else {
            return Some(());
          };
          let parameter = types.iter().find(|ty| matches!(self.nodes[**ty], Node::Parameter(_)));
          match (parameter, common) {
            (None, _) => return Some(()),
            (Some(parameter), Some(common)) if *parameter != common => return Some(()),
            (Some(parameter), _) => common = Some(*parameter),
          }
        }
        match common {
          Some(parameter) => self.match_with(state, source, parameter, ONLY_PARAMETER),
          None => Some(()),
        }
      }
      [parameter] => {
        let sources = sources.into_iter().zip(is_matched);
        let others: Vec<_> = sources
          .filter(|(_, is_matched)| !is_matched)
          .map(|(source, _)| source)
          .collect();
        if others.is_empty() {
          return self.match_with(state, source, *parameter, ONLY_PARAMETER);
        }
        let source = self.union(&others, Reduction::Literal)?;
        self.match_types(state, source, *parameter)
      }
      _ => None,
    }
  }

  fn match_objects(&mut self, state: &mut Match, source: NodeId, target: NodeId) -> Option<()> {
    match (self.nodes[source].clone(), self.nodes[target].clone()) {
      (_, Node::Mapped(mapped)) => {
        let keys = self.mapped_keys(mapped);
        self.match_mapped(state, source, mapped, keys)
      }
      (
        Node::Array { .. } | Node::Tuple { .. },
        Node::Picked {
          is_optional,
          list,
          mapped,
        },
      ) => {
        let list = self.picked_list(list, mapped)?;
        self.match_picked(state, source, list, is_optional)
      }
      (Node::Array { element, .. }, Node::Array { element: target, .. }) => self.match_types(state, element, target),
      (
        Node::Tuple {
          elements, is_readonly, ..
        },
        Node::Array {
          element: target,
          is_readonly: is_other_readonly,
          ..
        },
      ) => {
        // Each of the two types has a member that the other one does not have.
        if is_readonly && !is_other_readonly && tuple_length(&elements).0 > 0 {
          return Some(());
        }
        let element = self.element(source)?;
        self.match_types(state, element, target)
      }
      (Node::Tuple { elements, .. }, Node::Tuple { elements: targets, .. }) => {
        self.match_tuples(state, &elements, &targets)
      }
      (
        Node::Array { element, .. },
        Node::Tuple {
          elements: targets,
          is_readonly,
          ..
        },
      ) => {
        if is_readonly && targets.first().is_some_and(|target| !target.is_rest) {
          return Some(());
        }
        for target in &targets {
          self.match_types(state, element, target.ty)?;
        }
        Some(())
      }
      (Node::Array { .. } | Node::Tuple { .. }, Node::Iterable(target)) => {
        let element = self.element(source)?;
        self.match_types(state, element, target)
      }
      (source @ (Node::Function(_) | Node::Signature(_)), Node::Signature(target)) => {
        let result = self.result(&source)?;
        self.match_types(state, result, target)
      }
      (Node::Object(source), Node::Object(target)) => {
        let source = self.objects[source].props.clone();
        for (name, target) in self.objects[target].props.clone() {
          if let Some((_, ty)) = source.iter().find(|(key, _)| *key == name) {
            self.match_types(state, *ty, target)?;
          }
        }
        Some(())
      }
      // These types have no members in common.
      _ => Some(()),
    }
  }

  /// Matches a list with the members of another one, e.g. for `Readonly<NoInfer<[T]>>`. Its methods have the type of all
  /// elements.
  fn match_picked(&mut self, state: &mut Match, source: NodeId, list: NodeId, is_optional: bool) -> Option<()> {
    let is_mutable = |replay: &Self, ty: NodeId| match &replay.nodes[ty] {
      Node::Array { is_readonly, .. } | Node::Tuple { is_readonly, .. } => !is_readonly,
      _ => false,
    };
    let elements = |replay: &Self, ty: NodeId| match &replay.nodes[ty] {
      Node::Tuple { elements, .. } => Some(elements.clone()),
      _ => None,
    };
    let (sources, targets) = (elements(self, source), elements(self, list));
    let (is_mutable, is_other_mutable) = (is_mutable(self, source), is_mutable(self, list));
    let count = |elements: &Option<Vec<TupleElement>>| elements.as_ref().map_or(0, Vec::len);
    // The length of a list is also a member.
    let has_other_length = targets.as_deref().is_some_and(|targets| {
      let (required, limit) = tuple_length(targets);
      count(&sources) < required || limit == Some(required) && count(&sources) > required
    });
    // Nothing matches if each of the two types has a member that the other one does not have.
    let has_missing = !is_optional && (is_other_mutable && !is_mutable || has_other_length);
    let has_more = is_mutable && !is_other_mutable || count(&sources) > count(&targets);
    if has_missing && has_more {
      return Some(());
    }
    for (source, target) in sources.iter().flatten().zip(targets.iter().flatten()) {
      self.match_types(state, source.ty, target.ty)?;
    }
    let (element, target) = (self.element(source)?, self.element(list)?);
    self.match_types(state, element, target)
  }

  fn match_tuples(&mut self, state: &mut Match, elements: &[TupleElement], targets: &[TupleElement]) -> Option<()> {
    let (_, limit) = tuple_length(elements);
    let limit = limit?;
    let (required, other_limit) = tuple_length(targets);
    if required > limit || other_limit.is_some_and(|other| other < limit) {
      return Some(());
    }
    let (start, end) = tuple_ends(targets);
    if other_limit.is_some() {
      for (element, target) in elements.iter().zip(targets) {
        self.match_types(state, element.ty, target.ty)?;
      }
      return Some(());
    }
    if targets.len() - start - end != 1 {
      return None;
    }
    let start = start.min(limit);
    let end = end.min(limit - start);
    for (element, target) in elements[..start].iter().zip(targets) {
      self.match_types(state, element.ty, target.ty)?;
    }
    let rest: Vec<_> = elements[start..limit - end].iter().map(|element| element.ty).collect();
    if !rest.is_empty() {
      let rest = self.union(&rest, Reduction::Literal)?;
      self.match_types(state, rest, targets[targets.len() - end - 1].ty)?;
    }
    for index in 0..end {
      let (element, target) = (elements[limit - index - 1], targets[targets.len() - index - 1]);
      self.match_types(state, element.ty, target.ty)?;
    }
    Some(())
  }

  /// Reads a mapped type backwards.
  fn match_mapped(&mut self, state: &mut Match, source: NodeId, mapped: MappedNode, keys: NodeId) -> Option<()> {
    match self.nodes[keys] {
      Node::Keys(object) => {
        let Node::Parameter(index) = self.nodes[object] else {
          return None;
        };
        if self.has_skipped(source) {
          return Some(());
        }
        if let Some(object) = self.reversed(source, mapped)? {
          let saved = state.priority;
          state.priority |= REVERSED;
          self.add_candidate(state, index, object);
          state.priority = saved;
        }
        Some(())
      }
      Node::Parameter(index) => {
        let own = self.add(Node::Keys(source));
        let saved = state.priority;
        state.priority |= MAPPED_KEYS;
        self.add_candidate(state, index, own);
        state.priority = saved;
        // The constraint of the type parameter tells the object.
        let constraint = self.params[index].constraint?;
        self.match_mapped(state, source, mapped, constraint)
      }
      // The object is `NoInfer<T>`.
      Node::NoInfer(_) => Some(()),
      _ => None,
    }
  }

  /// The object from which a mapped type makes the source.
  #[allow(clippy::option_option)]
  fn reversed(&mut self, source: NodeId, mapped: MappedNode) -> Option<Option<NodeId>> {
    let is_optional = self.is_optional_mapping(mapped);
    let value = |replay: &mut Self, ty: NodeId| {
      if !is_optional || replay.is_undefined(ty) {
        return Some(ty);
      }
      replay.without_undefined(ty)
    };
    match self.nodes[source].clone() {
      Node::Array {
        element, is_readonly, ..
      } => {
        let element = value(self, element)?;
        Some(Some(self.array(element, is_readonly)))
      }
      Node::Object(index) => {
        let mut props = self.objects[index].props.clone();
        if props.is_empty() {
          return Some(None);
        }
        for (_, ty) in &mut props {
          *ty = value(self, *ty)?;
        }
        let is_readonly = self.objects[index].is_readonly && mapped.readonly != Some(true);
        Some(Some(self.object(props, false, is_readonly)))
      }
      Node::Tuple {
        mut elements,
        is_readonly,
        ..
      } => {
        for element in &mut elements {
          element.ty = value(self, element.ty)?;
          element.is_optional &= mapped.optional != Some(true);
        }
        Some(Some(self.add(Node::Tuple {
          elements,
          is_literal: false,
          is_readonly,
        })))
      }
      // Without members, there is no object.
      Node::Empty | Node::Function(_) | Node::Hollow(_) | Node::NonPrimitive => Some(None),
      _ => None,
    }
  }

  /// The type argument that the candidates of a type parameter give.
  pub fn type_argument(&mut self, index: usize) -> Option<NodeId> {
    let mut candidates = self.inferred[index].candidates.clone();
    let constraint = self.params[index].constraint;
    if constraint.is_some_and(|ty| self.is_generic(ty)) {
      return None;
    }
    if candidates.is_empty() {
      let unknown = self.add(Node::Unknown);
      return Some(constraint.unwrap_or(unknown));
    }
    let is_literal = |replay: &Self, ty: &NodeId| match &replay.nodes[*ty] {
      Node::Array { is_literal, .. } | Node::Tuple { is_literal, .. } => *is_literal,
      Node::Object(index) => replay.objects[*index].is_literal,
      _ => false,
    };
    if candidates.len() > 1 {
      let (literals, mut others): (Vec<_>, Vec<_>) = candidates.iter().partition(|ty| is_literal(self, ty));
      if !literals.is_empty() {
        others.push(self.union(&literals, Reduction::Subtype)?);
      }
      candidates = others;
    }
    if !self.keeps_literals(index)? {
      for ty in &mut candidates {
        *ty = self.widened_literal(*ty)?;
      }
    }
    let ty = self.common_type(&candidates)?;
    let ty = self.widen(ty)?;
    match constraint {
      Some(constraint) if !self.is_related(ty, constraint, Relation::Assignable)? => Some(constraint),
      _ => Some(ty),
    }
  }

  /// Whether the type argument can be a literal type such as `1`.
  fn keeps_literals(&mut self, index: usize) -> Option<bool> {
    let ReplayParameter {
      constraint,
      is_const,
      is_result,
    } = self.params[index];
    if is_const || is_result || self.inferred[index].has_parts {
      return Some(true);
    }
    let Some(constraint) = constraint else {
      return Some(false);
    };
    let types = self.members(constraint);
    Some(
      types
        .iter()
        .any(|ty| matches!(self.nodes[*ty], Node::Keys(_) | Node::Plain(_))),
    )
  }

  /// The type with a wider one for each literal in it.
  fn widened_literal(&mut self, id: NodeId) -> Option<NodeId> {
    let mut types = vec![];
    for ty in self.members(id) {
      types.push(match self.nodes[ty].clone() {
        Node::Plain(literal) if literal.is_unit() && !literal.is_nullish() => self.plain(literal.base())?,
        _ => ty,
      });
    }
    self.union(&types, Reduction::Literal)
  }

  /// The first type that accepts all other ones.
  fn common_type(&mut self, candidates: &[NodeId]) -> Option<NodeId> {
    let [first, others @ ..] = candidates else { return None };
    if others.is_empty() {
      return Some(*first);
    }
    if candidates
      .iter()
      .any(|ty| self.members(*ty).iter().any(|ty| self.is_nullish(*ty)))
    {
      return None;
    }
    let base = |ty: &NodeId| match &self.nodes[*ty] {
      Node::Plain(ty) if ty.is_unit() => Some(ty.base()),
      _ => None,
    };
    let bases: Vec<_> = candidates.iter().map(base).collect();
    if bases[0].is_some() && bases.iter().all(|base| *base == bases[0]) {
      return self.union(candidates, Reduction::Literal);
    }
    for relation in [Relation::StrictSubtype, Relation::Subtype] {
      let mut common = *first;
      for ty in others {
        if self.is_related(common, *ty, relation)? {
          common = *ty;
        }
      }
      if relation == Relation::Subtype {
        return Some(common);
      }
      let mut is_common = true;
      for ty in candidates {
        is_common = is_common && (*ty == common || self.is_related(*ty, common, relation)?);
      }
      if is_common {
        return Some(common);
      }
    }
    None
  }
}

fn without_pairs(
  mut sources: Vec<NodeId>,
  mut targets: Vec<NodeId>,
  pairs: &[(NodeId, NodeId)],
) -> (Vec<NodeId>, Vec<NodeId>) {
  sources.retain(|source| !pairs.iter().any(|(other, _)| source == other));
  targets.retain(|target| !pairs.iter().any(|(_, other)| target == other));
  (sources, targets)
}
