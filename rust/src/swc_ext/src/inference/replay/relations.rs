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
          if !self.is_related(source, *ty, relation)? {
            return Some(false);
          }
        }
        for ty in types {
          self.compare_members(source, *ty)?;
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
      (Node::Opaque(_), _) | (_, Node::Opaque(_)) => None,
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
        let is_partial = self.objects[*source].is_partial != self.objects[*target].is_partial;
        let (source, target) = (self.objects[*source].props.clone(), self.objects[*target].props.clone());
        if source.len() != target.len() || is_partial {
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
      (Node::Opaque(_), Node::Opaque(_)) => None,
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
        let (params, required) = self.parameters(&first);
        let (others, _) = self.parameters(&second);
        let count = if relation == Relation::StrictSubtype {
          params.len()
        } else {
          required
        };
        if count > others.len() {
          return Some(false);
        }
        if params.iter().zip(&others).any(|(param, other)| param != other) {
          return None;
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
        if self.objects[*first].is_partial && !is_partial
          || !is_partial && target.iter().any(|(name, _)| !has(&source, name))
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
      (Node::Array { .. } | Node::Tuple { .. }, Node::Iterable(other)) => {
        let element = self.element(source)?;
        self.is_related(element, *other, relation)
      }
      (Node::Picked { .. }, _) | (_, Node::Iterable(_) | Node::Picked { .. }) => None,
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
    let (required, limit) = tuple_length(elements);
    let (other_required, other_limit) = tuple_length(others);
    if required < other_required && limit.is_some_and(|limit| limit < other_required) {
      return Some(false);
    }
    if let Some(other_limit) = other_limit
      && limit.is_none_or(|limit| limit > other_limit)
    {
      return Some(false);
    }
    limit?;
    let (start, end) = tuple_ends(others);
    for (index, element) in elements.iter().enumerate() {
      let other = if index < start {
        &others[index]
      } else if elements.len() - index <= end {
        &others[others.len() - (elements.len() - index)]
      } else {
        &others[start]
      };
      if element.is_optional && !other.is_optional && !other.is_rest {
        return Some(false);
      }
      if !self.is_related(element.ty, other.ty, relation)? {
        return Some(false);
      }
    }
    Some(elements.len() >= other_required)
  }

  /// Compares all members of two lists, such as the method `map()`. If code can only change one of the lists, these are methods
  /// of two interfaces. TypeScript then matches their types with each other, which needs the results of all functions.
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
    self.compare_results(element, other)
  }

  /// Asks for the results of the functions that are in the same places of two types.
  fn compare_results(&mut self, source: NodeId, target: NodeId) -> Option<()> {
    self.spend()?;
    match (self.nodes[source].clone(), self.nodes[target].clone()) {
      (first @ (Node::Function(_) | Node::Signature(_)), second @ (Node::Function(_) | Node::Signature(_))) => {
        let (source, target) = (self.result(&first)?, self.result(&second)?);
        self.compare_results(source, target)?;
      }
      (Node::Array { .. } | Node::Tuple { .. }, Node::Array { .. } | Node::Tuple { .. }) => {
        let (source, target) = (self.element(source)?, self.element(target)?);
        self.compare_results(source, target)?;
      }
      (Node::Object(source), Node::Object(target)) => {
        for (name, ty) in self.objects[source].props.clone() {
          let mut props = self.objects[target].props.iter();
          if let Some(other) = props.find(|(key, _)| *key == name).map(|(_, ty)| *ty) {
            self.compare_results(ty, other)?;
          }
        }
      }
      (Node::Union(_), _) | (_, Node::Union(_)) => {
        for source in self.members(source) {
          for target in self.members(target) {
            self.compare_results(source, target)?;
          }
        }
      }
      _ => {}
    }
    Some(())
  }

  /// The parameters of a function type, and the number of the ones that a call needs.
  fn parameters(&self, function: &Node) -> (Vec<NodeId>, usize) {
    match function {
      Node::Function(index) => (self.functions[*index].params.clone(), self.functions[*index].required),
      _ => (vec![], 0),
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

  /// Whether code can change a list with this type. This is also so for a type parameter with such a constraint.
  pub fn is_mutable_list(&mut self, id: NodeId) -> Option<bool> {
    match self.nodes[id].clone() {
      Node::Any => Some(false),
      Node::Intersection(types) => {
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
      Node::Member(..) | Node::NoInfer(_) | Node::Parameter(_) => {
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
