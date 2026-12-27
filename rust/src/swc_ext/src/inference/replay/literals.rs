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

#[derive(PartialEq)]
pub(super) enum LiteralKind {
  Array(Vec<usize>),
  Function(usize),
  Object(Vec<(Atom, usize)>),
  /// Any other value and its type.
  Value(NodeId),
}

pub(super) struct ArgumentLiteral {
  /// The position of the argument in the call.
  pub argument: usize,
  pub kind: LiteralKind,
  /// The literal around this one, and the position in it.
  pub parent: Option<(usize, usize)>,
}

/// What a function of the argument returns.
#[derive(Clone, Copy)]
pub(super) enum Returned {
  /// A literal with parts, whose type depends on its place.
  Part(usize),
  /// The literal type of a value, or something that is the same in each place without a signature.
  Value(NodeId),
}

/// A function that needs nothing from its place to know its parameters.
pub(super) struct ArgumentFunction {
  /// The address of its body.
  pub address: usize,
  is_checked: bool,
  /// Whether it is no arrow function, so that it could use the `this` of its place.
  pub is_method: bool,
  is_resolving: bool,
  literal: usize,
  /// The types of the parameters. A call needs the first ones.
  pub params: Vec<NodeId>,
  pub required: usize,
  /// The type of the result, as soon as something asked for it.
  pub result: Option<NodeId>,
  pub returned: Returned,
}

impl ArgumentFunction {
  /// The result can already be known from another reading of the program.
  pub fn new(address: usize, literal: usize, returned: Returned, result: Option<NodeId>) -> Self {
    Self {
      address,
      is_checked: false,
      is_method: false,
      is_resolving: false,
      literal,
      params: vec![],
      required: 0,
      result,
      returned,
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
        if self.skips_methods && self.has_method(literal) {
          // The result of an arrow function with a method in it can still say something about the other parts of the result.
          if let Returned::Part(part) = self.functions[function].returned
            && !self.functions[function].is_method
            && matches!(self.place_signature(literal)?, PlaceSignature::Result(place) if self.is_generic(place))
          {
            self.create(part)?;
          }
          return Some(self.add(Node::Skipped));
        }
        if !std::mem::replace(&mut self.functions[function].is_checked, true)
          && self.functions[function].result.is_none()
          && !self.functions[function].is_resolving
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

  /// Whether a part of the argument has a method.
  pub fn has_method(&self, literal: usize) -> bool {
    match &self.literals[literal].kind {
      LiteralKind::Array(elements) => elements.iter().any(|element| self.has_method(*element)),
      LiteralKind::Function(function) => {
        let function = &self.functions[*function];
        function.is_method || matches!(function.returned, Returned::Part(part) if self.has_method(part))
      }
      LiteralKind::Object(props) => props.iter().any(|(_, value)| self.has_method(*value)),
      LiteralKind::Value(_) => false,
    }
  }

  fn create_array(&mut self, literal: usize, elements: &[usize]) -> Option<NodeId> {
    let is_const = self.is_const(literal)?;
    let place = self.place_of_members(literal, false)?;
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
      // TypeScript makes the type of the literal from this one.
      self.array(element, false);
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
    let elements: Vec<_> = elements.collect();
    let is_readonly = is_const && !is_mutable;
    self.add(Node::Tuple {
      elements: elements.clone(),
      is_literal: false,
      is_readonly,
    });
    Some(self.add(Node::Tuple {
      elements,
      is_literal: true,
      is_readonly,
    }))
  }

  /// The type of a value in a literal, which widens unless its place keeps it.
  fn create_part(&mut self, literal: usize) -> Option<NodeId> {
    let ty = self.create(literal)?;
    if !matches!(self.nodes[ty], Node::Plain(_)) || self.is_const(literal)? {
      return Some(ty);
    }
    let place = self.place(literal, false)?;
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
      if matches!(self.literals[literal].kind, LiteralKind::Function(_)) {
        // The code of a function has its own place.
        return Some(false);
      }
      if let Some(place) = self.place(literal, false)?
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

  /// The type that the place of a part asks for. The place for the signature of a function already knows what the arguments
  /// before this one tell about the type parameters.
  #[allow(clippy::option_option)]
  fn place(&mut self, literal: usize, for_signature: bool) -> Option<Option<NodeId>> {
    self.spend()?;
    let Some((parent, index)) = self.literals[literal].parent else {
      let argument = self.literals[literal].argument;
      return Some(match self.step {
        Step::Create(current) if current != argument => None,
        Step::Compare => None,
        Step::Create(_) | Step::Finish => {
          let place = self.places[argument];
          Some(if for_signature {
            self.with_arguments_so_far(place)?
          } else {
            place
          })
        }
      });
    };
    if matches!(self.literals[parent].kind, LiteralKind::Function(_)) {
      return self.place_of_result(parent);
    }
    let Some(place) = self.place_of_members(parent, for_signature)? else {
      return Some(None);
    };
    match &self.literals[parent].kind {
      LiteralKind::Array(_) => {
        let place = self.map_union(place, |symbols, ty| symbols.element_place(ty, index))?;
        self.place_so_far(place, for_signature)
      }
      LiteralKind::Object(props) => {
        let name = props[index].0.clone();
        let props = props.iter().filter(|(_, part)| self.is_unit_literal(*part));
        let units: Vec<_> = props.map(|(name, _)| name.clone()).collect();
        let is_other_object = |ty: &NodeId| match &self.nodes[*ty] {
          // A property with a literal type can exclude some of the objects.
          Node::Object(index) => {
            let mut props = self.objects[*index].props.iter();
            props.any(|(name, ty)| units.contains(name) && self.has_unit(*ty))
          }
          _ => false,
        };
        let is_object = |ty: &&NodeId| matches!(self.nodes[**ty], Node::Object(_));
        let types = self.members(place);
        if types.iter().filter(is_object).count() > 1 && types.iter().any(is_other_object) {
          return None;
        }
        let place = self.map_union(place, |symbols, ty| symbols.member_place(ty, &name))?;
        self.place_so_far(place, for_signature)
      }
      _ => None,
    }
  }

  fn is_unit_literal(&self, literal: usize) -> bool {
    matches!(self.literals[literal].kind, LiteralKind::Value(ty) if self.has_unit(ty))
  }

  fn has_unit(&self, id: NodeId) -> bool {
    let is_unit = |ty: &NodeId| matches!(&self.nodes[*ty], Node::Plain(ty) if ty.is_unit());
    self.members(id).iter().any(is_unit)
  }

  #[allow(clippy::option_option)]
  fn place_so_far(&mut self, place: Option<NodeId>, for_signature: bool) -> Option<Option<NodeId>> {
    match place {
      Some(place) if for_signature => self.with_arguments_so_far(place).map(Some),
      place => Some(place),
    }
  }

  /// The place with the type arguments that the arguments before the current one tell. TypeScript only looks into unions and
  /// intersections for the type parameters.
  fn with_arguments_so_far(&mut self, id: NodeId) -> Option<NodeId> {
    if !self.is_generic(id) || self.inferred.iter().all(|inferred| inferred.candidates.is_empty()) {
      return Some(id);
    }
    let args = (0..self.params.len()).map(|index| self.type_argument(index));
    let args: Vec<_> = args.collect::<Option<_>>()?;
    self.instantiate_parameters(id, &args)
  }

  fn instantiate_parameters(&mut self, id: NodeId, args: &[NodeId]) -> Option<NodeId> {
    match self.nodes[id].clone() {
      Node::Intersection(types) => {
        let types = types.into_iter().map(|ty| self.instantiate_parameters(ty, args));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        self.intersection(&types)
      }
      Node::Keys(_) | Node::Member(..) | Node::NoInfer(_) | Node::Parameter(_) => self.instantiate(id, args),
      Node::Union(types) => {
        let types = types.into_iter().map(|ty| self.instantiate_parameters(ty, args));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        self.union(&types, Reduction::None)
      }
      _ => Some(id),
    }
  }

  /// The place of what a function returns.
  #[allow(clippy::option_option)]
  fn place_of_result(&mut self, literal: usize) -> Option<Option<NodeId>> {
    match self.place_signature(literal)? {
      // The function can be its own place after the call has its type arguments.
      PlaceSignature::Function(place) if self.functions[place].is_resolving => Some(None),
      PlaceSignature::Function(place) => self.ask(place).map(Some),
      PlaceSignature::None => Some(None),
      PlaceSignature::Result(place) => Some(Some(place)),
    }
  }

  /// The place of a literal with the members that its type has.
  #[allow(clippy::option_option)]
  fn place_of_members(&mut self, literal: usize, for_signature: bool) -> Option<Option<NodeId>> {
    let Some(place) = self.place(literal, for_signature)? else {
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
    let LiteralKind::Function(function) = self.literals[literal].kind else {
      return None;
    };
    // A signature with fewer parameters than the function needs does not count.
    let required = self.functions[function].required;
    let Some(place) = self.place_of_members(literal, true)? else {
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
          Node::Function(function) if self.functions[function].params.len() >= required => {
            signatures.push(PlaceSignature::Function(function));
          }
          Node::Signature(result) if required == 0 => signatures.push(PlaceSignature::Result(result)),
          _ => {}
        }
      }
      if signatures.len() > 1 {
        // TypeScript makes a single signature of them.
        let mut results = vec![];
        for signature in signatures {
          results.push(match signature {
            PlaceSignature::Function(function) => self.ask(function)?,
            PlaceSignature::None => return None,
            PlaceSignature::Result(result) => result,
          });
        }
        signatures = vec![PlaceSignature::Result(self.intersection(&results)?)];
      }
      found.extend(signatures);
    }
    let parameters = |signature: &PlaceSignature| match signature {
      PlaceSignature::Function(function) => self.functions[*function].params.clone(),
      _ => vec![],
    };
    if found
      .iter()
      .any(|signature| parameters(signature) != parameters(&found[0]))
    {
      // These signatures are not the same, so that the place has none.
      return Some(PlaceSignature::None);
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
        // A type that a comparison does not know stays, too, which rarely makes a difference.
        let result = match self.union(&results, Reduction::Subtype) {
          Some(result) => Some(result),
          None => self.union(&results, Reduction::Literal),
        };
        result.map(PlaceSignature::Result)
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
    let literal = self.functions[function].literal;
    let value = match self.functions[function].returned {
      Returned::Part(part) => {
        // This is the type of a variable with this value, too.
        let result = self.create(part)?;
        let result = self.widen(result)?;
        self.functions[function].is_resolving = false;
        self.functions[function].result = Some(result);
        return Some(result);
      }
      Returned::Value(value) => value,
    };
    let signature = self.place_signature(literal)?;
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
