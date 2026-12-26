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

//! The elements of arrays and tuples, with the rules that TypeScript has for rest elements and optional ones.

use swc_atoms::Atom;

use super::declarations::{Kind, Shape};
use super::types::{Literal, MAX_TYPES, Type, UniqueSymbol, is_numeric, is_symbol_name};
use crate::symbols::Symbols;

/// The elements of a tuple that another one can contain. Longer ones have an unknown type.
pub(super) const MAX_ELEMENTS: usize = 1000;

/// The members of arrays and tuples whose names are symbols.
pub(super) const SYMBOLS: [&str; 2] = ["iterator", "unscopables"];

/// How often an element of a tuple exists.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ElementKind {
  Optional,
  Required,
  /// Any number of elements.
  Rest,
}

#[derive(Clone)]
pub(super) struct Element {
  pub kind: ElementKind,
  pub ty: Option<Type>,
}

impl Element {
  pub fn new(kind: ElementKind, ty: Option<Type>) -> Self {
    let ty = if kind == ElementKind::Optional {
      Type::optional(ty)
    } else {
      ty
    };
    Self { kind, ty }
  }
}

/// A part of a tuple in the source.
#[derive(Clone)]
pub(super) enum Part {
  Element(Element),
  /// `...value`, which has the elements of the value.
  Spread(Type),
}

/// The elements of a tuple from its rest element on, which have no known position.
#[derive(Clone)]
pub(crate) struct Tail {
  /// The elements after the rest element. All of them exist.
  pub ends: Vec<Option<Type>>,
  pub rest: Option<Type>,
}

impl Tail {
  /// The type of an element at any position after the known ones.
  pub fn ty(&self) -> Option<Type> {
    Type::union(std::iter::once(&self.rest).chain(&self.ends).cloned())
  }
}

/// A tuple or an array with these elements. Only the last ones can be optional, and all other elements between the first and the
/// last one without a fixed number belong to one rest element.
fn tuple<'a>(mut elements: Vec<Element>) -> Shape<'a> {
  let first_rest = elements.iter().position(|element| element.kind == ElementKind::Rest);
  let last_open = elements
    .iter()
    .rposition(|element| element.kind != ElementKind::Required);
  let last_required = elements
    .iter()
    .rposition(|element| element.kind == ElementKind::Required);
  for element in &mut elements[..last_required.unwrap_or_default()] {
    if element.kind == ElementKind::Optional {
      element.kind = ElementKind::Required;
    }
  }
  let tail = first_rest.zip(last_open).map(|(first, last)| {
    let ends = elements.split_off(last + 1);
    let rest = elements.split_off(first);
    Tail {
      ends: ends.into_iter().map(|element| element.ty).collect(),
      rest: Type::union(rest.into_iter().map(|element| element.ty)),
    }
  });
  // `[...T[]]` is `T[]`.
  if elements.is_empty()
    && let Some(Tail { ends, rest }) = &tail
    && ends.is_empty()
  {
    return Shape::array(rest.clone());
  }
  let is_optional = |element: &&Element| element.kind == ElementKind::Optional;
  Shape {
    optional: elements.iter().filter(is_optional).count(),
    tail,
    ..Shape::tuple(elements.into_iter().map(|element| element.ty))
  }
}

impl<'a> Symbols<'a> {
  /// The type of a tuple with these parts. A spread union gives a union of tuples.
  pub(super) fn tuple(&mut self, parts: Vec<Part>, is_readonly: bool) -> Option<Type> {
    let mut alternatives = vec![vec![]];
    for part in parts {
      let spread = match part {
        Part::Element(element) => {
          alternatives
            .iter_mut()
            .for_each(|elements| elements.push(element.clone()));
          continue;
        }
        Part::Spread(ty) => ty,
      };
      let members: Vec<_> = spread
        .members()
        .iter()
        .map(|ty| self.spread_elements(ty))
        .collect::<Option<_>>()?;
      if let [member] = members.as_slice() {
        // The elements before it stay where they are.
        alternatives
          .iter_mut()
          .for_each(|elements| elements.extend(member.iter().cloned()));
        if alternatives.iter().map(Vec::len).sum::<usize>() > MAX_ELEMENTS {
          return None;
        }
        continue;
      }
      let length = alternatives
        .iter()
        .chain(&members)
        .map(Vec::len)
        .max()
        .unwrap_or_default();
      if alternatives.len() * members.len() > MAX_TYPES || length > MAX_TYPES {
        return None;
      }
      let combine = |elements: Vec<Element>| {
        let combined = members
          .iter()
          .map(move |member| elements.iter().chain(member).cloned().collect::<Vec<_>>());
        combined.collect::<Vec<_>>()
      };
      alternatives = alternatives.into_iter().flat_map(combine).collect();
    }
    let types: Vec<_> = alternatives
      .into_iter()
      .map(|elements| {
        Some(self.shape(Shape {
          is_readonly,
          ..tuple(elements)
        }))
      })
      .collect();
    Type::union(types)
  }

  /// The elements that a spread value adds to a tuple. The result is none for a tuple with too many of them.
  fn spread_elements(&mut self, ty: &Type) -> Option<Vec<Element>> {
    if let Type::Object(scope) = ty.plain()
      && self.inference.shapes.get(scope).is_some_and(Shape::is_list)
    {
      return self.list_elements(*scope);
    }
    let element = match ty {
      Type::Parameter(name) => Some(Type::Spread(name.clone())),
      ty => self.element(ty),
    };
    Some(vec![Element::new(ElementKind::Rest, element)])
  }

  /// The elements of an array, which is one rest element, or of a tuple.
  pub(super) fn list_elements(&mut self, scope: usize) -> Option<Vec<Element>> {
    let shape = self.inference.shapes.get(&scope)?;
    if !shape.is_list() || shape.is_open || shape.names.len() > MAX_ELEMENTS {
      return None;
    }
    if shape.kind == Kind::Array {
      let element = self.element(&Type::Object(scope));
      return Some(vec![Element::new(ElementKind::Rest, element)]);
    }
    let (count, optional, tail) = (shape.names.len(), shape.optional, shape.tail.clone());
    let mut elements = vec![];
    for index in 0..count {
      let kind = if index < count - optional {
        ElementKind::Required
      } else {
        ElementKind::Optional
      };
      let ty = self.property(scope, &index.to_string().into());
      elements.push(Element { kind, ty });
    }
    if let Some(Tail { ends, rest }) = tail {
      elements.push(Element::new(ElementKind::Rest, rest));
      let ends = ends.into_iter().map(|ty| Element::new(ElementKind::Required, ty));
      elements.extend(ends);
    }
    Some(elements)
  }

  /// The type of an array or a tuple with other elements. The function gets the type of an element and its index, unless
  /// an element in front of it stands for any number of them, or the element itself does.
  pub(super) fn changed_list(
    &mut self,
    scope: usize,
    is_optional: Option<bool>,
    is_readonly: Option<bool>,
    mut change: impl FnMut(&mut Self, Option<usize>, Option<Type>) -> Option<Type>,
  ) -> Option<Type> {
    let shape = self.inference.shapes.get(&scope)?;
    let (is_array, is_readonly) = (shape.kind == Kind::Array, is_readonly.unwrap_or(shape.is_readonly));
    let mut parts = vec![];
    let mut is_known = true;
    for (index, element) in self.list_elements(scope)?.into_iter().enumerate() {
      is_known &= element.kind != ElementKind::Rest;
      let ty = change(self, is_known.then_some(index), element.ty);
      let (kind, ty) = match (element.kind, is_optional) {
        (ElementKind::Rest, Some(true)) => (ElementKind::Rest, Type::optional(ty)),
        (ElementKind::Rest, Some(false)) => (ElementKind::Rest, ty.map(|ty| ty.without(Type::is_undefined))),
        (ElementKind::Required, Some(true)) => (ElementKind::Optional, ty),
        (ElementKind::Optional, Some(false)) => (ElementKind::Required, ty.map(|ty| ty.without(Type::is_undefined))),
        (kind, _) => (kind, ty),
      };
      parts.push(Part::Element(Element::new(kind, ty)));
    }
    if is_array && let [Part::Element(element)] = parts.as_slice() {
      return Some(self.shape(Shape {
        is_readonly,
        ..Shape::array(element.ty.clone())
      }));
    }
    self.tuple(parts, is_readonly)
  }

  /// Whether a type is an array or a tuple whose elements can change.
  pub(super) fn is_mutable_list(&self, ty: &Type) -> bool {
    let shape = match ty {
      Type::Object(scope) => self.inference.shapes.get(scope),
      _ => None,
    };
    shape.is_some_and(|shape| shape.is_list() && !shape.is_readonly)
  }

  /// The same for an intersection with such a list.
  pub(super) fn has_mutable_list(&self, ty: &Type) -> bool {
    match ty {
      Type::Object(scope) => {
        let mut parts = self.parts(*scope).into_iter().map(Type::Object);
        parts.any(|ty| self.is_mutable_list(&ty))
      }
      _ => false,
    }
  }

  /// The same type, but the elements of its arrays and tuples can change, or cannot.
  pub(super) fn with_mutability(&mut self, ty: Type, is_mutable: bool) -> Option<Type> {
    let members: Vec<_> = ty
      .members()
      .iter()
      .map(|ty| {
        let shape = match ty {
          Type::Object(scope) => self.inference.shapes.get(scope),
          _ => None,
        };
        let shape = shape.filter(|shape| shape.is_list() && shape.is_readonly == is_mutable);
        Some(match shape.cloned() {
          Some(shape) => self.shape(Shape {
            is_readonly: !is_mutable,
            ..shape
          }),
          None => ty.clone(),
        })
      })
      .collect();
    Type::union(members)
  }

  /// The type of all elements of a union for a position that none of its tuples has. TypeScript reads the number index
  /// signature of the whole union then, unless all members are tuples.
  pub(super) fn element_after_tuples(&mut self, ty: &Type, name: &Atom) -> Option<Option<Type>> {
    if !is_numeric(name) {
      return None;
    }
    let (mut has_tuple, mut has_others) = (false, false);
    for member in ty.members() {
      let kind = match member.plain() {
        Type::Library(_) | Type::Literal(Literal::String(_), _) | Type::String | Type::Template(_) => Kind::Array,
        Type::Object(scope) => {
          let shape = self.inference.shapes.get(scope)?;
          if shape.kind == Kind::Tuple && shape.names.contains_key(name) {
            return None;
          }
          shape.kind
        }
        _ => return None,
      };
      match kind {
        Kind::Array => has_others = true,
        Kind::Tuple => has_tuple = true,
        _ => return None,
      }
    }
    (has_tuple && has_others).then(|| self.element(ty))
  }

  /// The elements of an array after the first ones, which a pattern puts into a new array.
  pub(super) fn rest(&mut self, ty: &Type, start: usize) -> Option<Type> {
    if let Type::Union(types) = ty.plain() {
      let kinds = types.iter().map(|ty| match ty.plain() {
        Type::Object(scope) => self.inference.shapes.get(scope).map(|shape| shape.kind),
        _ => None,
      });
      let kinds: Vec<_> = kinds.collect::<Option<_>>()?;
      if kinds.iter().all(|kind| *kind == Kind::Tuple) {
        let types: Vec<_> = types.iter().map(|ty| self.rest(ty, start)).collect();
        return Type::union(types);
      }
      let are_lists = kinds.iter().all(|kind| matches!(kind, Kind::Array | Kind::Tuple));
      return are_lists.then(|| {
        let element = self.element(ty);
        self.shape(Shape::array(element))
      });
    }
    let Type::Object(scope) = ty.plain() else {
      return None;
    };
    let shape = self.inference.shapes.get(scope)?;
    match shape.kind {
      Kind::Array if !shape.is_readonly => Some(ty.clone()),
      Kind::Array => {
        let element = self.element(ty);
        Some(self.shape(Shape::array(element)))
      }
      Kind::Tuple if shape.names.len() <= MAX_ELEMENTS => {
        if let Some(tail) = shape.tail.as_ref().filter(|_| start > shape.names.len()) {
          let ty = tail.ty();
          return Some(self.shape(Shape::array(ty)));
        }
        let names = (start..shape.names.len()).filter_map(|index| {
          let field = shape.names.get(&Atom::from(index.to_string()))?;
          Some(((index - start).to_string().into(), field.clone()))
        });
        let shape = Shape {
          is_open: shape.is_open,
          kind: Kind::Tuple,
          names: names.collect(),
          optional: shape.optional.min(shape.names.len().saturating_sub(start)),
          tail: shape.tail.clone(),
          ..Default::default()
        };
        Some(self.shape(shape))
      }
      _ => None,
    }
  }

  /// The type of a member that the kind of a shape tells.
  pub(super) fn built_in_member(shape: &Shape<'a>, scope: usize, name: &Atom) -> Option<Option<Type>> {
    let is_index = is_numeric(name);
    match shape.kind {
      Kind::Array | Kind::Tuple if is_symbol_name(name) => {
        let symbol = UniqueSymbol::from_name(name)?;
        let is_known = matches!(&symbol, UniqueSymbol::WellKnown(name) if SYMBOLS.contains(&name.as_str()));
        is_known.then(|| Some(Type::Method(scope, name.clone())))
      }
      Kind::Array if is_index => shape.element.clone(),
      Kind::Tuple if is_index => shape.tail.as_ref().map(Tail::ty),
      Kind::Tuple if name == "length" && shape.is_open => Some(None),
      Kind::Tuple if name == "length" && shape.tail.is_none() => {
        let lengths = shape.names.len() - shape.optional..=shape.names.len();
        Some(Type::union(
          lengths.map(|length| Some(Type::fixed(Literal::number(length as f64)))),
        ))
      }
      Kind::Array | Kind::Tuple if name == "length" => Some(Some(Type::Number)),
      Kind::Map | Kind::Set if name == "size" => Some(Some(Type::Number)),
      Kind::Array | Kind::Tuple if shape.is_readonly && super::library::is_mutating(name) => None,
      kind => super::library::is_method(kind, name).then(|| Some(Type::Method(scope, name.clone()))),
    }
  }
}
