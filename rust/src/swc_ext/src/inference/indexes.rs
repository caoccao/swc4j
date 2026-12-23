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

//! The index signatures of objects, e.g. `{ [name: string]: number }`, and how TypeScript applies them.

use swc_ecma_ast::*;

use super::declarations::{Field, Kind, Property, Shape};
use super::relations::all;
use super::types::{Literal, Type, is_numeric, is_symbol_name};
use crate::symbols::Symbols;

/// The names that an index signature covers.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum IndexKey {
  Number,
  String,
  Symbol,
}

impl IndexKey {
  /// The one for a name of a property.
  pub fn of(name: &str) -> Self {
    if is_symbol_name(name) {
      Self::Symbol
    } else if is_numeric(name) {
      Self::Number
    } else {
      Self::String
    }
  }

  /// The type of the key.
  pub fn ty(self) -> Type {
    match self {
      Self::Number => Type::Number,
      Self::String => Type::String,
      Self::Symbol => Type::Symbol,
    }
  }

  /// Whether a signature with this key covers the names of another one.
  fn covers(self, key: Self) -> bool {
    self == key || (self == Self::String && key == Self::Number)
  }
}

/// The index signatures of an object type. An object can have one for each kind of names.
#[derive(Clone, Default)]
pub(crate) struct Indexes<'a> {
  pub numbers: Option<Field<'a>>,
  pub strings: Option<Field<'a>>,
  pub symbols: Option<Field<'a>>,
  /// The ones for other names with the types of their keys, e.g. for a template literal type or for an unknown one.
  pub others: Vec<(Type, Field<'a>)>,
  /// The ones whose keys nothing has read yet.
  unread: Vec<(usize, &'a TsType, Field<'a>)>,
}

impl<'a> Indexes<'a> {
  /// An index signature that covers all strings and numbers.
  pub fn of_strings(field: Field<'a>) -> Self {
    Self {
      strings: Some(field),
      ..Default::default()
    }
  }

  pub fn add_signature(&mut self, block: usize, signature: &'a TsIndexSignature) {
    let annotation =
      |annotation: &'a Option<Box<TsTypeAnn>>| annotation.as_ref().map(|annotation| &*annotation.type_ann);
    let field = Field::Mapped(block, annotation(&signature.type_ann), false);
    match signature.params.first() {
      Some(TsFnParam::Ident(id)) if let Some(keys) = annotation(&id.type_ann) => self.unread.push((block, keys, field)),
      _ => self.others.push((Type::Other, field)),
    }
  }

  /// Adds the signature for the keys of a type. The first one with the same keys counts.
  pub fn insert(&mut self, keys: &Type, field: &Field<'a>) {
    for keys in keys.members() {
      let index = match keys {
        Type::Any | Type::String => &mut self.strings,
        Type::Number => &mut self.numbers,
        Type::Symbol => &mut self.symbols,
        _ => {
          self.others.push((keys.clone(), field.clone()));
          continue;
        }
      };
      index.get_or_insert_with(|| field.clone());
    }
  }

  pub fn is_empty(&self) -> bool {
    self.others.is_empty()
      && self.numbers.is_none()
      && self.strings.is_none()
      && self.symbols.is_none()
      && self.unread.is_empty()
  }

  fn get(&self, key: IndexKey) -> &Option<Field<'a>> {
    match key {
      IndexKey::Number => &self.numbers,
      IndexKey::String => &self.strings,
      IndexKey::Symbol => &self.symbols,
    }
  }

  /// The signatures with their keys.
  pub fn iter(&self) -> impl Iterator<Item = (IndexKey, &Field<'a>)> {
    let keys = [IndexKey::Number, IndexKey::String, IndexKey::Symbol];
    keys.into_iter().filter_map(|key| Some((key, self.get(key).as_ref()?)))
  }

  /// The signature that gives a property with such a name its type.
  fn applicable(&self, key: IndexKey) -> Option<&Field<'a>> {
    self.get(key).as_ref().or(if key == IndexKey::Number {
      self.strings.as_ref()
    } else {
      None
    })
  }

  /// The type of `keyof` for the signatures.
  pub fn keys(&self) -> Vec<Option<Type>> {
    let keys = self.iter().flat_map(|(key, _)| match key {
      IndexKey::Number => vec![Some(Type::Number)],
      IndexKey::String => vec![Some(Type::String), Some(Type::Number)],
      IndexKey::Symbol => vec![Some(Type::Symbol)],
    });
    let others = self.others.iter().map(|(keys, _)| match keys {
      Type::Template(_) => Some(keys.clone()),
      _ => None,
    });
    keys.chain(others).collect()
  }

  pub fn map(self, mut map: impl FnMut(Field<'a>) -> Field<'a>) -> Self {
    Self {
      numbers: self.numbers.map(&mut map),
      strings: self.strings.map(&mut map),
      symbols: self.symbols.map(&mut map),
      others: self
        .others
        .into_iter()
        .map(|(keys, field)| (keys, map(field)))
        .collect(),
      unread: self.unread,
    }
  }

  /// Adds the ones of a base type, unless there are nearer ones for the same names.
  fn inherit(&mut self, base: Self) {
    self.numbers = self.numbers.take().or(base.numbers);
    self.strings = self.strings.take().or(base.strings);
    self.symbols = self.symbols.take().or(base.symbols);
    self.others.extend(base.others);
  }
}

impl<'a> Symbols<'a> {
  /// Find out which names the index signatures of an object cover.
  pub(super) fn read_indexes(&mut self, scope: usize) {
    let Some(shape) = self.inference.shapes.get_mut(&scope) else {
      return;
    };
    for (block, keys, field) in std::mem::take(&mut shape.indexes.unread) {
      let keys = self.declaration(|symbols| symbols.type_of(block, keys));
      if let Some(shape) = self.inference.shapes.get_mut(&scope) {
        shape.indexes.insert(&keys.unwrap_or(Type::Other), &field);
      }
    }
  }

  /// The index signatures of an object with the ones that it inherits, if all of them are known.
  pub(super) fn indexes(&mut self, scope: usize) -> Option<Indexes<'a>> {
    self.nested(|symbols| symbols.nested_indexes(scope))
  }

  fn nested_indexes(&mut self, scope: usize) -> Option<Indexes<'a>> {
    self.read_indexes(scope);
    let Some(shape) = self.inference.shapes.get(&scope) else {
      return (!self.inference.signatures(scope).is_empty()).then(Indexes::default);
    };
    if shape.is_open {
      return None;
    }
    if shape.is_list() {
      let element = self.element(&Type::Object(scope));
      return Some(Indexes {
        numbers: Some(Field::Known(element)),
        ..Default::default()
      });
    }
    let (count, is_intersection) = (shape.bases.len(), shape.kind == Kind::Intersection);
    let mut indexes = shape.indexes.clone();
    if self.has_numeric_members(scope) {
      // The object of an enum also has the names of its numbers.
      indexes.numbers = Some(Field::Known(Some(Type::String)));
    }
    for index in 0..count {
      let base = self.base(scope, index)?;
      let base = self.indexes(base)?;
      if is_intersection {
        indexes = Indexes {
          numbers: self.shared_index(indexes.numbers, base.numbers),
          strings: self.shared_index(indexes.strings, base.strings),
          symbols: self.shared_index(indexes.symbols, base.symbols),
          others: indexes.others.into_iter().chain(base.others).collect(),
          unread: vec![],
        };
      } else {
        indexes.inherit(base);
      }
    }
    Some(indexes)
  }

  /// The signature of an intersection. The value has the types of all of its parts.
  fn shared_index(&mut self, first: Option<Field<'a>>, second: Option<Field<'a>>) -> Option<Field<'a>> {
    let (Some(first), Some(second)) = (first.clone(), second.clone()) else {
      return first.or(second);
    };
    let types = [first, second].map(|field| self.declaration(|symbols| symbols.field(field)));
    Some(Field::Known(self.intersection(types)))
  }

  /// Whether a scope belongs to an enum with a number.
  fn has_numeric_members(&mut self, scope: usize) -> bool {
    self.inference.is_enum(scope) && {
      let members = self.expand(&Type::Enum(scope));
      let is_number = |ty: &Type| matches!(ty, Type::Literal(value, _) if value.is_number());
      members.iter().any(is_number)
    }
  }

  /// The type that the index signatures of an object give a property with such a name.
  pub(super) fn index_type(&mut self, scope: usize, key: IndexKey) -> Property {
    let Some(indexes) = self.indexes(scope) else {
      return Property::Unknown;
    };
    if let Some(field) = indexes.applicable(key).cloned() {
      let ty = self.declaration(|symbols| symbols.field(field));
      return ty.map_or(Property::Unknown, Property::Known);
    }
    if !indexes.others.is_empty() && key != IndexKey::Symbol {
      Property::Unknown
    } else {
      Property::Missing
    }
  }

  /// Whether a value of any type satisfies the index signatures of a target. An object alone also does if all of its
  /// members have the right types, but not a part of an intersection.
  pub(super) fn has_indexes(&mut self, source: &Type, target: &Indexes<'a>, is_part: bool) -> Option<bool> {
    let is_object = matches!(source.plain(), Type::Function(_) | Type::NonPrimitive | Type::Object(_));
    let mut results = vec![];
    for (key, field) in target.iter() {
      let field = field.clone();
      let expected = self.declaration(|symbols| symbols.field(field));
      results.push(match (expected, source.plain()) {
        // Every object has members of any type.
        (Some(Type::Any), _) if target.strings.is_some() && is_object => Some(true),
        (Some(expected), Type::Object(scope)) => self.has_index(*scope, key, &expected, is_part),
        (Some(expected), Type::Literal(Literal::String(_), _) | Type::String | Type::Template(_))
          if key == IndexKey::Number =>
        {
          self.is_assignable(&Type::String, &expected)
        }
        (Some(_), _) => Some(false),
        (None, _) => None,
      });
    }
    for (keys, field) in target.others.clone() {
      let expected = self.declaration(|symbols| symbols.field(field));
      results.push(match (expected, source.plain()) {
        (Some(Type::Any), _) if target.strings.is_some() && is_object => Some(true),
        (Some(expected), Type::Object(scope)) => self.has_other_index(*scope, &keys, &expected, is_part),
        _ => None,
      });
    }
    all(results)
  }

  /// The same for an index signature with other keys, which might not cover the names of an object.
  fn has_other_index(&mut self, source: usize, keys: &Type, expected: &Type, is_part: bool) -> Option<bool> {
    let indexes = self.indexes(source)?;
    let same = indexes.others.iter().find(|(known, _)| known.is_same(keys));
    let field = same.map(|(_, field)| field).or(match indexes.others.as_slice() {
      [] => indexes.strings.as_ref().filter(|_| matches!(keys, Type::Template(_))),
      _ => None,
    });
    if let Some(field) = field.cloned() {
      let ty = self.declaration(|symbols| symbols.field(field))?;
      return self.is_assignable(&ty, expected);
    }
    if is_part || !indexes.is_empty() {
      return None;
    }
    let mut results = vec![];
    for name in self.keys(source)?.names {
      let ty = self.property(source, &name);
      let result = ty.and_then(|ty| self.is_assignable(&ty, expected));
      results.push(result.filter(|result| *result));
    }
    all(results)
  }

  /// Whether all members of an object that an index signature covers have its type.
  fn has_index(&mut self, source: usize, key: IndexKey, expected: &Type, is_part: bool) -> Option<bool> {
    let indexes = self.indexes(source)?;
    if let Some(field) = indexes.applicable(key).cloned() {
      let ty = self.declaration(|symbols| symbols.field(field))?;
      return match (&ty, expected) {
        // This also applies to the members of the members.
        (Type::Object(source), Type::Object(target)) if is_part => self.is_assignable_object(*source, *target, true),
        _ => self.is_assignable(&ty, expected),
      };
    }
    if is_part {
      return Some(false);
    }
    // Other code can add members to an interface, and a class can have more of them.
    let scopes = self.lineage(source);
    let mut shapes = scopes.iter().filter_map(|scope| self.inference.shapes.get(scope));
    let is_complete =
      |shape: &Shape| !shape.is_interface && !shape.is_instance && !shape.is_list() && shape.kind != Kind::Class;
    if !shapes.all(is_complete) || scopes.iter().any(|scope| self.inference.is_callable(*scope)) {
      return Some(false);
    }
    let mut results = vec![];
    for (_, field) in indexes.iter().filter(|(known, _)| key.covers(*known)) {
      let field = field.clone();
      let ty = self.declaration(|symbols| symbols.field(field));
      results.push(ty.and_then(|ty| self.is_assignable(&ty, expected)));
    }
    if key == IndexKey::Number && !indexes.others.is_empty() {
      results.push(None);
    }
    if key == IndexKey::String {
      for (_, field) in indexes.others {
        let ty = self.declaration(|symbols| symbols.field(field));
        results.push(ty.and_then(|ty| self.is_assignable(&ty, expected)));
      }
    }
    for name in self.keys(source)?.names {
      if !key.covers(IndexKey::of(&name)) {
        continue;
      }
      let ty = self.property(source, &name);
      let undefined = Type::fixed(Literal::Undefined);
      results.push(ty.and_then(|ty| {
        let is_optional = key != IndexKey::Number && !ty.is_same(&undefined) && self.is_optional(source, &name);
        let ty = if is_optional {
          ty.without(Type::is_undefined)
        } else {
          ty
        };
        self.is_assignable(&ty, expected)
      }));
    }
    all(results)
  }
}
