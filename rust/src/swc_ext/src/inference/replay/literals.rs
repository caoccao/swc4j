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

//! The parts of an argument, their types and what their places say about them.

use swc_atoms::Atom;

use super::nodes::{MappedKeys, MappedNode, Node, NodeId, Reduction, Replay, Step, TupleElement};
use super::relations::tuple_ends;
use crate::inference::library_has_member;

pub(super) enum LiteralKind {
  Array(Vec<usize>),
  Function(usize),
  Object(Vec<(Atom, usize)>),
  /// Any other value and its type.
  Value(NodeId),
}

pub(super) struct ArgumentLiteral {
  pub kind: LiteralKind,
  /// The literal around this one, and the position in it.
  pub parent: Option<(usize, usize)>,
}

/// A function without parameters that returns a literal, or something that is the same in each place without a signature.
pub(super) struct ArgumentFunction {
  /// The address of its body.
  pub address: usize,
  is_checked: bool,
  literal: usize,
  /// The type of the result, as soon as something asked for it.
  pub result: Option<NodeId>,
  is_resolving: bool,
  /// The literal type of the value that it returns.
  pub value: NodeId,
}

impl ArgumentFunction {
  /// The result can already be known from another reading of the program.
  pub fn new(address: usize, literal: usize, value: NodeId, result: Option<NodeId>) -> Self {
    Self {
      address,
      is_checked: false,
      is_resolving: false,
      literal,
      result,
      value,
    }
  }
}

/// The signature that the place of a function has.
enum PlaceSignature {
  Function(usize),
  None,
  Result(NodeId),
}

impl Replay {
  /// The type that TypeScript gives to a part of the argument.
  pub fn create(&mut self, literal: usize) -> Option<NodeId> {
    self.spend()?;
    match &self.literals[literal].kind {
      LiteralKind::Array(elements) => {
        let elements = elements.clone();
        self.create_array(literal, &elements)
      }
      LiteralKind::Function(function) => {
        let function = *function;
        if !std::mem::replace(&mut self.functions[function].is_checked, true)
          && self.functions[function].result.is_none()
          && !matches!(self.place_signature(literal)?, PlaceSignature::None)
        {
          // TypeScript looks at the result at once if the place says something about it.
          self.ask(function)?;
        }
        Some(self.add(Node::Function(function)))
      }
      LiteralKind::Object(props) => {
        let props = props.clone();
        let is_const = self.is_const(literal)?;
        let mut types = vec![];
        for (name, value) in props {
          types.push((name, self.create_part(value)?));
        }
        Some(self.object(types, true, is_const))
      }
      LiteralKind::Value(ty) => Some(*ty),
    }
  }

  fn create_array(&mut self, literal: usize, elements: &[usize]) -> Option<NodeId> {
    let is_const = self.is_const(literal)?;
    let place = self.place_of_members(literal)?;
    let is_tuple = is_const
      || match place {
        Some(place) => self.has_tuple(place)?,
        None => false,
      };
    let mut types = vec![];
    for element in elements {
      types.push(self.create_part(*element)?);
    }
    if !is_tuple {
      let element = self.union(&types, Reduction::Subtype)?;
      return Some(self.add(Node::Array {
        element,
        is_literal: true,
        is_readonly: false,
      }));
    }
    let mut is_mutable = false;
    for place in place.map(|place| self.members(place)).into_iter().flatten() {
      is_mutable = is_mutable || self.is_mutable_list(place)?;
    }
    let elements = types.into_iter().map(|ty| TupleElement {
      is_optional: false,
      is_rest: false,
      ty,
    });
    let elements = elements.collect();
    Some(self.add(Node::Tuple {
      elements,
      is_literal: true,
      is_readonly: is_const && !is_mutable,
    }))
  }

  /// The type of a value in a literal, which widens unless its place keeps it.
  fn create_part(&mut self, literal: usize) -> Option<NodeId> {
    let ty = self.create(literal)?;
    if !matches!(self.nodes[ty], Node::Plain(_)) || self.is_const(literal)? {
      return Some(ty);
    }
    let place = self.place(literal)?;
    self.placed_literal(ty, place)
  }

  /// Whether a list in a place is a tuple.
  fn has_tuple(&mut self, place: NodeId) -> Option<bool> {
    for ty in self.members(place) {
      let is_tuple = match &self.nodes[ty] {
        // This is a mapped type of the library with `keyof T`, although its object can have other keys.
        Node::Mapped(mapped) if mapped.keys == MappedKeys::All => true,
        Node::Tuple { .. } => true,
        _ => self.has_first_member(ty)?,
      };
      if is_tuple {
        return Some(true);
      }
    }
    Some(false)
  }

  /// Whether a type has a member with the name `0`.
  fn has_first_member(&mut self, id: NodeId) -> Option<bool> {
    match self.nodes[id].clone() {
      Node::Intersection(types) => {
        for ty in types {
          if self.has_first_member(ty)? {
            return Some(true);
          }
        }
        Some(false)
      }
      // `Pick<T, keyof T>` has the members of the constraint of `T`.
      Node::Mapped(mapped) => {
        let keys = self.mapped_keys(mapped);
        match self.nodes[keys] {
          Node::Keys(object) => match self.base_constraint(object)? {
            Some(constraint) => self.has_first_member(constraint),
            None => Some(false),
          },
          _ => Some(false),
        }
      }
      Node::Picked { list, .. } => self.has_first_member(list),
      Node::Tuple { elements, .. } => Some(elements.first().is_some_and(|element| !element.is_rest)),
      _ => Some(false),
    }
  }

  /// Whether the literal is one as with `as const`.
  fn is_const(&mut self, literal: usize) -> Option<bool> {
    let mut current = Some(literal);
    while let Some(literal) = current {
      self.spend()?;
      if !matches!(self.literals[literal].kind, LiteralKind::Function(_))
        && let Some(place) = self.place(literal)?
        && self.is_const_place(place)
      {
        return Some(true);
      }
      current = self.literals[literal].parent.map(|(parent, _)| parent);
    }
    Some(false)
  }

  /// Whether a type stands for the type argument of a type parameter such as `const T`.
  fn is_const_place(&mut self, id: NodeId) -> bool {
    match self.nodes[id].clone() {
      Node::Intersection(types) | Node::Union(types) => types.iter().any(|ty| self.is_const_place(*ty)),
      Node::Mapped(mapped) => {
        let keys = self.mapped_keys(mapped);
        match self.nodes[keys] {
          Node::Keys(object) => self.is_const_place(object),
          _ => false,
        }
      }
      Node::Member(ty, _) | Node::NoInfer(ty) => self.is_const_place(ty),
      Node::Parameter(index) => self.params[index].is_const,
      _ => false,
    }
  }

  /// The type that the place of a part asks for.
  #[allow(clippy::option_option)]
  fn place(&mut self, literal: usize) -> Option<Option<NodeId>> {
    self.spend()?;
    let Some((parent, index)) = self.literals[literal].parent else {
      return Some(Some(self.place));
    };
    let Some(place) = self.place_of_members(parent)? else {
      return Some(None);
    };
    match &self.literals[parent].kind {
      LiteralKind::Array(_) => self.map_union(place, |symbols, ty| symbols.element_place(ty, index)),
      LiteralKind::Object(props) => {
        let name = props[index].0.clone();
        let is_object = |ty: &&NodeId| matches!(self.nodes[**ty], Node::Object(_));
        if self.members(place).iter().filter(is_object).count() > 1 {
          // The other properties can exclude some of them.
          return None;
        }
        self.map_union(place, |symbols, ty| symbols.member_place(ty, &name))
      }
      _ => None,
    }
  }

  /// The place of a literal with the members that its type has.
  #[allow(clippy::option_option)]
  fn place_of_members(&mut self, literal: usize) -> Option<Option<NodeId>> {
    let Some(place) = self.place(literal)? else {
      return Some(None);
    };
    self.map_union(place, |symbols, ty| {
      if matches!(symbols.nodes[ty], Node::Mapped(_)) {
        return Some(Some(ty));
      }
      symbols.apparent(ty).map(Some)
    })
  }

  #[allow(clippy::option_option)]
  fn element_place(&mut self, id: NodeId, index: usize) -> Option<Option<NodeId>> {
    match self.nodes[id].clone() {
      Node::Any => Some(Some(id)),
      Node::Array { element, .. } => Some(Some(element)),
      Node::Intersection(types) => {
        let mut places = vec![];
        let mut iterables = vec![];
        let mut others = vec![];
        let mut has_member = false;
        for ty in types {
          match self.nodes[ty] {
            Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } if self.has_member(ty, index) => {
              has_member = true;
              places.extend(self.element_place(ty, index)?);
            }
            Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } => others.push(ty),
            Node::Iterable(_) => iterables.push(ty),
            Node::Mapped(_) => places.extend(self.element_place(ty, index)?),
            _ => {}
          }
        }
        // The type of all elements only counts if no part has a member with this name.
        for ty in others.into_iter().filter(|_| !has_member) {
          places.extend(match self.element_place(ty, index)? {
            None if self.is_list(ty) => Some(self.element(ty)?),
            place => place,
          });
        }
        if let (true, [iterable, more @ ..]) = (places.is_empty(), iterables.as_slice()) {
          if !more.is_empty() {
            return None;
          }
          return self.element_place(*iterable, index);
        }
        self.common_place(places)
      }
      Node::Iterable(ty) => Some(Some(ty)),
      Node::Mapped(_) => self.member_of_mapped(id, Some(index)).map(Some),
      Node::Picked { list, is_optional, .. } => {
        let place = self.element_place(list, index)?;
        match place {
          Some(place) if is_optional => {
            let undefined = self.undefined();
            self.union(&[place, undefined], Reduction::None).map(Some)
          }
          place => Some(place),
        }
      }
      Node::Tuple { elements, .. } => {
        let (start, _) = tuple_ends(&elements);
        let element = elements.get(index.min(start));
        if elements.len() > start + 1 && index >= start {
          return None;
        }
        Some(element.map(|element| element.ty))
      }
      _ => Some(None),
    }
  }

  /// Whether a list has an element with this index in all of its values.
  fn has_member(&self, id: NodeId, index: usize) -> bool {
    match &self.nodes[id] {
      Node::Picked { list, .. } => self.has_member(*list, index),
      Node::Tuple { elements, .. } => index < tuple_ends(elements).0,
      _ => false,
    }
  }

  /// What several places in an intersection say together. In one of them, `any` says nothing.
  #[allow(clippy::option_option)]
  fn common_place(&mut self, mut places: Vec<NodeId>) -> Option<Option<NodeId>> {
    if places.is_empty() {
      return Some(None);
    }
    let unknown = self.add(Node::Unknown);
    for place in &mut places {
      if self.nodes[*place] == Node::Any {
        *place = unknown;
      }
    }
    self.intersection(&places).map(Some)
  }

  /// Whether the members of a mapped type can be missing.
  pub fn is_optional_mapping(&self, mut mapped: MappedNode) -> bool {
    loop {
      match (mapped.optional, &self.nodes[mapped.object]) {
        (None, Node::Mapped(inner)) => mapped = *inner,
        (optional, _) => return optional == Some(true),
      }
    }
  }

  #[allow(clippy::option_option)]
  fn member_place(&mut self, id: NodeId, name: &Atom) -> Option<Option<NodeId>> {
    match self.nodes[id].clone() {
      Node::Any => Some(Some(id)),
      Node::Intersection(types) => {
        let mut places = vec![];
        for ty in types {
          places.extend(self.member_place(ty, name)?);
        }
        self.common_place(places)
      }
      Node::Mapped(_) => self.member_of_mapped(id, None).map(Some),
      Node::Object(index) => {
        let mut props = self.objects[index].props.iter();
        Some(props.find(|(key, _)| key == name).map(|(_, ty)| *ty))
      }
      Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } if library_has_member("Array", name) => None,
      _ => Some(None),
    }
  }

  /// The type of a member of a mapped type for a type parameter, e.g. `T[0] | undefined` for `Partial<T>`.
  fn member_of_mapped(&mut self, id: NodeId, index: Option<usize>) -> Option<NodeId> {
    let Node::Mapped(outer) = self.nodes[id] else {
      return None;
    };
    let is_optional = self.is_optional_mapping(outer);
    let member = self.add(Node::Member(outer.object, index));
    if !is_optional {
      return Some(member);
    }
    let undefined = self.undefined();
    self.union(&[member, undefined], Reduction::None)
  }

  /// The signature that the place of a function has.
  fn place_signature(&mut self, literal: usize) -> Option<PlaceSignature> {
    let Some(place) = self.place_of_members(literal)? else {
      return Some(PlaceSignature::None);
    };
    let mut found = vec![];
    for ty in self.members(place) {
      let own = match &self.nodes[ty] {
        Node::Intersection(types) => types.clone(),
        _ => vec![ty],
      };
      let mut signatures = vec![];
      for ty in own {
        match self.nodes[ty] {
          Node::Function(function) => signatures.push(PlaceSignature::Function(function)),
          Node::Signature(result) => signatures.push(PlaceSignature::Result(result)),
          _ => {}
        }
      }
      if signatures.len() > 1 {
        // TypeScript makes a single signature of them.
        let results = signatures.iter().map(|signature| match signature {
          PlaceSignature::Result(result) => Some(*result),
          _ => None,
        });
        let results: Vec<_> = results.collect::<Option<_>>()?;
        signatures = vec![PlaceSignature::Result(self.intersection(&results)?)];
      }
      found.extend(signatures);
    }
    match found.len() {
      0 => Some(PlaceSignature::None),
      1 => found.pop(),
      _ => {
        let mut results = vec![];
        for signature in found {
          match signature {
            PlaceSignature::Function(function) => results.push(self.ask(function)?),
            PlaceSignature::Result(result) => results.push(result),
            PlaceSignature::None => {}
          }
        }
        self.union(&results, Reduction::Literal).map(PlaceSignature::Result)
      }
    }
  }

  /// The type of the result of a function. The first question decides it.
  pub fn ask(&mut self, function: usize) -> Option<NodeId> {
    if let Some(result) = self.functions[function].result {
      return Some(result);
    }
    if std::mem::replace(&mut self.functions[function].is_resolving, true) {
      // The result depends on itself.
      return None;
    }
    let (literal, value) = (self.functions[function].literal, self.functions[function].value);
    let signature = if self.step == Step::Compare {
      PlaceSignature::None
    } else {
      self.place_signature(literal)?
    };
    if matches!(self.nodes[value], Node::Opaque(_))
      && let PlaceSignature::Result(place) = signature
      && self.nodes[place] != Node::Unknown
    {
      return None;
    }
    let result = match signature {
      PlaceSignature::Function(place) if place == function => value,
      PlaceSignature::Function(place) => {
        let place = self.ask(place)?;
        self.placed_literal(value, Some(place))?
      }
      PlaceSignature::None => self.placed_literal(value, None)?,
      PlaceSignature::Result(place) => self.placed_literal(value, Some(place))?,
    };
    self.functions[function].is_resolving = false;
    self.functions[function].result = Some(result);
    Some(result)
  }
}
