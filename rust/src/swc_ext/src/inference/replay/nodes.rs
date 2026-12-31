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

//! The types that a replay knows. Two equal types have the same index, as in TypeScript.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_ecma_ast::Id;

use super::literals::{ArgumentFunction, ArgumentLiteral};
use super::matching::Inferred;
use super::relations::{Relation, tuple_ends};
use crate::inference::types::{Literal, Type};

pub(super) type NodeId = usize;

/// How many types a union or an intersection of a replay can have.
const MAX_MEMBERS: usize = 64;

/// How many steps a replay can have.
const MAX_STEPS: usize = 20_000;

/// How many of these steps a part of an annotation takes.
const STEPS_OF_ANNOTATION: usize = 10;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct TupleElement {
  pub is_optional: bool,
  pub is_rest: bool,
  pub ty: NodeId,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum MappedKeys {
  /// The mapped type has `keyof T` itself, e.g. `Partial<T>`.
  All,
  /// These keys are an argument of the mapped type, e.g. `K` in `Pick<T, K>`.
  Given(NodeId),
}

/// A mapped type with the values of its object, e.g. `Partial<T>`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct MappedNode {
  pub keys: MappedKeys,
  pub object: NodeId,
  /// Whether it adds a question mark or removes it.
  pub optional: Option<bool>,
  pub readonly: Option<bool>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) enum MemberName {
  Index(usize),
  Name(Atom),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) enum Node {
  Any,
  /// The type of `await` for a value of a type parameter.
  Awaited(NodeId),
  /// `is_literal` tells that it is the type of an array literal.
  Array {
    element: NodeId,
    is_literal: bool,
    is_readonly: bool,
  },
  /// `{}`
  Empty,
  /// A function in the argument.
  Function(usize),
  /// A mapped type without members, e.g. `Partial<() => void>`.
  Hollow(MappedNode),
  Intersection(Vec<NodeId>),
  /// An iterable or iterator annotation. Only the latter requires a next method.
  Iterable {
    element: NodeId,
    is_async: bool,
    needs_next: bool,
    /// Explicit completion and next-input arguments, if present.
    slots: [Option<NodeId>; 2],
  },
  /// `keyof T`
  Keys(NodeId),
  Mapped(MappedNode),
  /// `T[0]` or `T["a"]` with a type parameter or a mapped type for one.
  Member(NodeId, MemberName),
  Never,
  NoInfer(NodeId),
  NonPrimitive,
  /// An object literal, or an object type with properties. Each one has its own type.
  Object(usize),
  /// The members of the interface for a primitive value, about which the replay knows nothing.
  Opaque,
  Parameter(usize),
  /// The object that `Pick` makes of a list, or another mapped type of such an object.
  Picked {
    is_optional: bool,
    list: NodeId,
    mapped: MappedNode,
  },
  /// A type without parts, e.g. `string`, `1` or `null`.
  Plain(Type),
  /// The independent yield and completion types of a generator with no contextual next argument.
  Generator {
    yielded: NodeId,
    returned: NodeId,
    is_async: bool,
  },
  /// `Promise<T>`
  Promise(NodeId),
  /// A function type without parameters and its result.
  Signature(NodeId),
  /// A method while TypeScript skips it. The types with this one tell nothing about the type parameters.
  Skipped,
  Tuple {
    elements: Vec<TupleElement>,
    is_literal: bool,
    is_readonly: bool,
  },
  Union(Vec<NodeId>),
  Unknown,
  /// A mapped type about which the replay knows nothing.
  Unresolved(MappedNode),
}

#[derive(Clone)]
pub(super) struct ObjectNode {
  pub optionals: HashSet<Atom>,
  pub is_literal: bool,
  /// Whether each property can be missing, as with `Partial`.
  pub is_partial: bool,
  pub is_readonly: bool,
  pub props: Vec<(Atom, NodeId)>,
}

pub(super) struct ReplayParameter {
  pub constraint: Option<NodeId>,
  pub is_const: bool,
  /// Whether the result of the call can be the type parameter itself.
  pub is_result: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Reduction {
  None,
  Literal,
  Subtype,
}

/// What TypeScript does right now, which decides what the places of the functions say.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Step {
  /// It makes the type of the argument with this position.
  Create(usize),
  /// It compares types while the call has no signature.
  Compare,
  /// The call is complete.
  Finish,
}

pub(super) struct Replay {
  /// The parameters of the functions in the arguments.
  pub bound: HashSet<Id>,
  /// The types seen inside a function after its parameter defaults have run.
  pub locals: HashMap<Id, NodeId>,
  pub functions: Vec<ArgumentFunction>,
  /// Whether each type has a type parameter.
  generic: Vec<bool>,
  /// The literal types of the other values.
  pub fresh: HashSet<NodeId>,
  indexes: HashMap<Node, NodeId>,
  pub inferred: Vec<Inferred>,
  /// The types of the engine for the function types that values have.
  pub known_functions: HashMap<NodeId, Type>,
  /// The parts of the argument. The first one is the argument.
  pub literals: Vec<ArgumentLiteral>,
  pub nodes: Vec<Node>,
  pub objects: Vec<ObjectNode>,
  /// The parts of the intersections that are unions now. Their type arguments go into these parts.
  origins: HashMap<NodeId, Vec<NodeId>>,
  pub params: Vec<ReplayParameter>,
  /// The types of the annotations with members, by their addresses and scopes.
  pub parts: HashMap<(usize, usize), NodeId>,
  /// The types of the parameters that are the places of the arguments.
  pub places: Vec<NodeId>,
  /// The literal types of values with `as const`, which never widen.
  pub regular: HashSet<NodeId>,
  /// Whether TypeScript skips the methods, which could need something from their places.
  pub skips_methods: bool,
  pub step: Step,
  steps: usize,
}

impl Default for Replay {
  fn default() -> Self {
    Self {
      bound: HashSet::new(),
      locals: HashMap::new(),
      fresh: HashSet::new(),
      functions: vec![],
      generic: vec![],
      indexes: HashMap::new(),
      inferred: vec![],
      known_functions: HashMap::new(),
      literals: vec![],
      nodes: vec![],
      objects: vec![],
      origins: HashMap::new(),
      params: vec![],
      parts: HashMap::new(),
      places: vec![],
      regular: HashSet::new(),
      skips_methods: false,
      step: Step::Create(0),
      steps: MAX_STEPS,
    }
  }
}

impl Replay {
  /// Counts a step, so that no program takes too much time.
  pub fn spend(&mut self) -> Option<()> {
    self.steps = self.steps.checked_sub(1)?;
    Some(())
  }

  /// The same for a part of an annotation, which can stand for much more in the aliases that it uses.
  pub fn spend_on_annotation(&mut self) -> Option<()> {
    self.steps = self.steps.checked_sub(STEPS_OF_ANNOTATION)?;
    Some(())
  }

  pub fn add(&mut self, node: Node) -> NodeId {
    if let Some(id) = self.indexes.get(&node) {
      return *id;
    }
    let id = self.nodes.len();
    self.generic.push(self.has_parameters(&node));
    self.nodes.push(node.clone());
    self.indexes.insert(node, id);
    id
  }

  /// Remembers the literal types in the type of a variable, which never widen.
  pub fn keep_literals(&mut self, id: NodeId) -> Option<()> {
    self.spend()?;
    match self.nodes[id].clone() {
      Node::Array { element, .. } => self.keep_literals(element),
      Node::Plain(ty) if ty.is_unit() => {
        self.regular.insert(id);
        Some(())
      }
      Node::Tuple { elements, .. } => elements.iter().try_for_each(|element| self.keep_literals(element.ty)),
      Node::Union(types) => types.iter().try_for_each(|ty| self.keep_literals(*ty)),
      _ => Some(()),
    }
  }

  pub fn undefined(&mut self) -> NodeId {
    self.add(Node::Plain(Type::fixed(Literal::Undefined)))
  }

  pub fn array(&mut self, element: NodeId, is_readonly: bool) -> NodeId {
    self.add(Node::Array {
      element,
      is_literal: false,
      is_readonly,
    })
  }

  pub fn object(&mut self, props: Vec<(Atom, NodeId)>, is_literal: bool, is_readonly: bool) -> NodeId {
    self.objects.push(ObjectNode {
      optionals: HashSet::new(),
      is_literal,
      is_partial: false,
      is_readonly,
      props,
    });
    self.add(Node::Object(self.objects.len() - 1))
  }

  fn set_partial(&mut self, object: NodeId, is_partial: bool) {
    if let Node::Object(index) = self.nodes[object] {
      self.objects[index].is_partial = is_partial;
    }
  }

  /// A list that code can change, or one that it cannot change.
  pub fn with_readonly(&mut self, list: NodeId, is_readonly: bool) -> Option<NodeId> {
    match self.nodes[list].clone() {
      Node::Array { element, .. } => Some(self.array(element, is_readonly)),
      Node::Tuple { elements, .. } => Some(self.add(Node::Tuple {
        elements,
        is_literal: false,
        is_readonly,
      })),
      _ => None,
    }
  }

  pub fn is_list(&self, id: NodeId) -> bool {
    matches!(self.nodes[id], Node::Array { .. } | Node::Tuple { .. })
  }

  /// Whether TypeScript has the type as an object, unlike `object` itself.
  pub fn is_object(&self, id: NodeId) -> bool {
    matches!(
      self.nodes[id],
      Node::Array { .. }
        | Node::Empty
        | Node::Function(_)
        | Node::Hollow(_)
        | Node::Iterable { .. }
        | Node::Mapped(_)
        | Node::Object(_)
        | Node::Picked { .. }
        | Node::Generator { .. }
        | Node::Promise(_)
        | Node::Signature(_)
        | Node::Skipped
        | Node::Tuple { .. }
    )
  }

  /// Whether a literal has a method that TypeScript skips.
  pub fn has_skipped(&self, id: NodeId) -> bool {
    match &self.nodes[id] {
      Node::Array { element, .. } => self.has_skipped(*element),
      Node::Object(index) => self.objects[*index].props.iter().any(|(_, ty)| self.has_skipped(*ty)),
      Node::Generator { yielded: ty, .. } | Node::Promise(ty) => self.has_skipped(*ty),
      Node::Skipped => true,
      Node::Tuple { elements, .. } => elements.iter().any(|element| self.has_skipped(element.ty)),
      Node::Union(types) => types.iter().any(|ty| self.has_skipped(*ty)),
      _ => false,
    }
  }

  pub fn is_nullish(&self, id: NodeId) -> bool {
    matches!(&self.nodes[id], Node::Plain(ty) if ty.is_nullish())
  }

  pub fn is_undefined(&self, id: NodeId) -> bool {
    matches!(&self.nodes[id], Node::Plain(ty) if ty.is_undefined())
  }

  /// The members of a union, or the type itself.
  pub fn members(&self, id: NodeId) -> Vec<NodeId> {
    match &self.nodes[id] {
      Node::Union(members) => members.clone(),
      _ => vec![id],
    }
  }

  /// Whether a type has a type parameter.
  pub fn is_generic(&self, id: NodeId) -> bool {
    self.generic[id]
  }

  fn has_parameters(&self, node: &Node) -> bool {
    let is_generic = |ty: &NodeId| self.generic[*ty];
    match node {
      Node::Array { element, .. } => is_generic(element),
      Node::Intersection(types) | Node::Union(types) => types.iter().any(is_generic),
      Node::Awaited(ty)
      | Node::Iterable { element: ty, .. }
      | Node::Keys(ty)
      | Node::Member(ty, _)
      | Node::NoInfer(ty)
      | Node::Generator { yielded: ty, .. }
      | Node::Promise(ty)
      | Node::Signature(ty) => is_generic(ty),
      Node::Mapped(mapped) => {
        is_generic(&mapped.object) || matches!(&mapped.keys, MappedKeys::Given(keys) if is_generic(keys))
      }
      Node::Object(index) => self.objects[*index].props.iter().any(|(_, ty)| is_generic(ty)),
      Node::Parameter(_) => true,
      Node::Picked { list, .. } => is_generic(list),
      Node::Tuple { elements, .. } => elements.iter().any(|element| is_generic(&element.ty)),
      _ => false,
    }
  }

  /// The type of a union, for which some reductions have to compare its members.
  pub fn union(&mut self, types: &[NodeId], reduction: Reduction) -> Option<NodeId> {
    self.spend()?;
    if let [ty] = types {
      return Some(*ty);
    }
    let mut members: Vec<NodeId> = types.iter().flat_map(|ty| self.members(*ty)).collect();
    members.retain(|ty| self.nodes[*ty] != Node::Never);
    members.sort_unstable();
    members.dedup();
    if members.len() > MAX_MEMBERS {
      return None;
    }
    if reduction != Reduction::None {
      for whole in [Node::Any, Node::Unknown] {
        if members.iter().any(|ty| self.nodes[*ty] == whole) {
          return Some(self.add(whole));
        }
      }
      let plain = |ty: &NodeId| match &self.nodes[*ty] {
        Node::Plain(ty) => Some(ty.clone()),
        _ => None,
      };
      let types: Vec<_> = members.iter().filter_map(plain).collect();
      members.retain(|ty| {
        // `string` has all of its literals.
        plain(ty).is_none_or(|ty| ty.is_nullish() || !ty.is_unit() || !types.contains(&ty.base()))
      });
    }
    if reduction == Reduction::Subtype {
      self.remove_subtypes(&mut members)?;
    }
    Some(match members.as_slice() {
      [] => self.add(Node::Never),
      [ty] => *ty,
      _ => self.add(Node::Union(members)),
    })
  }

  fn remove_subtypes(&mut self, members: &mut Vec<NodeId>) -> Option<()> {
    let has_empty = members
      .iter()
      .any(|ty| matches!(self.nodes[*ty], Node::Empty | Node::Hollow(_)));
    let mut index = members.len();
    while index > 0 {
      index -= 1;
      let source = members[index];
      if !has_empty && matches!(self.nodes[source], Node::Plain(_) | Node::NonPrimitive) {
        continue;
      }
      let unit = self.unit_member(source);
      for target in members.clone() {
        // Defer comparison so each Promise.resolve supplies its own callback context.
        if source == target || self.is_promised_callback(source) && self.is_promised_callback(target) {
          continue;
        }
        if let Some((name, value)) = &unit
          && let Node::Object(object) = self.nodes[target]
          && let Some((_, other)) = self.objects[object].props.iter().find(|(key, _)| key == name)
          && other != value
          && matches!(&self.nodes[*other], Node::Plain(ty) if ty.is_unit())
        {
          continue;
        }
        if self.is_related(source, target, Relation::StrictSubtype)? {
          members.remove(index);
          break;
        }
      }
    }
    Some(())
  }

  /// The first property of an object with a literal type.
  fn unit_member(&self, id: NodeId) -> Option<(Atom, NodeId)> {
    let Node::Object(object) = self.nodes[id] else {
      return None;
    };
    let is_unit = |(_, ty): &&(Atom, NodeId)| matches!(&self.nodes[*ty], Node::Plain(ty) if ty.is_unit());
    self.objects[object].props.iter().find(is_unit).cloned()
  }

  pub fn intersection(&mut self, types: &[NodeId]) -> Option<NodeId> {
    self.spend()?;
    let mut members: Vec<NodeId> = vec![];
    for ty in types {
      let parts = match &self.nodes[*ty] {
        Node::Intersection(types) => types.clone(),
        _ => vec![*ty],
      };
      for part in parts {
        if !members.contains(&part) && self.nodes[part] != Node::Unknown {
          members.push(part);
        }
      }
    }
    let has = |symbols: &Self, test: fn(&Node) -> bool| members.iter().any(|ty| test(&symbols.nodes[*ty]));
    if has(self, |node| *node == Node::Never) {
      return Some(self.add(Node::Never));
    }
    let plain = members
      .iter()
      .filter(|ty| matches!(self.nodes[**ty], Node::Plain(_)))
      .count();
    let has_plain = plain > 0;
    let has_nullish = members.iter().any(|ty| self.is_nullish(*ty));
    let has_object = members
      .iter()
      .any(|ty| self.is_object(*ty) && self.nodes[*ty] != Node::Empty);
    let has_non_primitive = has(self, |node| *node == Node::NonPrimitive);
    let has_empty = has(self, |node| *node == Node::Empty);
    if has_nullish && (has_object || has_non_primitive || has_empty) || has_non_primitive && has_plain {
      return Some(self.add(Node::Never));
    }
    if has(self, |node| *node == Node::Any) {
      return Some(self.add(Node::Any));
    }
    if plain > 1 {
      let types = members.iter().filter_map(|ty| match &self.nodes[*ty] {
        Node::Plain(ty) => Some(ty.clone()),
        _ => None,
      });
      let types: Vec<_> = types.collect();
      let units: Vec<_> = types.iter().filter(|ty| ty.is_unit()).collect();
      if units.len() > 1 || types.iter().any(|ty| ty.base() != types[0].base()) {
        // No value has two of these types.
        return Some(self.add(Node::Never));
      }
      members.retain(|ty| !matches!(&self.nodes[*ty], Node::Plain(ty) if !ty.is_unit()));
    }
    if has_empty && (has_object || has_plain || has_non_primitive) {
      members.retain(|ty| self.nodes[*ty] != Node::Empty);
    }
    match members.as_slice() {
      [] => return Some(self.add(Node::Unknown)),
      [ty] => return Some(*ty),
      [first, second] => {
        let is_variable = |ty: NodeId| matches!(self.nodes[ty], Node::Parameter(_) | Node::Member(..));
        let (variable, other) = if is_variable(*first) {
          (*first, *second)
        } else {
          (*second, *first)
        };
        let is_simple = |node: &Node| matches!(node, Node::Empty | Node::NonPrimitive | Node::Plain(_));
        if is_variable(variable)
          && is_simple(&self.nodes[other])
          && let Some(constraint) = self.base_constraint(variable)?
          && self.members(constraint).iter().all(|ty| is_simple(&self.nodes[*ty]))
        {
          if self.is_related(constraint, other, Relation::StrictSubtype)? {
            return Some(variable);
          }
          let mut is_possible = self.is_related(other, constraint, Relation::StrictSubtype)?;
          for ty in self.members(constraint) {
            is_possible = is_possible || self.is_related(ty, other, Relation::StrictSubtype)?;
          }
          if !is_possible {
            return Some(self.add(Node::Never));
          }
        }
      }
      _ => {}
    }
    if !has_union(self, &members) {
      return Some(self.add(Node::Intersection(members)));
    }
    if members.len() > 2 && types.len() > 2 {
      let (first, second) = members.split_at(members.len() / 2);
      let (first, second) = (first.to_vec(), second.to_vec());
      let halves = [self.intersection(&first)?, self.intersection(&second)?];
      return self.intersection(&halves);
    }
    let mut parts: Vec<Vec<NodeId>> = vec![vec![]];
    for ty in &members {
      let own = self.members(*ty);
      let combined = parts
        .iter()
        .flat_map(|known| own.iter().map(|ty| [known.as_slice(), &[*ty]].concat()));
      parts = combined.collect();
      if parts.len() > MAX_MEMBERS {
        return None;
      }
    }
    let mut products = vec![];
    for part in parts {
      let ty = self.intersection(&part)?;
      if self.nodes[ty] != Node::Never {
        products.push(ty);
      }
    }
    let result = self.union(&products, Reduction::Literal)?;
    let has_intersection = products
      .iter()
      .any(|ty| matches!(self.nodes[*ty], Node::Intersection(_)));
    let count = |types: &[NodeId]| types.iter().map(|ty| self.count(*ty)).sum::<usize>();
    // A new type is not a part of its own origin.
    let is_new = members.iter().all(|ty| *ty < result);
    if is_new && has_intersection && count(&products) > count(&members) && matches!(self.nodes[result], Node::Union(_))
    {
      self.origins.entry(result).or_insert(members);
    }
    Some(result)
  }

  /// The number of types that a type is made of.
  fn count(&self, id: NodeId) -> usize {
    let types = match &self.nodes[id] {
      Node::Intersection(types) => types,
      Node::Union(types) => self.origins.get(&id).unwrap_or(types),
      _ => return 1,
    };
    types.iter().map(|ty| self.count(*ty)).sum()
  }

  /// Calls a function for each member of a union. The ones without a result are not in the new union.
  pub fn map_union(
    &mut self,
    id: NodeId,
    mut map: impl FnMut(&mut Self, NodeId) -> Option<Option<NodeId>>,
  ) -> Option<Option<NodeId>> {
    let mut types = vec![];
    for ty in self.members(id) {
      types.extend(map(self, ty)?);
    }
    if types.is_empty() {
      return Some(None);
    }
    self.union(&types, Reduction::None).map(Some)
  }

  /// The type with other types for the type parameters.
  pub fn instantiate(&mut self, id: NodeId, args: &[NodeId]) -> Option<NodeId> {
    self.spend()?;
    if !self.is_generic(id) {
      return Some(id);
    }
    match self.nodes[id].clone() {
      Node::Array {
        element, is_readonly, ..
      } => {
        let element = self.instantiate(element, args)?;
        Some(self.array(element, is_readonly))
      }
      Node::Awaited(ty) => {
        let ty = self.instantiate(ty, args)?;
        self.awaited_place(ty)
      }
      Node::Intersection(types) => {
        let types = self.instantiate_all(&types, args)?;
        self.intersection(&types)
      }
      Node::Iterable {
        element,
        is_async,
        needs_next,
        slots,
      } => {
        let element = self.instantiate(element, args)?;
        Some(self.add(Node::Iterable {
          element,
          is_async,
          needs_next,
          slots,
        }))
      }
      Node::Keys(ty) => {
        let ty = self.instantiate(ty, args)?;
        Some(self.add(Node::Keys(ty)))
      }
      Node::Mapped(mapped) => {
        let object = self.instantiate(mapped.object, args)?;
        self.mapped(MappedNode { object, ..mapped }, args)
      }
      Node::Member(object, index) => {
        let object = self.instantiate(object, args)?;
        let result = self.map_union(object, |symbols, ty| symbols.member(ty, &index).map(Some));
        result?
      }
      Node::NoInfer(ty) => {
        let ty = self.instantiate(ty, args)?;
        Some(self.no_infer(ty))
      }
      Node::Object(index) => {
        let mut props = self.objects[index].props.clone();
        for (_, ty) in &mut props {
          *ty = self.instantiate(*ty, args)?;
        }
        let is_partial = self.objects[index].is_partial;
        let object = self.object(props, false, self.objects[index].is_readonly);
        self.set_partial(object, is_partial);
        Some(object)
      }
      Node::Parameter(index) => Some(args[index]),
      Node::Picked {
        is_optional,
        list,
        mapped,
      } => {
        let list = self.instantiate(list, args)?;
        let object = self.instantiate(mapped.object, args)?;
        Some(self.add(Node::Picked {
          is_optional,
          list,
          mapped: MappedNode { object, ..mapped },
        }))
      }
      Node::Promise(ty) => {
        let ty = self.instantiate(ty, args)?;
        Some(self.add(Node::Promise(ty)))
      }
      Node::Signature(ty) => {
        let ty = self.instantiate(ty, args)?;
        Some(self.add(Node::Signature(ty)))
      }
      Node::Tuple {
        mut elements,
        is_readonly,
        ..
      } => {
        for element in &mut elements {
          element.ty = self.instantiate(element.ty, args)?;
        }
        Some(self.add(Node::Tuple {
          elements,
          is_literal: false,
          is_readonly,
        }))
      }
      Node::Union(types) => {
        if let Some(origin) = self.origins.get(&id).cloned() {
          let types = self.instantiate_all(&origin, args)?;
          return self.intersection(&types);
        }
        let types = self.instantiate_all(&types, args)?;
        self.union(&types, Reduction::Literal)
      }
      _ => None,
    }
  }

  /// `NoInfer<T>`, which is `T` for a type that cannot tell anything.
  pub fn no_infer(&mut self, id: NodeId) -> NodeId {
    let is_plain = |ty: &NodeId| {
      matches!(
        self.nodes[*ty],
        Node::Any | Node::Empty | Node::Never | Node::NoInfer(_) | Node::NonPrimitive | Node::Plain(_) | Node::Unknown
      )
    };
    if self.members(id).iter().all(is_plain) {
      return id;
    }
    self.add(Node::NoInfer(id))
  }

  fn instantiate_all(&mut self, types: &[NodeId], args: &[NodeId]) -> Option<Vec<NodeId>> {
    types.iter().map(|ty| self.instantiate(*ty, args)).collect()
  }

  /// A mapped type whose object has its type arguments.
  pub fn mapped(&mut self, mapped: MappedNode, args: &[NodeId]) -> Option<NodeId> {
    if let Node::NoInfer(object) = self.nodes[mapped.object]
      && !self.is_generic(object)
    {
      return match self.nodes[object] {
        // This has the members of the list, but it is no list itself.
        Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } => self.picked(mapped, object),
        _ if mapped.keys == MappedKeys::All => self.mapped_member(mapped, object),
        _ => None,
      };
    }
    if let MappedKeys::Given(keys) = mapped.keys {
      let keys = self.instantiate(keys, args)?;
      return match self.nodes[mapped.object] {
        Node::Array { .. } | Node::Picked { .. } | Node::Tuple { .. } => self.picked(mapped, mapped.object),
        Node::Function(_) | Node::Hollow(_) | Node::Signature(_) | Node::Unknown => {
          Some(self.add(Node::Hollow(mapped)))
        }
        // `object` has no members.
        Node::NonPrimitive => Some(self.add(Node::Hollow(mapped))),
        Node::Generator { .. } | Node::Promise(_) | Node::Object(_) if self.has_all_keys(keys, mapped.object) => {
          self.mapped_member(mapped, mapped.object)
        }
        Node::Parameter(_) => Some(self.add(Node::Mapped(MappedNode {
          keys: MappedKeys::Given(keys),
          ..mapped
        }))),
        // This only has the members that all lists have.
        Node::Union(ref types)
          if self.nodes[keys] == Node::Keys(mapped.object)
            && mapped.optional.is_none()
            && types.iter().all(|ty| self.is_list(*ty)) =>
        {
          Some(self.add(Node::Picked {
            is_optional: false,
            list: mapped.object,
            mapped,
          }))
        }
        _ => Some(self.add(Node::Unresolved(mapped))),
      };
    }
    let result = self.map_union(mapped.object, |symbols, ty| symbols.mapped_member(mapped, ty).map(Some));
    result?
  }

  /// Whether these are the keys of an object, or of another one with the same properties.
  fn has_all_keys(&self, keys: NodeId, object: NodeId) -> bool {
    let Node::Keys(other) = self.nodes[keys] else {
      return false;
    };
    let names = |id: NodeId| match self.nodes[id] {
      Node::Object(index) => Some(
        self.objects[index]
          .props
          .iter()
          .map(|(name, _)| name)
          .collect::<Vec<_>>(),
      ),
      _ => None,
    };
    other == object || names(other).is_some() && names(other) == names(object)
  }

  /// The list whose members are in such an object. `Readonly<NoInfer<T[]>>` takes the ones of `readonly T[]`.
  pub fn picked_list(&mut self, list: NodeId, mapped: MappedNode) -> Option<NodeId> {
    match (mapped.readonly, &self.nodes[mapped.object]) {
      (Some(is_readonly), Node::NoInfer(_)) => self.with_readonly(list, is_readonly),
      _ => Some(list),
    }
  }

  /// Keep the non-nullish alternatives of an asserted expression.
  pub(super) fn non_null(&mut self, ty: NodeId) -> Option<NodeId> {
    let mut members = self.members(ty);
    members.retain(|ty| !self.is_nullish(*ty));
    self.union(&members, Reduction::Literal)
  }

  /// The object with the members of a list or of another such object.
  pub fn picked(&mut self, mapped: MappedNode, object: NodeId) -> Option<NodeId> {
    let (is_optional, list) = match self.nodes[object] {
      Node::Array { .. } | Node::Tuple { .. } => (false, object),
      Node::Picked {
        is_optional,
        list,
        mapped,
      } if self.is_list(list) => (is_optional, self.picked_list(list, mapped)?),
      Node::Picked { is_optional, list, .. } => (is_optional, list),
      _ => return None,
    };
    Some(self.add(Node::Picked {
      is_optional: mapped.optional.unwrap_or(is_optional),
      list,
      mapped,
    }))
  }

  fn mapped_member(&mut self, mapped: MappedNode, object: NodeId) -> Option<NodeId> {
    let is_readonly = |known: bool| mapped.readonly.unwrap_or(known);
    match self.nodes[object].clone() {
      Node::Array {
        element,
        is_readonly: known,
        ..
      } => {
        let element = self.mapped_value(mapped, element, true)?;
        Some(self.array(element, is_readonly(known)))
      }
      Node::Tuple {
        mut elements,
        is_readonly: known,
        ..
      } => {
        for element in &mut elements {
          element.ty = self.mapped_value(mapped, element.ty, element.is_optional)?;
          if !element.is_rest {
            element.is_optional = mapped.optional.unwrap_or(element.is_optional);
          }
        }
        Some(self.add(Node::Tuple {
          elements,
          is_literal: false,
          is_readonly: is_readonly(known),
        }))
      }
      Node::Intersection(types) if types.iter().all(|ty| self.is_list(*ty)) => {
        let types = types.into_iter().map(|ty| self.mapped_member(mapped, ty));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        self.intersection(&types)
      }
      Node::Object(index) => {
        let mut props = self.objects[index].props.clone();
        let is_partial = self.objects[index].is_partial;
        for (_, ty) in &mut props {
          *ty = self.mapped_value(mapped, *ty, is_partial)?;
        }
        let object = self.object(props, false, is_readonly(self.objects[index].is_readonly));
        self.set_partial(object, mapped.optional.unwrap_or(is_partial));
        Some(object)
      }
      Node::Empty | Node::Function(_) | Node::Hollow(_) | Node::Signature(_) | Node::Unknown => {
        Some(self.add(Node::Hollow(MappedNode { object, ..mapped })))
      }
      Node::Never | Node::NonPrimitive | Node::Plain(_) | Node::Generator { .. } | Node::Promise(_) => Some(object),
      Node::Picked { .. } => self.picked(MappedNode { object, ..mapped }, object),
      Node::Mapped(_) | Node::Parameter(_) => Some(self.add(Node::Mapped(MappedNode { object, ..mapped }))),
      _ => None,
    }
  }

  fn mapped_value(&mut self, mapped: MappedNode, value: NodeId, is_optional: bool) -> Option<NodeId> {
    match mapped.optional {
      Some(true) => {
        let undefined = self.undefined();
        self.union(&[value, undefined], Reduction::Literal)
      }
      Some(false) if is_optional => self.without_undefined(value),
      _ => Some(value),
    }
  }

  pub fn without_undefined(&mut self, id: NodeId) -> Option<NodeId> {
    let mut types = self.members(id);
    types.retain(|ty| !self.is_undefined(*ty));
    self.union(&types, Reduction::None)
  }

  /// The keys of a mapped type.
  pub fn mapped_keys(&mut self, mapped: MappedNode) -> NodeId {
    match mapped.keys {
      MappedKeys::All => self.keys_of(mapped.object),
      MappedKeys::Given(keys) => keys,
    }
  }

  fn keys_of(&mut self, object: NodeId) -> NodeId {
    match self.nodes[object] {
      Node::Mapped(mapped) => self.mapped_keys(mapped),
      Node::NoInfer(object) => {
        let keys = self.keys_of(object);
        self.add(Node::NoInfer(keys))
      }
      _ => self.add(Node::Keys(object)),
    }
  }

  /// The constraint of a type in which no type parameter is left. The inner result is none if there is no such type.
  #[allow(clippy::option_option)]
  pub fn base_constraint(&mut self, id: NodeId) -> Option<Option<NodeId>> {
    self.spend()?;
    match self.nodes[id].clone() {
      Node::Intersection(types) => {
        let constraints = types.iter().map(|ty| self.base_constraint(*ty));
        let constraints: Vec<_> = constraints.collect::<Option<_>>()?;
        let constraints: Vec<_> = constraints.into_iter().flatten().collect();
        if constraints == types {
          return Some(Some(id));
        }
        if constraints.is_empty() {
          return Some(None);
        }
        self.intersection(&constraints).map(Some)
      }
      Node::Member(mut object, index) => {
        while let Node::Mapped(MappedNode { object: inner, .. }) | Node::NoInfer(inner) = self.nodes[object] {
          object = inner;
        }
        let Some(object) = self.base_constraint(object)? else {
          return Some(None);
        };
        let mut types = vec![];
        for ty in self.members(object) {
          match self.member_constraint(ty, &index)? {
            Some(ty) => types.push(ty),
            None => return Some(None),
          }
        }
        self.union(&types, Reduction::Literal).map(Some)
      }
      Node::Awaited(ty) => match self.base_constraint(ty)? {
        Some(ty) => self.awaited_place(ty).map(Some),
        None => Some(None),
      },
      Node::NoInfer(ty) => self.base_constraint(ty),
      Node::Parameter(index) => match self.params[index].constraint {
        Some(constraint) => self.base_constraint(constraint),
        None => Some(None),
      },
      Node::Union(types) => {
        let mut constraints = vec![];
        for ty in types {
          match self.base_constraint(ty)? {
            Some(ty) => constraints.push(ty),
            None => return Some(None),
          }
        }
        self.union(&constraints, Reduction::Literal).map(Some)
      }
      _ => Some(Some(id)),
    }
  }

  /// The type of a member of a type argument.
  fn member(&mut self, object: NodeId, name: &MemberName) -> Option<NodeId> {
    match (name, self.nodes[object].clone()) {
      (_, Node::Mapped(_) | Node::Parameter(_)) => Some(self.add(Node::Member(object, name.clone()))),
      (_, Node::NoInfer(object)) => {
        let ty = self.member(object, name)?;
        Some(self.no_infer(ty))
      }
      (MemberName::Name(name), Node::Object(index)) => {
        let is_partial = self.objects[index].is_partial;
        match self.own_property(object, name) {
          Some(ty) if is_partial => {
            let undefined = self.undefined();
            self.union(&[ty, undefined], Reduction::Literal)
          }
          Some(ty) => Some(ty),
          None => Some(self.add(Node::Unknown)),
        }
      }
      (MemberName::Index(_), Node::Array { element, .. }) => Some(element),
      (MemberName::Index(_), Node::Picked { list, .. }) if !self.is_list(list) => self.common_element(list),
      (MemberName::Index(_), Node::Picked { is_optional, list, .. }) => {
        let ty = self.member(list, name)?;
        if !is_optional {
          return Some(ty);
        }
        let undefined = self.undefined();
        self.union(&[ty, undefined], Reduction::Literal)
      }
      (MemberName::Index(index), Node::Tuple { elements, .. }) => {
        let (start, end) = tuple_ends(&elements);
        match elements.get(start.min(*index)) {
          Some(element) if *index < start || end == 0 => Some(element.ty),
          Some(_) => None,
          None => Some(self.undefined()),
        }
      }
      // These types have no such member.
      (
        MemberName::Index(_),
        Node::Empty | Node::Function(_) | Node::Hollow(_) | Node::NonPrimitive | Node::Signature(_) | Node::Unknown,
      )
      | (MemberName::Name(_), Node::Empty | Node::Hollow(_) | Node::NonPrimitive | Node::Unknown) => {
        Some(self.add(Node::Unknown))
      }
      _ => None,
    }
  }

  /// The type of a member of a constraint. The inner result is none if it has no such member that matters.
  #[allow(clippy::option_option)]
  fn member_constraint(&mut self, object: NodeId, name: &MemberName) -> Option<Option<NodeId>> {
    match (name, self.nodes[object].clone()) {
      (MemberName::Index(_), Node::Array { element, .. }) => self.base_constraint(element),
      (MemberName::Index(index), Node::Tuple { elements, .. }) => {
        let (start, _) = tuple_ends(&elements);
        let element = elements
          .get(start.min(*index))
          .filter(|_| elements.len() <= start + 1 || *index < start)?;
        self.base_constraint(element.ty)
      }
      (MemberName::Name(name), Node::Object(_)) => match self.own_property(object, name) {
        Some(ty) => self.base_constraint(ty),
        None => Some(None),
      },
      (MemberName::Name(_), Node::Array { .. } | Node::Tuple { .. })
      | (_, Node::Any | Node::Intersection(_) | Node::Object(_)) => None,
      _ => Some(None),
    }
  }

  /// The type whose members TypeScript uses for a type.
  pub fn apparent(&mut self, id: NodeId) -> Option<NodeId> {
    self.spend()?;
    let unknown = self.add(Node::Unknown);
    let ty = match self.nodes[id] {
      Node::Awaited(_) | Node::Member(..) | Node::NoInfer(_) | Node::Parameter(_) => {
        self.base_constraint(id)?.unwrap_or(unknown)
      }
      _ => id,
    };
    match self.nodes[ty].clone() {
      Node::Intersection(types) => {
        let types = types.into_iter().map(|ty| self.apparent(ty));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        self.intersection(&types)
      }
      Node::Mapped(mapped) => self.apparent_mapped(ty, mapped),
      Node::NonPrimitive => Some(self.add(Node::Empty)),
      _ => Some(ty),
    }
  }

  /// A mapped type for a type parameter whose constraint is a list is the one for this list.
  pub fn apparent_mapped(&mut self, id: NodeId, mapped: MappedNode) -> Option<NodeId> {
    if mapped.keys != MappedKeys::All {
      return Some(id);
    }
    let constraint = match self.nodes[mapped.object] {
      Node::Mapped(inner) => Some(self.apparent_mapped(mapped.object, inner)?),
      _ => self.base_constraint(mapped.object)?,
    };
    match constraint {
      Some(constraint) if self.members(constraint).iter().all(|ty| self.is_list(*ty)) => self.mapped(
        MappedNode {
          object: constraint,
          ..mapped
        },
        &[],
      ),
      _ => Some(id),
    }
  }

  /// The type of a variable with this value, without what is special about a literal.
  pub fn widen(&mut self, id: NodeId) -> Option<NodeId> {
    self.spend()?;
    match self.nodes[id].clone() {
      Node::Array {
        element, is_readonly, ..
      } => {
        let element = self.widen(element)?;
        Some(self.array(element, is_readonly))
      }
      Node::Object(index) if self.objects[index].is_literal => {
        let mut props = self.objects[index].props.clone();
        for (_, ty) in &mut props {
          *ty = self.widen(*ty)?;
        }
        Some(self.object(props, false, self.objects[index].is_readonly))
      }
      Node::Tuple {
        mut elements,
        is_readonly,
        ..
      } => {
        for element in &mut elements {
          element.ty = self.widen(element.ty)?;
        }
        Some(self.add(Node::Tuple {
          elements,
          is_literal: false,
          is_readonly,
        }))
      }
      Node::Union(types) => {
        let types = types.into_iter().map(|ty| self.widen(ty));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        self.union(&types, Reduction::Literal)
      }
      _ => Some(id),
    }
  }

  /// The type of all elements of several lists. There is none if all of them are tuples, whose elements have names in common.
  pub fn common_element(&mut self, id: NodeId) -> Option<NodeId> {
    let lists = self.members(id);
    if lists.iter().all(|ty| matches!(self.nodes[*ty], Node::Tuple { .. })) {
      return None;
    }
    let elements = lists.iter().map(|list| self.element(*list));
    let elements: Vec<_> = elements.collect::<Option<_>>()?;
    self.union(&elements, Reduction::Literal)
  }

  /// The type of all elements of a list.
  pub fn element(&mut self, id: NodeId) -> Option<NodeId> {
    match self.nodes[id].clone() {
      Node::Array { element, .. } => Some(element),
      Node::Tuple { elements, .. } => {
        let types: Vec<_> = elements.iter().map(|element| element.ty).collect();
        self.union(&types, Reduction::Literal)
      }
      _ => None,
    }
  }
}

fn has_union(replay: &Replay, types: &[NodeId]) -> bool {
  types.iter().any(|ty| matches!(replay.nodes[*ty], Node::Union(_)))
}
