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

//! The index signatures of objects, e.g. `{ [name: string]: number }`, and how TypeScript applies them.

use swc_ecma_ast::*;

use super::declarations::{Field, Kind, Property, Relation, Shape};
use super::relations::{all, any};
use super::types::{Literal, Type, is_numeric};
use crate::symbols::Symbols;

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
    let field = Field::Mapped(block, annotation(&signature.type_ann), None);
    match signature.params.first() {
      Some(TsFnParam::Ident(id)) if let Some(keys) = annotation(&id.type_ann) => self.unread.push((block, keys, field)),
      _ => self.others.push((Type::Other, field)),
    }
  }

  /// Reads the types of the signatures of a class in the scopes with its type arguments.
  pub fn move_to(&mut self, scope: &mut impl FnMut(usize) -> usize) {
    for (block, _, field) in &mut self.unread {
      *block = scope(*block);
      field.move_to(scope);
    }
    self.others.iter_mut().for_each(|(_, field)| field.move_to(scope));
  }

  /// Adds the signature for the keys of a type. `combine` gets the known one with the same keys and the new one.
  fn add(&mut self, keys: &Type, field: Field<'a>, combine: impl Fn(Field<'a>, Field<'a>) -> Field<'a>) {
    let known = match keys {
      Type::Any | Type::String => &mut self.strings,
      Type::Number => &mut self.numbers,
      Type::Symbol => &mut self.symbols,
      _ => {
        match self.others.iter_mut().find(|(known, _)| known.is_same(keys)) {
          Some((_, known)) => *known = combine(known.clone(), field),
          None => self.others.push((keys.clone(), field)),
        }
        return;
      }
    };
    *known = Some(match known.take() {
      Some(known) => combine(known, field),
      None => field,
    });
  }

  /// Adds the signature of a mapped type for a key. Several keys can become the same one.
  pub fn insert(&mut self, keys: &Type, field: Field<'a>) {
    self.add(keys, field, Field::or);
  }

  pub fn is_empty(&self) -> bool {
    self.iter().next().is_none() && self.unread.is_empty()
  }

  /// The signatures with the types of their keys.
  pub fn iter(&self) -> impl Iterator<Item = (Type, &Field<'a>)> {
    let kinds = [
      (Type::Number, &self.numbers),
      (Type::String, &self.strings),
      (Type::Symbol, &self.symbols),
    ];
    let kinds = kinds
      .into_iter()
      .filter_map(|(keys, field)| Some((keys, field.as_ref()?)));
    kinds.chain(self.others.iter().map(|(keys, field)| (keys.clone(), field)))
  }

  /// The type of `keyof` for the signatures.
  pub fn keys(&self) -> Vec<Option<Type>> {
    let keys = self.iter().flat_map(|(keys, _)| match keys {
      Type::Other => vec![None],
      Type::String => vec![Some(Type::String), Some(Type::Number)],
      keys => vec![Some(keys)],
    });
    keys.collect()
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
  fn inherit(&mut self, base: &Self) {
    for (keys, field) in base.iter() {
      self.add(&keys, field.clone(), |known, _| known);
    }
  }

  /// Adds the ones of another part of an intersection. The value has the types of all of its parts.
  fn intersect(&mut self, part: &Self) {
    for (keys, field) in part.iter() {
      self.add(&keys, field.clone(), Field::and);
    }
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
        for keys in keys.unwrap_or(Type::Other).members() {
          // The first one with the same keys counts.
          shape.indexes.add(keys, field.clone(), |known, _| known);
        }
      }
    }
  }

  /// The index signatures of an object with the ones that it inherits, if all of them are known. Objects can share their
  /// bases, so each one is only read once.
  pub(super) fn indexes(&mut self, scope: usize) -> Option<Indexes<'a>> {
    if let Some(known) = self.inference.known_indexes.get(&scope) {
      return Some(known.clone());
    }
    // An object that inherits from itself has nothing more.
    self.inference.known_indexes.insert(scope, Indexes::default());
    let indexes = self.nested(|symbols| symbols.nested_indexes(scope));
    match &indexes {
      Some(indexes) => self.inference.known_indexes.insert(scope, indexes.clone()),
      None => self.inference.known_indexes.remove(&scope),
    };
    indexes
  }

  fn nested_indexes(&mut self, scope: usize) -> Option<Indexes<'a>> {
    #[cfg(test)]
    {
      self.inference.collected_indexes += 1;
    }
    self.read_indexes(scope);
    let Some(shape) = self.inference.shapes.get(&scope) else {
      return (!self.inference.signatures(scope).is_empty()).then(Indexes::default);
    };
    if shape.is_open {
      return None;
    }
    if shape.is_list() {
      return Some(Indexes {
        numbers: Some(Field::Element(scope)),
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
        indexes.intersect(&base);
      } else {
        indexes.inherit(&base);
      }
    }
    Some(indexes)
  }

  /// Whether a scope belongs to an enum with a number.
  fn has_numeric_members(&mut self, scope: usize) -> bool {
    self.inference.is_enum(scope) && {
      let members = self.expand(&Type::Enum(scope));
      let is_number = |ty: &Type| matches!(ty, Type::Literal(value, _) if value.is_number());
      members.iter().any(is_number)
    }
  }

  /// Whether an index signature with some keys covers another key. All properties are strings for JavaScript, so a
  /// signature for strings also covers numbers, and one for numbers the strings that look like one.
  pub(super) fn is_covered(&mut self, key: &Type, keys: &Type) -> Option<bool> {
    match (key.plain(), keys) {
      (_, Type::Other) => None,
      (Type::Literal(Literal::String(text), _), Type::Number) => Some(is_numeric(text)),
      (Type::Template(template), Type::Number) => {
        let is_plain = template.0.iter().all(|text| text.is_empty());
        Some(is_plain && template.1.as_slice() == [Type::Number])
      }
      (key, Type::String) => {
        let results = [Type::String, Type::Number].map(|keys| self.is_assignable(key, &keys));
        any(results)
      }
      (key, keys) => self.is_assignable(key, keys),
    }
  }

  /// The type of a property with a key that no declaration names. The signature for all strings only counts if no other
  /// one covers the key, and the property has the types of all other ones.
  fn applicable_type(&mut self, indexes: &Indexes<'a>, key: &Type) -> Property {
    let mut fields: Option<Field<'a>> = None;
    for (keys, field) in indexes.iter().filter(|(keys, _)| *keys != Type::String) {
      match self.is_covered(key, &keys) {
        Some(true) => {
          fields = Some(match fields {
            Some(known) => known.and(field.clone()),
            None => field.clone(),
          });
        }
        Some(false) => {}
        None => return Property::Unknown,
      }
    }
    if fields.is_none()
      && let Some(field) = &indexes.strings
    {
      match self.is_covered(key, &Type::String) {
        Some(true) => fields = Some(field.clone()),
        Some(false) => {}
        None => return Property::Unknown,
      }
    }
    match fields {
      Some(field) => {
        let ty = self.declaration(|symbols| symbols.field(field));
        ty.map_or(Property::Unknown, Property::Known)
      }
      None => Property::Missing,
    }
  }

  /// An empty key selects only index signatures shared by every union alternative. An intersection
  /// instead combines all declarations of the same key, including those of a boxed primitive.
  pub(super) fn never_index(&mut self, object: &Type) -> Option<Type> {
    let mut common: Option<Indexes<'a>> = None;
    for member in object.members() {
      let (ty, extra) = match member.plain() {
        Type::Any => return Some(Type::Any),
        Type::Unknown | Type::Enum(_) => return Some(Type::never()),
        ty if ty.is_nullish() => return Some(Type::never()),
        Type::Branded(primitive, scope) => (&**primitive, Some(*scope)),
        ty => (ty, None),
      };
      let scope = self.object_of(ty)?;
      self.read_enum(scope);
      let mut indexes = self.indexes(scope)?;
      if let Some(scope) = extra {
        indexes.intersect(&self.indexes(scope)?);
      }
      if let Some(previous) = common {
        let mut shared = Indexes::default();
        for (key, field) in previous.iter() {
          if let Some((_, other)) = indexes.iter().find(|(other, _)| key.is_same(other)) {
            shared.insert(&key, field.clone().or(other.clone()));
          }
        }
        indexes = shared;
      }
      common = Some(indexes);
    }
    match self.applicable_type(&common.unwrap_or_default(), &Type::never()) {
      Property::Known(ty) => Some(ty),
      Property::Missing => Some(Type::never()),
      Property::Unknown => None,
    }
  }

  /// The type that the index signatures of an object give a property with such a key.
  pub(super) fn index_type(&mut self, scope: usize, key: &Type) -> Property {
    match self.indexes(scope) {
      Some(indexes) => self.applicable_type(&indexes, key),
      None => Property::Unknown,
    }
  }

  pub(super) fn has_any_string_index(&mut self, scope: usize) -> Option<bool> {
    let Some(field) = self.indexes(scope)?.strings else {
      return Some(false);
    };
    Some(self.declaration(|symbols| symbols.field(field))?.is_any())
  }

  /// Whether a value of any type satisfies the index signatures of a target. An object alone also does if all of its
  /// members have the right types, but not a part of an intersection.
  pub(super) fn has_indexes(&mut self, source: &Type, target: &Indexes<'a>, is_part: bool) -> Option<bool> {
    let is_object = matches!(source.plain(), Type::Function(_) | Type::NonPrimitive | Type::Object(_));
    let mut results = vec![];
    for (keys, field) in target.iter() {
      let field = field.clone();
      let expected = self.declaration(|symbols| symbols.field(field));
      results.push(match (expected, source.plain()) {
        // Every object has members of any type.
        (Some(Type::Any), _) if target.strings.is_some() && is_object => Some(true),
        (Some(expected), Type::Object(scope)) => self.has_index(*scope, &keys, &expected, is_part),
        // A string has its characters.
        (Some(expected), Type::Literal(Literal::String(_), _) | Type::String | Type::Template(_)) => {
          let is_covered = self.is_covered(&keys, &Type::Number);
          all([is_covered, self.is_assignable(&Type::String, &expected)])
        }
        (Some(_), _) if keys != Type::Other => Some(false),
        _ => None,
      });
    }
    all(results)
  }

  /// Whether all members of an object that an index signature covers have its type.
  fn has_index(&mut self, source: usize, keys: &Type, expected: &Type, is_part: bool) -> Option<bool> {
    let indexes = self.indexes(source)?;
    match self.applicable_type(&indexes, keys) {
      Property::Known(ty) => {
        return match (&ty, expected) {
          // This also applies to the members of the members.
          (Type::Object(source), Type::Object(target)) if is_part => self.is_assignable_object(*source, *target, true),
          _ => self.is_assignable(&ty, expected),
        };
      }
      Property::Missing => {}
      Property::Unknown => return None,
    }
    let is_literal = self.inference.shapes.get(&source).is_some_and(|shape| shape.is_literal);
    if is_part || self.inference.relation == Relation::StrictSubtype && !is_literal {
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
    for (known, field) in indexes.iter() {
      let is_covered = self.is_covered(&known, keys);
      if is_covered == Some(false) {
        continue;
      }
      let field = field.clone();
      let ty = self.declaration(|symbols| symbols.field(field));
      let result = ty.and_then(|ty| self.is_assignable(&ty, expected));
      results.push(result.filter(|result| is_covered.is_some() || *result));
    }
    let members = self.keys(source)?;
    for name in &members.names {
      // TypeScript finds no key for a name that is a number and a string, so each signature has to accept it.
      let is_covered = if members.has_both(name) {
        Some(true)
      } else {
        members.ty(name).and_then(|key| self.is_covered(&key, keys))
      };
      if is_covered == Some(false) {
        continue;
      }
      let undefined = Type::fixed(Literal::Undefined);
      let result = self.property(source, name).and_then(|ty| {
        let is_optional = *keys != Type::Number && !ty.is_same(&undefined) && self.is_optional(source, name);
        let ty = if is_optional {
          ty.without(Type::is_undefined)
        } else {
          ty
        };
        self.is_assignable(&ty, expected)
      });
      results.push(result.filter(|result| is_covered.is_some() || *result));
    }
    all(results)
  }
}

/// Interfaces can share their bases. The work belongs to the number of interfaces, not to the paths between them.
#[test]
fn test_shared_bases() {
  let collected = |levels: usize, index: &str| {
    let mut code = format!("interface B0 {{ [k: {index}]: 'x' }} interface A0 extends B0 {{}} ");
    for level in 1..=levels {
      let bases = format!("extends A{0}, B{0} {{}}", level - 1);
      code += &format!("interface A{level} {bases} interface B{level} {bases} ");
    }
    code += &format!(
      "const k: A{levels}['a'] = 'x'; class F {{ static [k]() {{}} }} namespace F {{ export interface x {{}} }} import V = F.x; export = V;"
    );
    crate::symbols::read_members(&code, |symbols| symbols.inference.collected_indexes)
  };
  for index in ["string", "`a${string}`"] {
    let growth = collected(8, index) - collected(4, index);
    assert_eq!(growth, collected(12, index) - collected(8, index));
  }
}
