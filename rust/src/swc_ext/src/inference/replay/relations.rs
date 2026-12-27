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

//! Compares two types as TypeScript does, because a comparison can be the first one that needs the result of a function.

use swc_atoms::Atom;

use super::matching::without_pairs;
use super::nodes::{MappedKeys, MappedNode, Node, NodeId, Reduction, Replay, TupleElement};
use crate::inference::types::{Literal, Type};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Relation {
  Assignable,
  Identity,
  StrictSubtype,
  Subtype,
}

/// How many elements a tuple has at least, and at most.
pub(super) fn tuple_length(elements: &[TupleElement]) -> (usize, Option<usize>) {
  let required = elements
    .iter()
    .filter(|element| !element.is_optional && !element.is_rest);
  let has_rest = elements.iter().any(|element| element.is_rest);
  (required.count(), (!has_rest).then_some(elements.len()))
}

/// The elements of a tuple before the rest element, and after it.
pub(super) fn tuple_ends(elements: &[TupleElement]) -> (usize, usize) {
  let is_rest = |element: &TupleElement| element.is_rest;
  let start = elements.iter().position(is_rest).unwrap_or(elements.len());
  let end = elements
    .iter()
    .rposition(is_rest)
    .map_or(0, |index| elements.len() - 1 - index);
  (start, end)
}

impl Replay {
  /// Whether a type is a part of another one, if the replay knows enough about them.
  pub fn is_related(&mut self, source: NodeId, target: NodeId, relation: Relation) -> Option<bool> {
    self.spend()?;
    let (source, target) = (self.normalized(source)?, self.normalized(target)?);
    if source == target {
      return Some(true);
    }
    let (first, second) = (self.nodes[source].clone(), self.nodes[target].clone());
    if relation == Relation::Identity {
      return self.is_identical(&first, &second);
    }
    match (&first, &second) {
      (_, Node::Any) | (Node::Never, _) => return Some(true),
      (_, Node::Unknown) => return Some(relation != Relation::StrictSubtype || first != Node::Any),
      (_, Node::Never) => return Some(false),
      (Node::Any, _) => return Some(relation == Relation::Assignable),
      (Node::Plain(source), Node::Plain(target)) => {
        return Some(*target == source.base() || source.is_undefined() && target.is_undefined());
      }
      (_, Node::NonPrimitive) if self.is_object(source) => {
        return Some(relation != Relation::StrictSubtype || first != Node::Empty);
      }
      _ => {}
    }
    if let Node::Union(types) = first {
      return self.is_each_related(&types, target, relation);
    }
    match &second {
      Node::Union(types) => {
        if types.contains(&source) {
          return Some(true);
        }
        for ty in types {
          if self.is_related(source, *ty, relation)? {
            return Some(true);
          }
        }
        return Some(false);
      }
      Node::Intersection(types) => {
        for ty in types {
          // A list has none of the optional properties of an object, which is enough next to another type.
          let is_optional =
            self.is_list(source) && matches!(self.nodes[*ty], Node::Object(index) if self.objects[index].is_partial);
          if !is_optional && !self.is_related(source, *ty, relation)? {
            return Some(false);
          }
        }
        for ty in types {
          self.compare_members(source, *ty)?;
        }
        // TypeScript also compares the properties of the intersection itself.
        if let Node::Object(index) = first {
          for (name, ty) in self.objects[index].props.clone() {
            let others = types.iter().filter_map(|ty| self.own_property(*ty, &name));
            let others: Vec<_> = others.collect();
            if others.len() > 1 {
              let other = self.intersection(&others)?;
              if !self.is_related(ty, other, relation)? {
                return Some(false);
              }
            }
          }
        }
        return Some(true);
      }
      _ => {}
    }
    match (&first, &second) {
      (Node::Intersection(types), _) => {
        for ty in types {
          if self.is_related(*ty, target, relation)? {
            return Some(true);
          }
        }
        // The members of a type can come from several of them.
        if self.is_list(target) || matches!(second, Node::Plain(_)) {
          Some(false)
        } else {
          None
        }
      }
      (Node::Unknown, _) => Some(false),
      (Node::Plain(ty), Node::Empty | Node::Hollow(_)) => Some(!ty.is_nullish()),
      (Node::Plain(_), _) | (_, Node::Plain(_)) => Some(false),
      (Node::Opaque | Node::Unresolved(_), _) | (_, Node::Opaque | Node::Unresolved(_)) => None,
      (_, Node::Empty | Node::Hollow(_)) => Some(true),
      (Node::NonPrimitive, _) => Some(false),
      // `Readonly<T>` has the members of `T`, and the other way round.
      (Node::Mapped(mapped), Node::Parameter(_)) => Some(self.is_mapping_of(*mapped, target)),
      (Node::Parameter(_), Node::Mapped(mapped)) => Some(mapped.object == source && mapped.optional != Some(false)),
      (_, Node::Mapped(_) | Node::Parameter(_)) => Some(false),
      (Node::Mapped(mapped), _) => self.is_mapped_related(*mapped, source, target, relation),
      (Node::Parameter(_), _) => match self.base_constraint(source)? {
        Some(constraint) => self.is_related(constraint, target, relation),
        None => Some(false),
      },
      _ => self.is_object_related(source, target, relation),
    }
  }

  /// Whether a mapped type has all members of a type parameter.
  fn is_mapping_of(&mut self, mut mapped: MappedNode, parameter: NodeId) -> bool {
    loop {
      let keys = self.mapped_keys(mapped);
      if mapped.optional == Some(true) || self.nodes[keys] != Node::Keys(parameter) {
        return false;
      }
      match self.nodes[mapped.object] {
        Node::Mapped(inner) => mapped = inner,
        _ => return mapped.object == parameter,
      }
    }
  }

  /// The type without `NoInfer`, also in an intersection with `{}`, which adds nothing then.
  fn normalized(&mut self, id: NodeId) -> Option<NodeId> {
    match self.nodes[id].clone() {
      Node::Intersection(types)
        if types
          .iter()
          .any(|ty| self.nodes[*ty] == Node::Empty || self.is_nullish(*ty)) =>
      {
        let types = types.into_iter().map(|ty| self.normalized(ty));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        self.intersection(&types)
      }
      Node::NoInfer(ty) => self.normalized(ty),
      _ => Some(id),
    }
  }

  fn is_each_related(&mut self, types: &[NodeId], target: NodeId, relation: Relation) -> Option<bool> {
    let mut others = match &self.nodes[target] {
      Node::Union(types) => types.clone(),
      _ => vec![],
    };
    if !types.iter().any(|ty| self.is_undefined(*ty)) {
      others.retain(|ty| !self.is_undefined(*ty));
    }
    for (index, ty) in types.iter().enumerate() {
      // Two unions often have the same order.
      if !others.is_empty()
        && types.len().is_multiple_of(others.len())
        && self.is_related(*ty, others[index % others.len()], relation)?
      {
        continue;
      }
      if !self.is_related(*ty, target, relation)? {
        return Some(false);
      }
    }
    Some(true)
  }

  fn is_identical(&mut self, source: &Node, target: &Node) -> Option<bool> {
    match (source, target) {
      (
        Node::Array {
          element, is_readonly, ..
        },
        Node::Array {
          element: other,
          is_readonly: is_other_readonly,
          ..
        },
      ) => {
        if is_readonly != is_other_readonly {
          return Some(false);
        }
        self.is_related(*element, *other, Relation::Identity)
      }
      (Node::Function(_) | Node::Signature(_), Node::Function(_) | Node::Signature(_)) => {
        if self.parameters(source) != self.parameters(target) {
          return Some(false);
        }
        let source = self.result(source)?;
        let target = self.result(target)?;
        self.is_related(source, target, Relation::Identity)
      }
      (Node::Object(source), Node::Object(target)) => {
        let (source, target) = (&self.objects[*source], &self.objects[*target]);
        let has_same_modifiers = source.is_partial == target.is_partial
          && source.is_readonly == target.is_readonly
          && source.optionals == target.optionals;
        let (source, target) = (source.props.clone(), target.props.clone());
        if source.len() != target.len() || !has_same_modifiers {
          return Some(false);
        }
        for (name, ty) in source {
          let Some((_, other)) = target.iter().find(|(key, _)| *key == name) else {
            return Some(false);
          };
          if !self.is_related(ty, *other, Relation::Identity)? {
            return Some(false);
          }
        }
        Some(true)
      }
      (
        Node::Tuple {
          elements, is_readonly, ..
        },
        Node::Tuple {
          elements: others,
          is_readonly: is_other_readonly,
          ..
        },
      ) => {
        if elements.len() != others.len() || is_readonly != is_other_readonly {
          return Some(false);
        }
        for (element, other) in elements.iter().zip(others) {
          let is_same = element.is_optional == other.is_optional && element.is_rest == other.is_rest;
          if !is_same || !self.is_related(element.ty, other.ty, Relation::Identity)? {
            return Some(false);
          }
        }
        Some(true)
      }
      (Node::Empty | Node::Hollow(_), Node::Empty | Node::Hollow(_)) => Some(true),
      (Node::Opaque, Node::Opaque) | (Node::Unresolved(_), _) | (_, Node::Unresolved(_)) => None,
      (
        Node::Generator {
          yielded: source,
          returned,
          is_async,
        },
        Node::Generator {
          yielded: target,
          returned: end,
          is_async: other,
        },
      ) if is_async == other => Some(
        self.is_related(*source, *target, Relation::Identity)?
          && self.is_related(*returned, *end, Relation::Identity)?,
      ),
      (Node::Promise(source), Node::Promise(target)) => self.is_related(*source, *target, Relation::Identity),
      // Two of them can only be equal if they have the same index, which was the first question.
      _ => Some(false),
    }
  }

  /// A mapped type for a type parameter only has members if the constraint tells them.
  fn is_mapped_related(
    &mut self,
    mapped: MappedNode,
    source: NodeId,
    target: NodeId,
    relation: Relation,
  ) -> Option<bool> {
    let apparent = self.apparent_mapped(source, mapped)?;
    if apparent == source {
      return Some(false);
    }
    self.is_related(apparent, target, relation)
  }

  fn is_object_related(&mut self, source: NodeId, target: NodeId, relation: Relation) -> Option<bool> {
    let (first, second) = (self.nodes[source].clone(), self.nodes[target].clone());
    match (&first, &second) {
      (Node::Skipped, Node::Function(_) | Node::Signature(_))
      | (Node::Function(_) | Node::Signature(_), Node::Skipped) => Some(true),
      (
        Node::Array { is_readonly, .. } | Node::Tuple { is_readonly, .. },
        Node::Array {
          element: other,
          is_readonly: is_other_readonly,
          ..
        },
      ) => {
        if *is_readonly && !is_other_readonly {
          return Some(false);
        }
        let element = self.element(source)?;
        self.is_related(element, *other, relation)
      }
      (Node::Array { element, .. }, Node::Tuple { elements, .. }) => {
        // An array can be empty.
        let (required, limit) = tuple_length(elements);
        if required > 0 || limit.is_some() {
          return Some(false);
        }
        let [other] = elements.as_slice() else { return None };
        self.is_related(*element, other.ty, relation)
      }
      (
        Node::Tuple {
          elements, is_readonly, ..
        },
        Node::Tuple {
          elements: others,
          is_readonly: is_other_readonly,
          ..
        },
      ) => {
        if *is_readonly && !is_other_readonly {
          return Some(false);
        }
        if !self.is_tuple_related(elements, others, relation)? {
          return Some(false);
        }
        // TypeScript also compares the types for all indexes.
        let (element, other) = (self.element(source)?, self.element(target)?);
        self.is_related(element, other, relation)
      }
      (Node::Function(_) | Node::Signature(_), Node::Function(_) | Node::Signature(_)) => {
        let (mut params, required, rest) = self.parameters(&first);
        let (mut others, other_required, other_rest) = self.parameters(&second);
        // A rest array supplies its element type at every remaining position.
        if rest {
          params.resize(others.len().max(params.len()), *params.last()?);
        }
        if other_rest {
          others.resize(params.len().max(others.len()), *others.last()?);
        }
        let count = if relation == Relation::StrictSubtype {
          params.len()
        } else {
          required
        };
        if count > others.len() {
          return Some(false);
        }
        if !self.is_accepting(&params, &others, &second, relation)? {
          return Some(false);
        }
        // `(v?: T) => void` accepts the same values as `(v: T) => void`, but it comes after it in a strict order.
        for index in required..other_required.min(params.len()) {
          if relation == Relation::StrictSubtype && self.is_related(params[index], others[index], relation)? {
            return Some(false);
          }
        }
        // TypeScript asks the target first.
        let target = self.result(&second)?;
        if matches!(&self.nodes[target], Node::Plain(ty) if *ty == Type::fixed(Literal::Void)) {
          return Some(true);
        }
        let source = self.result(&first)?;
        self.is_related(source, target, relation)
      }
      (Node::Object(first), Node::Object(second)) => {
        let (source, target) = (self.objects[*first].props.clone(), self.objects[*second].props.clone());
        let has = |props: &[(Atom, NodeId)], name| props.iter().any(|(key, _)| key == name);
        let is_partial = self.objects[*second].is_partial;
        if !is_partial
          && target.iter().any(|(name, _)| {
            !self.objects[*second].optionals.contains(name)
              && (self.objects[*first].is_partial
                || self.objects[*first].optionals.contains(name)
                || !has(&source, name))
          })
        {
          return Some(false);
        }
        if self.objects[*second].is_literal && source.iter().any(|(name, _)| !has(&target, name)) {
          return Some(false);
        }
        for (name, other) in &target {
          let Some(ty) = source.iter().find(|(key, _)| key == name).map(|(_, ty)| *ty) else {
            continue;
          };
          if !self.is_related(ty, *other, relation)? {
            return Some(false);
          }
        }
        Some(true)
      }
      (
        Node::Array { is_readonly, .. } | Node::Tuple { is_readonly, .. },
        Node::Picked {
          is_optional,
          list,
          mapped,
        },
      ) => {
        if !self.is_list(*list) {
          return self.is_list_of_union(source, *list, relation);
        }
        let list = &self.picked_list(*list, *mapped)?;
        // Only a list that code can change has some of the methods.
        if *is_readonly && !is_optional && self.is_mutable_list(*list)? {
          return Some(false);
        }
        if let Node::Tuple { elements: others, .. } = &self.nodes[*list] {
          let others = others.clone();
          let Node::Tuple { elements, .. } = &first else {
            return Some(false);
          };
          if !self.is_tuple_related(elements, &others, relation)? {
            return Some(false);
          }
        }
        self.compare_members(source, *list)?;
        let (element, other) = (self.element(source)?, self.element(*list)?);
        self.is_related(element, other, relation)
      }
      (
        Node::Generator {
          yielded,
          returned,
          is_async,
        },
        Node::Iterable {
          element,
          is_async: other,
          slots,
          ..
        },
      ) if is_async == other => {
        if let Some(end) = slots[0]
          && !self.is_related(*returned, end, relation)?
        {
          return Some(false);
        }
        // A generator with no typed next destination accepts any input.
        if let Some(input) = slots[1] {
          let unknown = self.add(Node::Unknown);
          if !self.is_related(input, unknown, relation)? {
            return Some(false);
          }
        }
        self.is_related(*yielded, *element, relation)
      }
      (
        Node::Array { .. } | Node::Tuple { .. },
        Node::Iterable {
          element: other,
          is_async: false,
          needs_next: false,
          ..
        },
      ) => {
        let element = self.element(source)?;
        self.is_related(element, *other, relation)
      }
      (
        Node::Generator {
          yielded: source,
          returned,
          is_async,
        },
        Node::Generator {
          yielded: target,
          returned: end,
          is_async: other,
        },
      ) if is_async == other => {
        Some(self.is_related(*source, *target, relation)? && self.is_related(*returned, *end, relation)?)
      }
      (Node::Promise(source), Node::Promise(target)) => self.is_related(*source, *target, relation),
      (Node::Picked { .. }, _) | (_, Node::Picked { .. }) => None,
      // They have different members.
      _ => Some(false),
    }
  }

  fn is_tuple_related(
    &mut self,
    elements: &[TupleElement],
    others: &[TupleElement],
    relation: Relation,
  ) -> Option<bool> {
    let (_, limit) = tuple_length(elements);
    let (other_required, other_limit) = tuple_length(others);
    if limit.is_some_and(|limit| limit < other_required)
      || other_limit.is_some_and(|other| limit.is_none_or(|limit| limit > other))
    {
      return Some(false);
    }
    let (start, end) = tuple_ends(others);
    for (index, element) in elements.iter().enumerate() {
      let position = if other_limit.is_some() || index < start {
        index
      } else {
        others.len() - 1 - end.min(elements.len() - 1 - index)
      };
      let other = &others[position];
      let is_required = |element: &TupleElement| !element.is_optional && !element.is_rest;
      if is_required(other) && !is_required(element) || !self.is_related(element.ty, other.ty, relation)? {
        return Some(false);
      }
    }
    Some(true)
  }

  /// Compares all members of two lists, such as the method `map()`. If code can only change one of the lists, these are methods
  /// of two interfaces. TypeScript then infers the type parameters of `map<U>()` from the other method.
  fn compare_members(&mut self, source: NodeId, target: NodeId) -> Option<()> {
    let is_readonly = |node: &Node| match node {
      Node::Array { is_readonly, .. } | Node::Tuple { is_readonly, .. } => Some(*is_readonly),
      _ => None,
    };
    let target = self.normalized(target)?;
    let (Some(first), Some(second)) = (is_readonly(&self.nodes[source]), is_readonly(&self.nodes[target])) else {
      return Some(());
    };
    let (element, other) = (self.element(source)?, self.element(target)?);
    if first == second {
      return self.is_related(element, other, Relation::Assignable).map(|_| ());
    }
    self.infer_results(other, element)
  }

  /// Looks for type parameters in a type that has none here, but this needs the results of functions. TypeScript only reads the
  /// result of the source if the one of the target can have type parameters.
  pub(super) fn infer_results(&mut self, source: NodeId, target: NodeId) -> Option<()> {
    self.spend()?;
    if !self.can_have_parameters(target) {
      return Some(());
    }
    match (self.nodes[source].clone(), self.nodes[target].clone()) {
      (_, Node::Union(targets)) => {
        let mut pairs = vec![];
        let sources = self.members(source);
        for target in &targets {
          for source in &sources {
            if self.is_related(*source, *target, Relation::Identity)? {
              self.infer_results(*source, *target)?;
              pairs.push((*source, *target));
            }
          }
        }
        let (mut others, targets) = without_pairs(sources.clone(), targets, &pairs);
        if others.is_empty() {
          others = sources;
        }
        for target in targets {
          for source in &others {
            self.infer_results(*source, target)?;
          }
        }
      }
      (Node::Union(sources), _) => {
        for source in sources {
          self.infer_results(source, target)?;
        }
      }
      (first @ (Node::Function(_) | Node::Signature(_)), second @ (Node::Function(_) | Node::Signature(_))) => {
        if let (Node::Function(left), Node::Function(right)) = (&first, &second) {
          let params = self.functions[*left].params.clone();
          let targets = self.functions[*right].params.clone();
          for (param, other) in params.into_iter().zip(targets) {
            self.infer_results(other, param)?;
          }
        }
        let target = self.result(&second)?;
        if self.can_have_parameters(target) {
          let source = self.result(&first)?;
          self.infer_results(source, target)?;
        }
      }
      (Node::Array { .. } | Node::Tuple { .. }, Node::Array { .. } | Node::Tuple { .. }) => {
        let (source, target) = (self.element(source)?, self.element(target)?);
        self.infer_results(source, target)?;
      }
      (Node::Object(source), Node::Object(target)) => {
        let source = self.objects[source].props.clone();
        for (name, ty) in self.objects[target].props.clone() {
          if let Some((_, other)) = source.iter().find(|(key, _)| *key == name) {
            self.infer_results(*other, ty)?;
          }
        }
      }
      (
        Node::Generator {
          yielded: source,
          returned,
          ..
        },
        Node::Generator {
          yielded: target,
          returned: end,
          ..
        },
      ) => {
        self.infer_results(source, target)?;
        self.infer_results(returned, end)?;
      }
      (Node::Promise(source), Node::Promise(target)) => self.infer_results(source, target)?,
      _ => {}
    }
    Some(())
  }

  /// Whether TypeScript looks for type parameters in a type. Only the types without own declarations cannot have any.
  fn can_have_parameters(&self, id: NodeId) -> bool {
    let is_possible = |ty: &NodeId| self.can_have_parameters(*ty);
    match &self.nodes[id] {
      Node::Generator { yielded, returned, .. } => is_possible(yielded) || is_possible(returned),
      Node::Array { element, .. } | Node::Promise(element) => is_possible(element),
      Node::Function(_)
      | Node::Hollow(_)
      | Node::Mapped(_)
      | Node::Object(_)
      | Node::Picked { .. }
      | Node::Signature(_)
      | Node::Unresolved(_) => true,
      Node::Intersection(types) | Node::Union(types) => types.iter().any(is_possible),
      Node::Tuple { elements, .. } => elements.iter().any(|element| is_possible(&element.ty)),
      _ => false,
    }
  }

  /// Whether a list has the members that several lists have in common, e.g. for `Pick<T[] | [1], keyof (T[] | [1])>`.
  fn is_list_of_union(&mut self, source: NodeId, id: NodeId, relation: Relation) -> Option<bool> {
    let all = self.common_element(id)?;
    let is_mutable = self.is_mutable_list(source)?;
    let lists = self.members(id);
    let mut others = vec![];
    let mut has_mutable_members = true;
    for list in &lists {
      others.push(self.element(*list)?);
      has_mutable_members = has_mutable_members && self.is_mutable_list(*list)?;
    }
    if has_mutable_members && !is_mutable {
      return Some(false);
    }
    let element = self.element(source)?;
    if !self.is_related(element, all, relation)? {
      return Some(false);
    }
    // Each method has to be one of the methods of the lists.
    for (list, other) in lists.iter().zip(others) {
      if self.is_related(element, other, relation)? {
        self.compare_members(source, *list)?;
        return Some(true);
      }
    }
    Some(false)
  }

  /// Whether the parameters of a function accept everything that another function type accepts.
  fn is_accepting(&mut self, params: &[NodeId], others: &[NodeId], target: &Node, relation: Relation) -> Option<bool> {
    let is_bivariant = matches!(target, Node::Function(index) if self.functions[*index].is_bivariant);
    for (param, other) in params.iter().zip(others) {
      let is_accepted = param == other
        || is_bivariant && self.is_related(*param, *other, relation)?
        || self.is_related(*other, *param, relation)?;
      if !is_accepted {
        return Some(false);
      }
    }
    Some(true)
  }

  /// The parameters of a function type, and the number of the ones that a call needs.
  fn parameters(&self, function: &Node) -> (Vec<NodeId>, usize, bool) {
    match function {
      Node::Function(index) => {
        let function = &self.functions[*index];
        (function.params.clone(), function.required, function.has_rest)
      }
      _ => (vec![], 0, false),
    }
  }

  /// The result of a function type. TypeScript might need it for the first time.
  pub fn result(&mut self, function: &Node) -> Option<NodeId> {
    match function {
      Node::Function(index) => self.ask(*index),
      Node::Signature(result) => Some(*result),
      _ => None,
    }
  }

  /// Whether no list can have the lengths of all these tuples.
  fn has_no_length(&self, types: &[NodeId]) -> bool {
    let lengths = types.iter().filter_map(|ty| match &self.nodes[*ty] {
      Node::Tuple { elements, .. } => {
        let (required, limit) = tuple_length(elements);
        Some((required, limit?))
      }
      _ => None,
    });
    let common = lengths.reduce(|left, right| (left.0.max(right.0), left.1.min(right.1)));
    common.is_some_and(|(required, limit)| required > limit)
  }

  /// Whether code can change a list with this type. This is also so for a type parameter with such a constraint.
  pub fn is_mutable_list(&mut self, id: NodeId) -> Option<bool> {
    match self.nodes[id].clone() {
      Node::Any => Some(false),
      Node::Intersection(types) => {
        // TypeScript asks whether code can use the type as such a list, which is always so for `never`.
        if self.has_no_length(&types) {
          return Some(true);
        }
        for ty in types {
          if self.is_mutable_list(ty)? {
            return Some(true);
          }
        }
        Some(false)
      }
      Node::Array { is_readonly, .. } | Node::Tuple { is_readonly, .. } => Some(!is_readonly),
      Node::Mapped(mapped) => {
        let apparent = self.apparent_mapped(id, mapped)?;
        if apparent != id {
          return self.is_mutable_list(apparent);
        }
        if self.is_optional_mapping(mapped) {
          return Some(false);
        }
        // `Pick<Readonly<T>, keyof T>` has all methods of the constraint of `T`.
        match (mapped.keys, &self.nodes[mapped.object]) {
          (MappedKeys::All, Node::Mapped(_)) => self.is_mutable_list(mapped.object),
          (MappedKeys::Given(keys), _) => match self.nodes[keys] {
            Node::Keys(object) => match self.base_constraint(object)? {
              Some(constraint) => self.is_mutable_list(constraint),
              None => Some(false),
            },
            _ => Some(false),
          },
          _ => Some(false),
        }
      }
      Node::Picked { list, mapped, .. } => {
        let list = self.picked_list(list, mapped)?;
        self.is_mutable_list(list)
      }
      Node::Union(types) => {
        for ty in types {
          if !self.is_mutable_list(ty)? {
            return Some(false);
          }
        }
        Some(true)
      }
      _ => Some(false),
    }
  }

  /// Whether the place of a literal keeps its type.
  pub fn is_literal_place(&mut self, value: NodeId, place: NodeId) -> Option<bool> {
    let Node::Plain(literal) = self.nodes[value].clone() else {
      return Some(false);
    };
    match self.nodes[place].clone() {
      Node::Intersection(types) | Node::Union(types) => {
        for ty in types {
          if self.is_literal_place(value, ty)? {
            return Some(true);
          }
        }
        Some(false)
      }
      Node::Awaited(_) | Node::Member(..) | Node::NoInfer(_) | Node::Parameter(_) => {
        let Some(constraint) = self.base_constraint(place)? else {
          return Some(false);
        };
        let has_base = self.members(constraint).into_iter().any(|ty| match &self.nodes[ty] {
          Node::Plain(ty) => *ty == literal.base() || literal.base().members().contains(ty),
          _ => false,
        });
        if has_base {
          return Some(true);
        }
        self.is_literal_place(value, constraint)
      }
      Node::Keys(_) => Some(literal.base() == Type::String),
      Node::Plain(ty) => Some(ty.is_unit() && !ty.is_nullish() && ty.base() == literal.base()),
      _ => Some(false),
    }
  }

  /// The literal type if its place keeps it, or a wider one.
  pub fn placed_literal(&mut self, value: NodeId, place: Option<NodeId>) -> Option<NodeId> {
    let Node::Plain(literal) = self.nodes[value].clone() else {
      return Some(value);
    };
    if let Some(place) = place
      && self.is_literal_place(value, place)?
    {
      return Some(value);
    }
    if literal.is_nullish() {
      return Some(value);
    }
    self.plain(literal.base())
  }

  /// The type for one without parts. A union such as `boolean` has several of them.
  pub fn plain(&mut self, ty: Type) -> Option<NodeId> {
    let types: Vec<_> = ty
      .members()
      .iter()
      .map(|ty| self.add(Node::Plain(ty.clone())))
      .collect();
    self.union(&types, Reduction::None)
  }
}
