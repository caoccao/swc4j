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

use super::nodes::{MappedKeys, MappedNode, MemberName, Node, NodeId, Reduction, Replay, Step, TupleElement};
use super::relations::{Relation, tuple_ends};
use crate::inference::library_has_member;
use crate::inference::types::Type;

/// An element of an array literal.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct ArrayPart {
  pub is_spread: bool,
  pub literal: usize,
}

/// Where an element is in its literal.
#[derive(Clone, Copy)]
struct ElementPosition {
  count: usize,
  /// The first and the last spread element.
  first: Option<usize>,
  index: usize,
  last: Option<usize>,
}

impl ElementPosition {
  /// Whether nothing before the element can move it.
  fn is_known(&self) -> bool {
    self.first.is_none_or(|first| self.index < first)
  }

  /// Whether TypeScript looks for a member with this index. It also does that if the first element is a spread one.
  fn has_name(&self) -> bool {
    self.is_known() || self.first == Some(0)
  }
}

/// Where a default acquires its contextual type. The index identifies the enclosing callback.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum DefaultPlace {
  Parameter(usize),
  Element,
  Property(usize),
  Supplied(NodeId),
  Uncontextualized,
}

#[derive(PartialEq)]
pub(super) enum LiteralKind {
  /// Conditional arms or distinct returns sharing one contextual type.
  Alternatives(Vec<usize>),
  Array(Vec<ArrayPart>),
  /// The immediate call of a function, whose result has the place of the call.
  Call(usize),
  /// The result of a yield* used as a return expression.
  Completion(usize),
  /// A default is checked against the parameter type it supplied, independently of the outer list.
  Default {
    input: Option<NodeId>,
    owner: DefaultPlace,
  },
  Function(usize),
  /// Remove null and undefined at the assertion, before or after an enclosing await.
  NonNull(usize),
  Object(Vec<(Atom, usize)>),
  /// Any other value and its type.
  Value(NodeId),
}

pub(super) struct ArgumentLiteral {
  /// The position of the argument in the call.
  pub argument: usize,
  /// Whether `as const` stands around it.
  pub is_asserted: bool,
  /// An await expression ends the const context inherited from a containing literal.
  pub explicit_await: bool,
  /// This function is the argument of a Promise.resolve call.
  pub in_promise: bool,
  /// Whether it is also a part of such an assertion, so that its type never widens.
  pub is_regular: bool,
  /// A yield* expression contributes the delegated elements.
  pub is_delegate: bool,
  /// The yielded and returned types of the same iteration.
  pub iteration: Option<(NodeId, NodeId)>,
  /// Whether it is a variable or a member of one instead of a literal.
  pub is_variable: bool,
  /// A destructuring pattern can supply a mutable array context even for `as const`.
  pub mutable_list: bool,
  pub tuple_context: bool,
  pub kind: LiteralKind,
  /// The literal around this one, and the position in it.
  pub parent: Option<(usize, usize)>,
}

impl ArgumentLiteral {
  pub fn new(argument: usize, parent: Option<(usize, usize)>, kind: LiteralKind) -> Self {
    Self {
      argument,
      parent,
      kind,
      is_asserted: false,
      explicit_await: false,
      in_promise: false,
      is_regular: false,
      is_delegate: false,
      iteration: None,
      is_variable: false,
      mutable_list: false,
      tuple_context: false,
    }
  }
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
  /// The signature that receives the result and the types of its unannotated defaults.
  pub signature: usize,
  pub defaults: Vec<(usize, Type)>,
  /// The last parameter gives the element type of a rest array.
  pub has_rest: bool,
  pub is_async: bool,
  pub completion: Option<Returned>,
  is_checked: bool,
  /// Whether it is a method, whose parameters TypeScript compares in both directions.
  pub is_bivariant: bool,
  /// Whether it is no arrow function, so that it could use the `this` of its place.
  pub is_method: bool,
  /// Whether the result has `as const`.
  pub is_regular: bool,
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
  pub fn new(address: usize, signature: usize, literal: usize, returned: Returned, result: Option<NodeId>) -> Self {
    Self {
      address,
      signature,
      defaults: vec![],
      has_rest: false,
      is_async: false,
      completion: None,
      is_checked: false,
      is_bivariant: false,
      is_method: false,
      is_regular: false,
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
  /// The signatures of an intersection, which TypeScript makes a single one of.
  Intersection(Vec<PlaceSignature>),
  None,
  Result(NodeId),
  /// The same for a union.
  Union(Vec<PlaceSignature>),
}

impl Replay {
  /// The type that TypeScript gives to a part of the argument.
  pub fn create(&mut self, literal: usize) -> Option<NodeId> {
    self.spend()?;
    let mut ty = self.create_operand(literal)?;
    if self.literals[literal].in_promise {
      ty = self.add(Node::Promise(ty));
    }
    if self.literals[literal].explicit_await {
      return self.awaited_value(ty);
    }
    Some(ty)
  }

  /// Resolve the entire expression, including all alternatives of a conditional or call.
  fn create_operand(&mut self, literal: usize) -> Option<NodeId> {
    match &self.literals[literal].kind {
      LiteralKind::NonNull(part) => {
        let ty = self.create(*part)?;
        self.non_null(ty)
      }
      LiteralKind::Alternatives(parts) => {
        let promised = parts.iter().all(|part| self.literals[*part].in_promise);
        let types = parts.clone().into_iter().map(|part| {
          let ty = self.create(part)?;
          if self.literals[part].is_delegate {
            self.delegate(part, ty)
          } else {
            Some(ty)
          }
        });
        let types = types.collect::<Option<Vec<_>>>()?;
        // A missing property of a conditional default is projected before the empty object can absorb the supplied arm.
        let objects = self.inside_default(literal) && types.iter().all(|ty| matches!(self.nodes[*ty], Node::Object(_)));
        // Conditional promises are compared before unwrapping their payloads.
        self.union(
          &types,
          if promised || objects {
            Reduction::Literal
          } else {
            Reduction::Subtype
          },
        )
      }
      LiteralKind::Array(elements) => {
        let elements = elements.clone();
        self.create_array(literal, &elements)
      }
      LiteralKind::Call(function) => {
        let function = *function;
        // The call has nothing that TypeScript could skip.
        let skips_methods = std::mem::take(&mut self.skips_methods);
        let ty = self.ask(function)?;
        self.skips_methods = skips_methods;
        Some(ty)
      }
      LiteralKind::Function(function) => {
        let function = *function;
        if self.skips_methods && self.has_method(literal) {
          // The result of an arrow function with a method in it can still say something about the other parts of the result.
          if let Returned::Part(part) = self.functions[function].returned
            && !self.functions[function].is_method
            && let signature = self.place_signature(literal)?
            && let Some(place) = self.result_of_signature(&signature)?
            && self.is_generic(place)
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
      LiteralKind::Completion(delegate) => Some(self.literals[*delegate].iteration?.1),
      LiteralKind::Default { .. } => None,
      LiteralKind::Value(ty) => Some(*ty),
    }
  }

  pub(super) fn is_promised_callback(&self, ty: NodeId) -> bool {
    let ty = match self.nodes[ty] {
      Node::Promise(inner) if matches!(self.nodes[inner], Node::Signature(_)) => return true,
      Node::Promise(inner) => inner,
      _ => ty,
    };
    matches!(self.nodes[ty], Node::Function(index) if self.literals[self.functions[index].literal].in_promise)
  }

  /// Whether a part of the argument has a method.
  pub fn has_method(&self, literal: usize) -> bool {
    let literal = &self.literals[literal];
    // TypeScript does not look into these literals.
    if literal.is_asserted {
      return false;
    }
    match &literal.kind {
      LiteralKind::Alternatives(parts) => parts.iter().any(|part| self.has_method(*part)),
      LiteralKind::NonNull(part) => self.has_method(*part),
      LiteralKind::Array(elements) => {
        let mut elements = elements.iter().filter(|element| !element.is_spread);
        elements.any(|element| self.has_method(element.literal))
      }
      LiteralKind::Call(_) | LiteralKind::Completion(_) | LiteralKind::Default { .. } => false,
      LiteralKind::Function(function) => {
        let function = &self.functions[*function];
        function.is_method
          || !function.defaults.is_empty()
          || matches!(function.returned, Returned::Part(part) if self.has_method(part))
      }
      LiteralKind::Object(props) => props.iter().any(|(_, value)| self.has_method(*value)),
      LiteralKind::Value(_) => false,
    }
  }

  fn create_array(&mut self, literal: usize, elements: &[ArrayPart]) -> Option<NodeId> {
    let is_const = self.is_const(literal)?;
    let place = self.place_of_members(literal, false)?;
    let is_tuple = is_const
      || self.literals[literal].tuple_context
      || match place {
        Some(place) => self.has_tuple(place)?,
        None => false,
      };
    let mut types = vec![];
    let mut parts = vec![];
    for element in elements {
      if !element.is_spread {
        let ty = self.create_part(element.literal)?;
        types.push(ty);
        parts.push(TupleElement {
          is_optional: false,
          is_rest: false,
          ty,
        });
        continue;
      }
      let list = self.create(element.literal)?;
      types.push(self.element(list)?);
      match self.nodes[list].clone() {
        Node::Array { element, .. } => parts.push(TupleElement {
          is_optional: false,
          is_rest: true,
          ty: element,
        }),
        Node::Tuple { elements, .. } => parts.extend(elements),
        _ => return None,
      }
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
    let mut is_mutable = self.literals[literal].mutable_list;
    for place in place.map(|place| self.members(place)).into_iter().flatten() {
      is_mutable = is_mutable || self.nodes[place] == Node::Never || self.is_mutable_list(place)?;
    }
    let elements = self.with_single_rest(parts)?;
    let is_readonly = is_const && !is_mutable;
    if let [TupleElement { is_rest: true, ty, .. }] = *elements {
      // Only a rest element is a list without a known length.
      self.array(ty, is_readonly);
      return Some(self.add(Node::Array {
        element: ty,
        is_literal: true,
        is_readonly,
      }));
    }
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

  /// A tuple has at most one rest element, which also takes the elements between it and the last one of the others.
  fn with_single_rest(&mut self, mut elements: Vec<TupleElement>) -> Option<Vec<TupleElement>> {
    // An element before one that is always there cannot be missing.
    let is_required = |element: &TupleElement| !element.is_optional && !element.is_rest;
    let last = elements.iter().rposition(is_required).unwrap_or(0);
    for element in &mut elements[..last] {
      if element.is_optional {
        return None;
      }
    }
    let first = elements.iter().position(|element| element.is_rest);
    let last = elements
      .iter()
      .rposition(|element| element.is_optional || element.is_rest);
    if let (Some(first), Some(last)) = (first, last)
      && first < last
    {
      let types: Vec<_> = elements[first..=last].iter().map(|element| element.ty).collect();
      elements[first].ty = self.union(&types, Reduction::Literal)?;
      elements.drain(first + 1..=last);
    }
    Some(elements)
  }

  /// The type of a value in a literal, which widens unless its place keeps it.
  pub fn create_part(&mut self, literal: usize) -> Option<NodeId> {
    let ty = self.create(literal)?;
    if !matches!(self.nodes[ty], Node::Plain(_) | Node::Union(_)) || self.is_const(literal)? {
      return Some(ty);
    }
    // A const container preserves the resulting scalar even when its context cannot reach the operand.
    if (matches!(self.literals[literal].kind, LiteralKind::Alternatives(_)) || self.literals[literal].explicit_await)
      && let Some((parent, _)) = self.literals[literal].parent
      && self.is_const(parent)?
    {
      return Some(ty);
    }
    let place = self.place(literal, false)?;
    let mut members = self.members(ty);
    for member in &mut members {
      if !self.is_fixed(literal, *member, false)? {
        *member = self.placed_literal(*member, place)?;
      }
    }
    self.union(&members, Reduction::Literal)
  }

  /// Equal occurrences share a node. A fixed occurrence keeps the literal when the union collapses,
  /// without affecting a fresh occurrence in a different expression.
  fn is_fixed(&mut self, literal: usize, ty: NodeId, awaited: bool) -> Option<bool> {
    self.spend()?;
    let literal = &self.literals[literal];
    // A promise payload cannot fix an equal scalar in another arm unless the promise is actually unwrapped.
    let awaited = awaited || literal.explicit_await;
    if literal.in_promise && !awaited {
      return Some(false);
    }
    // A delegate supplies an inferred element type, already widened where appropriate.
    if let Some((yielded, _)) = literal.iteration {
      return Some(self.members(yielded).contains(&ty));
    }
    let value = match &literal.kind {
      LiteralKind::Alternatives(parts) => {
        for part in parts.clone() {
          if self.is_fixed(part, ty, awaited)? {
            return Some(true);
          }
        }
        return Some(false);
      }
      LiteralKind::NonNull(part) => return self.is_fixed(*part, ty, awaited),
      LiteralKind::Completion(delegate) => self.literals[*delegate].iteration?.1,
      // Trace a call to the particular return expression that supplied this member.
      LiteralKind::Call(function) if self.functions[*function].is_async && !awaited => return Some(false),
      LiteralKind::Call(function) => match self.functions[*function].returned {
        Returned::Part(part) => return self.is_fixed(part, ty, awaited),
        Returned::Value(value) if self.functions[*function].is_regular => value,
        _ => return Some(false),
      },
      LiteralKind::Value(value) if literal.is_regular => *value,
      _ => return Some(false),
    };
    Some(self.members(value).contains(&ty) || awaited && self.awaited_members(value)?.contains(&ty))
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
      Node::Picked { list, .. } if !self.is_list(list) => self.common_element(list).map(|_| false),
      Node::Picked { list, .. } => self.has_first_member(list),
      Node::Tuple { elements, .. } => Some(elements.first().is_some_and(|element| !element.is_rest)),
      _ => Some(false),
    }
  }

  /// Whether the literal is one as with `as const`.
  fn is_const(&mut self, literal: usize) -> Option<bool> {
    let mut current = Some(literal);
    while let Some(part) = current {
      self.spend()?;
      let literal_part = &self.literals[part];
      if matches!(
        literal_part.kind,
        LiteralKind::Function(_) | LiteralKind::Alternatives(_) | LiteralKind::Default { .. }
      ) || part != literal && matches!(literal_part.kind, LiteralKind::Call(_))
      {
        // The code of a function has its own place.
        return Some(false);
      }
      if literal_part.is_asserted {
        return Some(true);
      }
      if literal_part.is_delegate {
        return Some(false);
      }
      let literal = part;
      // Only a literal can have such a place of its own.
      let is_valid =
        !self.literals[literal].is_variable && !matches!(self.literals[literal].kind, LiteralKind::Call(_));
      if is_valid
        && let Some(place) = self.place(literal, false)?
        && self.is_const_place(place)
      {
        return Some(true);
      }
      if self.literals[literal].explicit_await {
        return Some(false);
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
      Node::Awaited(ty) | Node::Member(ty, _) | Node::NoInfer(ty) => self.is_const_place(ty),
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
    match self.literals[parent].kind {
      LiteralKind::Alternatives(_) | LiteralKind::NonNull(_) => return self.place(parent, for_signature),
      LiteralKind::Default { input, owner, .. } => {
        // An omitted element has the type of its own initializer. A supplied
        // position already has an input type independent of the inner default.
        let use_input = match owner {
          DefaultPlace::Element => true,
          DefaultPlace::Supplied(ty) => return Some(Some(ty)),
          DefaultPlace::Uncontextualized => false,
          DefaultPlace::Property(owner) => {
            self.step != Step::Finish || matches!(self.place_signature(owner)?, PlaceSignature::Result(_))
          }
          DefaultPlace::Parameter(owner) => {
            self.step == Step::Finish && !matches!(self.place_signature(owner)?, PlaceSignature::Result(_))
          }
        };
        return Some(if use_input { input } else { None });
      }
      LiteralKind::Call(function) | LiteralKind::Function(function) => {
        let place = match self.literals[parent].kind {
          LiteralKind::Call(_) => self.place(parent, for_signature)?,
          _ => self.place_of_result(parent)?,
        };
        if self.literals[parent].is_delegate {
          // The inner generator has its own inference context. Only an inferred signature
          // can supply the result when a nested callback is inspected later.
          if self.step != Step::Finish {
            return Some(None);
          }
          // The outer yield context applies to delegated elements. The inner generator determines its own completion.
          if index == 1 {
            return Some(self.literals[parent].iteration.map(|(_, returned)| returned));
          }
          return Some(place);
        }
        return match place {
          Some(place) if self.functions[function].completion.is_some() => {
            if index == 1 {
              return self.completion_place(place, self.functions[function].is_async);
            }
            let context = self.yield_place(place, self.functions[function].is_async)?;
            // With a contextual return but no iterable candidate, TypeScript uses never for the delegate's element.
            if context.is_none() && self.literals[literal].is_delegate {
              return Some(Some(self.add(Node::Never)));
            }
            Some(context)
          }
          Some(place) if self.functions[function].is_async => self.awaited_place(place).map(Some),
          place => Some(place),
        };
      }
      _ => {}
    }
    let Some(place) = self.place_of_members(parent, for_signature)? else {
      return Some(None);
    };
    match &self.literals[parent].kind {
      LiteralKind::Array(elements) => {
        if elements[index].is_spread {
          return Some(None);
        }
        let position = ElementPosition {
          count: elements.len(),
          first: elements.iter().position(|element| element.is_spread),
          index,
          last: elements.iter().rposition(|element| element.is_spread),
        };
        let place = self.map_union(place, |symbols, ty| symbols.element_place(ty, position))?;
        self.place_so_far(place, for_signature)
      }
      LiteralKind::Object(props) => {
        let name = props[index].0.clone();
        let props = props.clone();
        let place = self.discriminated(place, &props)?;
        let place = self.map_union(place, |symbols, ty| symbols.member_place(ty, &name))?;
        self.place_so_far(place, for_signature)
      }
      _ => None,
    }
  }

  /// The members of a union that an object literal can have. A property with a literal type excludes some of the objects.
  fn discriminated(&mut self, place: NodeId, props: &[(Atom, usize)]) -> Option<NodeId> {
    let types = self.members(place);
    let objects = types.iter().filter(|ty| matches!(self.nodes[**ty], Node::Object(_)));
    if objects.count() < 2 {
      return Some(place);
    }
    let mut is_included: Vec<_> = types
      .iter()
      .map(|ty| !matches!(self.nodes[*ty], Node::Plain(_)))
      .collect();
    for (name, value) in props {
      let LiteralKind::Value(value) = self.literals[*value].kind else {
        continue;
      };
      let others: Vec<_> = types.iter().map(|ty| self.own_property(*ty, name)).collect();
      if !self.has_unit(value) || !others.iter().flatten().any(|ty| self.has_unit(*ty)) {
        continue;
      }
      let mut is_match = vec![None; types.len()];
      for index in 0..types.len() {
        if is_included[index]
          && let Some(other) = others[index]
        {
          is_match[index] = Some(self.is_related(value, other, Relation::Assignable)?);
        }
      }
      // Without any match, the property says nothing.
      if is_match.contains(&Some(true)) {
        for (is_included, is_match) in is_included.iter_mut().zip(is_match) {
          *is_included &= is_match != Some(false);
        }
      }
    }
    let included = types.iter().zip(is_included).filter(|(_, is_included)| *is_included);
    let included: Vec<_> = included.map(|(ty, _)| *ty).collect();
    if included.is_empty() {
      return Some(place);
    }
    self.union(&included, Reduction::None)
  }

  /// The type of a property of an object.
  pub fn own_property(&self, id: NodeId, name: &Atom) -> Option<NodeId> {
    let Node::Object(index) = self.nodes[id] else {
      return None;
    };
    let mut props = self.objects[index].props.iter();
    props.find(|(key, _)| key == name).map(|(_, ty)| *ty)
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
      Node::Awaited(_) | Node::Keys(_) | Node::Member(..) | Node::NoInfer(_) | Node::Parameter(_) => {
        self.instantiate(id, args)
      }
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
    let signature = self.place_signature(literal)?;
    // The function can be its own place after the call has its type arguments.
    if self.is_resolving(&signature) {
      return Some(None);
    }
    self.result_of_signature(&signature)
  }

  fn is_resolving(&self, signature: &PlaceSignature) -> bool {
    match signature {
      PlaceSignature::Function(function) => self.functions[*function].is_resolving,
      PlaceSignature::Intersection(signatures) | PlaceSignature::Union(signatures) => {
        signatures.iter().any(|signature| self.is_resolving(signature))
      }
      PlaceSignature::None | PlaceSignature::Result(_) => false,
    }
  }

  #[allow(clippy::option_option)]
  fn result_of_signature(&mut self, signature: &PlaceSignature) -> Option<Option<NodeId>> {
    let (signatures, is_union) = match signature {
      PlaceSignature::Function(function) => return self.ask(*function).map(Some),
      PlaceSignature::Intersection(signatures) => (signatures, false),
      PlaceSignature::None => return Some(None),
      PlaceSignature::Result(place) => return Some(Some(*place)),
      PlaceSignature::Union(signatures) => (signatures, true),
    };
    let mut results = vec![];
    for signature in signatures {
      results.extend(self.result_of_signature(signature)?);
    }
    if !is_union {
      return self.intersection(&results).map(Some);
    }
    // A type that a comparison does not know stays, too, which rarely makes a difference.
    let result = match self.union(&results, Reduction::Subtype) {
      Some(result) => Some(result),
      None => self.union(&results, Reduction::Literal),
    };
    result.map(Some)
  }

  /// After inference, a type intersected with its own NoInfer wrapper is the same context.
  fn without_barrier(&self, ty: NodeId) -> NodeId {
    let inner = |id| match self.nodes[id] {
      Node::NoInfer(ty) => ty,
      _ => id,
    };
    if let Node::Intersection(types) = &self.nodes[ty]
      && let Some(&first) = types.first()
      && types.iter().all(|other| inner(*other) == inner(first))
    {
      return inner(first);
    }
    inner(ty)
  }

  /// Keep both results of the same iteration. An async generator awaits values even from synchronous iterators.
  fn delegate(&mut self, part: usize, ty: NodeId) -> Option<NodeId> {
    let (mut yielded, mut returned) = match self.nodes[ty] {
      Node::Generator { yielded, returned, .. } => (yielded, returned),
      _ => (self.element(ty)?, self.undefined()),
    };
    let (parent, _) = self.literals[part].parent?;
    let (function, place) = match self.literals[parent].kind {
      LiteralKind::Call(function) => (function, self.place(parent, false)?),
      LiteralKind::Function(function) => (function, self.place_of_result(parent)?),
      _ => return None,
    };
    let is_async = self.functions[function].is_async;
    if is_async {
      yielded = self.awaited_value(yielded)?;
      returned = self.awaited_value(returned)?;
    }
    self.literals[part].iteration = Some((yielded, returned));
    // Comparing the iterator can require its signatures before inference finishes.
    let sync_call = matches!(self.literals[part].kind, LiteralKind::Call(inner) if !self.functions[inner].is_async);
    let compare = is_async && sync_call
      || place.is_some_and(|place| {
        self
          .members(place)
          .iter()
          .any(|ty| match self.nodes[self.without_barrier(*ty)] {
            Node::Array { .. } | Node::Tuple { .. } => is_async,
            Node::Signature(_) | Node::Promise(_) => true,
            Node::Iterable { is_async: true, .. } => true,
            Node::Iterable { needs_next, .. } if is_async => !needs_next,
            Node::Iterable { .. } => matches!(self.nodes[yielded], Node::Function(_)),
            _ => false,
          })
      });
    if compare {
      self.infer_results(yielded, yielded)?;
    }
    Some(yielded)
  }

  /// A generator return expression has a different context from its yields.
  #[allow(clippy::option_option)]
  fn completion_place(&mut self, place: NodeId, is_async: bool) -> Option<Option<NodeId>> {
    let mut results = vec![];
    for id in self.members(place) {
      match self.nodes[self.without_barrier(id)] {
        Node::Generator {
          returned,
          is_async: other,
          ..
        } if other == is_async => results.push(returned),
        Node::Iterable {
          slots, is_async: other, ..
        } if other == is_async => results.extend(slots[0]),
        // Comparing async and sync next() signatures checks the completion against the default any.
        Node::Iterable {
          slots,
          is_async: false,
          needs_next: true,
          ..
        } if is_async => {
          results.push(slots[0].unwrap_or_else(|| self.add(Node::Any)));
        }
        _ => {}
      }
    }
    if results.is_empty() {
      return Some(None);
    }
    self.union(&results, Reduction::Literal).map(Some)
  }

  /// Only iterable alternatives give a context to a yield expression.
  #[allow(clippy::option_option)]
  fn yield_place(&mut self, place: NodeId, is_async: bool) -> Option<Option<NodeId>> {
    let mut elements = vec![];
    for ty in self.members(place) {
      let ty = self.without_barrier(ty);
      match self.nodes[ty] {
        Node::Array { .. } | Node::Tuple { .. } if !is_async => elements.push(self.element(ty)?),
        // An async generator also accepts a synchronous iterator as a yield context. Matching
        // the whole argument against that iterator still requires the same protocol.
        Node::Iterable {
          element,
          is_async: false,
          needs_next: true,
          ..
        } => elements.push(element),
        Node::Generator {
          yielded,
          is_async: other,
          ..
        }
        | Node::Iterable {
          element: yielded,
          is_async: other,
          ..
        } if other == is_async => elements.push(yielded),
        _ => {}
      }
    }
    if elements.is_empty() {
      return Some(None);
    }
    self.union(&elements, Reduction::Literal).map(Some)
  }

  /// Await distributes over unions and stops at the first non-promise in each alternative.
  fn awaited_value(&mut self, ty: NodeId) -> Option<NodeId> {
    if !matches!(self.nodes[ty], Node::Promise(_) | Node::Union(_)) {
      return Some(ty);
    }
    let values = self.awaited_members(ty)?;
    self.union(&values, Reduction::Literal)
  }

  /// Use the same bounded traversal for the value and the origin of each resolved literal.
  fn awaited_members(&mut self, ty: NodeId) -> Option<Vec<NodeId>> {
    let mut pending = self.members(ty);
    let mut values = vec![];
    while let Some(member) = pending.pop() {
      self.spend()?;
      match self.nodes[member] {
        Node::Promise(value) => pending.extend(self.members(value)),
        _ => values.push(member),
      }
    }
    Some(values)
  }

  /// The place of what an async function returns, which is the value of a promise or the value itself.
  pub fn awaited_place(&mut self, place: NodeId) -> Option<NodeId> {
    let mut types = vec![];
    for ty in self.members(place) {
      let ty = self.without_barrier(ty);
      types.push(match self.nodes[ty] {
        Node::Promise(ty) if !matches!(self.nodes[ty], Node::Promise(_)) => ty,
        _ => ty,
      });
    }
    if types.iter().any(|ty| matches!(self.nodes[*ty], Node::Promise(_))) {
      return None;
    }
    // The type of an awaited type parameter is a type of its own.
    for ty in &mut types {
      if matches!(self.nodes[*ty], Node::Parameter(_) | Node::Member(..)) {
        *ty = self.add(Node::Awaited(*ty));
      }
    }
    self.union(&types, Reduction::Literal)
  }

  /// The place of a literal type that an async function returns. Only a promise keeps it.
  #[allow(clippy::option_option)]
  fn place_in_promise(&self, place: NodeId) -> Option<Option<NodeId>> {
    match &self.nodes[place] {
      Node::Promise(ty) => Some(Some(*ty)),
      Node::Intersection(_) => None,
      Node::Union(types) if types.iter().any(|ty| matches!(self.nodes[*ty], Node::Promise(_))) => None,
      _ => Some(None),
    }
  }

  /// The place of a literal with the members that its type has.
  #[allow(clippy::option_option)]
  fn place_of_members(&mut self, literal: usize, for_signature: bool) -> Option<Option<NodeId>> {
    let Some(place) = self.place(literal, for_signature)? else {
      return Some(None);
    };
    if self.literals[literal].is_delegate {
      return Some((self.step == Step::Finish || self.nodes[place] == Node::Never).then(|| self.array(place, false)));
    }
    self.map_union(place, |symbols, ty| {
      if matches!(symbols.nodes[ty], Node::Mapped(_)) {
        return Some(Some(ty));
      }
      symbols.apparent(ty).map(Some)
    })
  }

  #[allow(clippy::option_option)]
  fn element_place(&mut self, id: NodeId, position: ElementPosition) -> Option<Option<NodeId>> {
    let index = position.index;
    match self.nodes[id].clone() {
      Node::Any => Some(Some(id)),
      Node::Array { element, .. } => Some(Some(element)),
      Node::Intersection(_) | Node::Picked { .. } if !position.has_name() => None,
      Node::Picked { list, .. } if !self.is_list(list) => self.common_element(list).map(Some),
      Node::Intersection(types) => {
        // Only a single tuple counts the elements around a spread one.
        let position = ElementPosition {
          count: index + 1,
          first: None,
          index,
          last: None,
        };
        let mut places = vec![];
        let mut iterables = vec![];
        let mut others = vec![];
        let mut has_member = false;
        for ty in types {
          match self.nodes[ty] {
            Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } if self.has_member(ty, index) => {
              has_member = true;
              places.extend(self.element_place(ty, position)?);
            }
            Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } => others.push(ty),
            Node::Iterable { is_async: false, .. } => iterables.push(ty),
            Node::Mapped(_) => places.extend(self.element_place(ty, position)?),
            _ => {}
          }
        }
        // The type of all elements only counts if no part has a member with this name.
        for ty in others.into_iter().filter(|_| !has_member) {
          places.extend(match self.element_place(ty, position)? {
            None if self.is_list(ty) => Some(self.element(ty)?),
            place => place,
          });
        }
        if let (true, [iterable, more @ ..]) = (places.is_empty(), iterables.as_slice()) {
          if !more.is_empty() {
            return None;
          }
          return self.element_place(*iterable, position);
        }
        self.common_place(places)
      }
      Node::Iterable {
        element,
        is_async: false,
        ..
      } => Some(Some(element)),
      Node::Mapped(_) if position.has_name() => self.member_of_mapped(id, MemberName::Index(index)).map(Some),
      Node::Picked { list, is_optional, .. } => {
        // The object has the elements at the start by their names, and all of them by a number.
        let known = match &self.nodes[list] {
          Node::Tuple { elements, .. } if index < tuple_ends(elements).0 => Some(elements[index].ty),
          _ => None,
        };
        let place = match known {
          Some(place) => Some(place),
          None => Some(self.element(list)?),
        };
        match place {
          Some(place) if is_optional => {
            let undefined = self.undefined();
            self.union(&[place, undefined], Reduction::None).map(Some)
          }
          place => Some(place),
        }
      }
      Node::Tuple { elements, .. } => {
        let (start, end) = tuple_ends(&elements);
        if position.is_known() && index < start {
          return Some(Some(elements[index].ty));
        }
        let offset = match position.last {
          Some(last) if index <= last => 0,
          _ => position.count - index,
        };
        let end = if offset > 0 && start < elements.len() { end } else { 0 };
        if offset > 0 && offset <= end {
          return Some(Some(elements[elements.len() - offset].ty));
        }
        // The element can be each of the other ones.
        let from = position.first.map_or(start, |first| start.min(first));
        let skipped = position.last.map_or(end, |last| end.min(position.count - last));
        let types = elements.get(from..elements.len() - skipped).unwrap_or_default();
        let types: Vec<_> = types.iter().map(|element| element.ty).collect();
        if types.is_empty() {
          return Some(None);
        }
        self.union(&types, Reduction::None).map(Some)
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
      Node::Mapped(_) => self.member_of_mapped(id, MemberName::Name(name.clone())).map(Some),
      Node::Object(index) => {
        let mut props = self.objects[index].props.iter();
        Some(props.find(|(key, _)| key == name).map(|(_, ty)| *ty))
      }
      Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } if library_has_member("Array", name) => None,
      _ => Some(None),
    }
  }

  /// The type of a member of a mapped type for a type parameter, e.g. `T[0] | undefined` for `Partial<T>`.
  fn member_of_mapped(&mut self, id: NodeId, name: MemberName) -> Option<NodeId> {
    let Node::Mapped(outer) = self.nodes[id] else {
      return None;
    };
    let is_optional = self.is_optional_mapping(outer);
    let member = self.add(Node::Member(outer.object, name));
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
          Node::Function(function)
            if self.functions[function].has_rest || self.functions[function].params.len() >= required =>
          {
            signatures.push(PlaceSignature::Function(function));
          }
          Node::Signature(result) if required == 0 => signatures.push(PlaceSignature::Result(result)),
          _ => {}
        }
      }
      if signatures.len() > 1 {
        signatures = vec![PlaceSignature::Intersection(signatures)];
      }
      found.extend(signatures);
    }
    let parameters = |signature: &PlaceSignature| {
      let first = match signature {
        PlaceSignature::Intersection(signatures) => signatures.first()?,
        signature => signature,
      };
      match first {
        PlaceSignature::Function(function) => {
          let function = &self.functions[*function];
          Some((function.params.clone(), function.required, function.has_rest))
        }
        _ => None,
      }
    };
    let parameters = |signature: &PlaceSignature| parameters(signature).unwrap_or_default();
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
      _ => Some(PlaceSignature::Union(found)),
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
        let mut result = self.create(part)?;
        let awaited = self.functions[function].completion.is_some() && self.functions[function].is_async;
        if awaited {
          result = self.awaited_value(result)?;
        }
        let result = self.widen(result)?;
        // Distinct scalar returns keep their individual freshness until the caller uses them.
        // Leave these to ordinary flow inference. Mixed unions already have contextual list shapes.
        if matches!(self.literals[part].kind, LiteralKind::Alternatives(_))
          && let Node::Union(types) = &self.nodes[result]
          && types.iter().all(|ty| matches!(self.nodes[*ty], Node::Plain(_)))
          && self.functions[function].completion.is_none()
        {
          return None;
        }
        if !matches!(self.literals[part].kind, LiteralKind::Alternatives(_))
          || !matches!(self.nodes[result], Node::Plain(_))
          || self.is_fixed(part, result, awaited)?
        {
          return self.set_result(function, result);
        }
        result
      }
      Returned::Value(value) => value,
    };
    let signature = match self.literals[literal].kind {
      LiteralKind::Call(_) => PlaceSignature::None,
      // A comparison of the enclosing mapped tuple cannot widen the callback
      // already inferred as the argument of Promise.resolve.
      _ if self.literals[literal].in_promise && matches!(self.step, Step::Compare) => {
        PlaceSignature::Function(function)
      }
      _ => self.place_signature(literal)?,
    };
    // A union of signatures can itself contain this function. Its own result keeps
    // the literal unless the function wraps it in a promise or generator.
    let own = |ty: &PlaceSignature| matches!(ty, PlaceSignature::Function(index) if *index == function);
    let is_own = own(&signature) || matches!(&signature, PlaceSignature::Union(types) if types.iter().any(own));
    let place = if is_own {
      if !self.functions[function].is_async && self.functions[function].completion.is_none() {
        return self.set_result(function, value);
      }
      None
    } else {
      self.result_of_signature(&signature)?
    };
    let place = match place {
      Some(place) if self.functions[function].is_async => self.place_in_promise(place)?,
      place => place,
    };
    let result = if self.functions[function].is_regular {
      value
    } else {
      self.placed_literal(value, place)?
    };
    self.set_result(function, result)
  }

  fn set_result(&mut self, function: usize, mut result: NodeId) -> Option<NodeId> {
    if let Some(completion) = self.functions[function].completion {
      let is_async = self.functions[function].is_async;
      let returned = match completion {
        Returned::Value(value) => value,
        Returned::Part(part) => {
          // Form the completion union before widening a single fresh scalar.
          let mut ty = self.create(part)?;
          if is_async {
            ty = self.awaited_value(ty)?;
          }
          if matches!(self.nodes[ty], Node::Plain(_)) && !self.is_fixed(part, ty, is_async)? {
            let place = self.place(part, false)?;
            ty = self.placed_literal(ty, place)?;
          }
          self.widen(ty)?
        }
      };
      result = self.add(Node::Generator {
        returned,
        yielded: result,
        is_async,
      });
    } else if self.functions[function].is_async {
      let value = self.awaited_value(result)?;
      result = self.add(Node::Promise(value));
    }
    self.functions[function].is_resolving = false;
    self.functions[function].result = Some(result);
    Some(result)
  }
}
