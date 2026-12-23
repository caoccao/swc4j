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

//! Whether a value of one type is also one of another type, as TypeScript compares them.

use std::collections::BTreeSet;

use swc_atoms::Atom;

use super::declarations::{Base, CacheKey, IndexKeys, Kind, Property, Shape, Visibility};
use super::library::{has_own_member, is_object_member, primitive_index};
use super::lists::{Element, ElementKind};
use super::signatures::SignatureKind;
use super::types::{Literal, MAX_TYPES, Type, is_numeric};
use crate::symbols::Symbols;

/// TypeScript gives up on a union if the values of an object have more combinations.
const MAX_COMBINATIONS: usize = 25;

/// Whether all of several conditions hold, if that is known.
pub(super) fn all(results: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
  let mut all = Some(true);
  for result in results {
    match result {
      Some(true) => {}
      Some(false) => return Some(false),
      None => all = None,
    }
  }
  all
}

/// Whether one of several conditions holds, if that is known.
pub(super) fn any(results: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
  let opposites = results.into_iter().map(|result| result.map(|result| !result));
  all(opposites).map(|result| !result)
}

/// The nearest declaration of a member.
struct Site {
  /// The class around it.
  class: Option<usize>,
  scope: usize,
  visibility: Option<Visibility>,
}

impl<'a> Symbols<'a> {
  /// Whether a value of the first type is one of the second type, if that is known.
  pub(super) fn is_assignable(&mut self, source: &Type, target: &Type) -> Option<bool> {
    self.nested(|symbols| symbols.nested_assignable(source, target))
  }

  /// Whether a type is `{} | null | undefined`, which TypeScript treats like `unknown`.
  fn has_all_values(&self, ty: &Type) -> bool {
    let is_empty = |ty: &Type| matches!(ty, Type::Object(scope) if self.is_empty_object(*scope));
    let nullish = [Literal::Null, Literal::Undefined].map(Type::fixed);
    ty.members().iter().any(is_empty) && nullish.iter().all(|nullish| ty.has(nullish))
  }

  fn nested_assignable(&mut self, source: &Type, target: &Type) -> Option<bool> {
    if source.is_same(target) {
      return Some(true);
    }
    match (source, target) {
      (Type::Any | Type::Auto, target) if target.is_never() => return Some(false),
      (_, Type::Any | Type::Auto | Type::Unknown) | (Type::Any | Type::Auto, _) => return Some(true),
      (_, target) if self.has_all_values(target) => return Some(true),
      (Type::Unknown, _) => return Some(false),
      (Type::Parameter(_), _) | (_, Type::Parameter(_)) => return None,
      (Type::Opaque(source), target) => return self.is_assignable(source, target),
      (source, Type::Opaque(target)) => return self.is_assignable(source, target),
      _ => {}
    }
    if let Type::Union(_) | Type::Enum(_) = source {
      let members = self.expand(source);
      if members.contains(source) {
        return None;
      }
      return all(members.iter().map(|ty| self.is_assignable(ty, target)));
    }
    if let Type::Union(_) | Type::Enum(_) = target {
      let members = self.expand(target);
      if members.contains(target) {
        return None;
      }
      let result = any(members.iter().map(|ty| self.is_assignable(source, ty)));
      return match source {
        // The members can also cover the values of an object together.
        Type::Object(scope) if result != Some(true) => any([result, self.has_alternatives(*scope, &members)]),
        _ => result,
      };
    }
    if let Type::Branded(primitive, scope) = target {
      let parts = [&**primitive, &Type::Object(*scope)];
      return all(parts.map(|part| self.is_assignable(source, part)));
    }
    if let Type::Branded(primitive, scope) = source {
      let result = self.is_assignable(primitive, target);
      if result != Some(true) && matches!(target, Type::Function(_)) {
        return self.is_assignable(&Type::Object(*scope), target);
      }
      if result == Some(true) || !matches!(target, Type::NonPrimitive | Type::Object(_)) {
        return result;
      }
      // Only an object type alone has an index signature that follows from its members.
      if let Type::Object(target) = target
        && self.keys(*target).is_some_and(|keys| keys.index.is_some())
        && self.keys(*scope)?.index.is_none()
      {
        return result;
      }
      // The members of a string or a number and the ones of the object can also be enough together.
      let object = self.is_assignable(&Type::Object(*scope), target);
      return object.filter(|is_assignable| *is_assignable || primitive.is_nullish());
    }
    match (source, target) {
      (Type::Literal(a, x), Type::Literal(b, y)) => {
        let is_void = *a == Literal::Undefined && *b == Literal::Void;
        let is_number = matches!(a, Literal::Number(_));
        Some(match (x.owner(), y.owner()) {
          _ if a != b => is_void,
          (_, None) => true,
          (None, Some(_)) => is_number,
          (Some(x), Some(y)) => self.is_same_enum(x, y),
        })
      }
      (Type::Literal(Literal::String(_), _), Type::String) | (Type::Literal(Literal::Number(_), _), Type::Number) => {
        Some(true)
      }
      // Any number is assignable to the member of an enum.
      (Type::Number, Type::Literal(Literal::Number(_), origin)) => Some(origin.owner().is_some()),
      (Type::Unique(_), Type::Symbol) => Some(true),
      (Type::Literal(value, _), Type::Object(_)) if value.is_nullish() => Some(false),
      (
        Type::Function(_)
        | Type::Literal(..)
        | Type::NonPrimitive
        | Type::Number
        | Type::String
        | Type::Symbol
        | Type::Unique(_),
        Type::Object(scope),
      ) => self.has_members(source, *scope),
      (Type::Function(_) | Type::Object(_), Type::Function(function)) => {
        let signatures = self.signatures_of(source, SignatureKind::Call)?;
        self.has_each_signature(&signatures, &[*function])
      }
      (Type::Object(source), Type::Object(target)) => {
        // Objects can share their parts, or contain themselves.
        let key = (*source, *target);
        if let Some(known) = self.inference.assignable.get(&key).copied() {
          self.recall(&CacheKey::Assignable(key));
          return known;
        }
        self.inference.assignable.insert(key, Some(true));
        let (is_assignable, origin) = self.track(|symbols| symbols.is_assignable_object(*source, *target));
        self.inference.assignable.insert(key, is_assignable);
        self.unsettle(CacheKey::Assignable(key), origin);
        is_assignable
      }
      (Type::Function(_) | Type::Global(_) | Type::Method(..) | Type::Object(_), Type::NonPrimitive) => Some(true),
      (Type::NonPrimitive, Type::Function(_)) => Some(false),
      (_, Type::Object(scope)) if self.is_empty_object(*scope) => Some(true),
      (Type::NonPrimitive, _) | (_, Type::NonPrimitive) if source.is_disjoint(target) => Some(false),
      (Type::Other, Type::Other) => None,
      (Type::Other, Type::Literal(..) | Type::Number | Type::String) => None,
      (_, Type::Other) => match source {
        Type::Literal(Literal::Number(_) | Literal::String(_), _) => Some(false),
        _ => None,
      },
      (
        Type::Function(_)
        | Type::Literal(..)
        | Type::Number
        | Type::Object(_)
        | Type::String
        | Type::Symbol
        | Type::Unique(_),
        Type::Literal(..) | Type::Number | Type::String | Type::Symbol | Type::Unique(_),
      )
      | (Type::Literal(..) | Type::Number | Type::String | Type::Symbol | Type::Unique(_), Type::Function(_)) => {
        Some(false)
      }
      _ => None,
    }
  }

  /// Compares a value that is no object with an object type by the members that all values of its kind have.
  fn has_members(&mut self, source: &Type, target: usize) -> Option<bool> {
    let parts = self.parts(target);
    if parts.len() > 1 {
      return all(parts.into_iter().map(|part| self.has_members(source, part)));
    }
    if self.is_empty_object(target) {
      return Some(true);
    }
    if self.inference.shapes.get(&target)?.is_list() {
      return Some(false);
    }
    let keys = self.all_keys(target)?;
    if !keys.lists.is_empty() || keys.has_private_names {
      return Some(false);
    }
    let mut results = vec![];
    let mut has_common = *source == Type::NonPrimitive;
    for (name, is_hidden) in keys
      .names
      .iter()
      .map(|name| (name, false))
      .chain(keys.hidden.iter().map(|name| (name, true)))
    {
      let member = self.apparent_member(source, name);
      has_common |= !matches!(member, Property::Missing) && has_own_member(source, name);
      results.push(match member {
        Property::Missing => Some(self.is_optional(target, name)),
        _ if is_hidden => Some(false),
        Property::Known(ty) => {
          let expected = self.property(target, name);
          expected.and_then(|expected| self.is_assignable(&ty, &expected))
        }
        Property::Unknown => None,
      });
    }
    results.push(self.has_signatures(source, target));
    if let Some(index) = keys.index {
      results.push(match primitive_index(source) {
        Some(ty) if keys.index_keys == IndexKeys::Numbers => {
          let expected = self.declaration(|symbols| symbols.field(index));
          expected.and_then(|expected| self.is_assignable(&ty, &expected))
        }
        Some(_) if keys.index_keys == IndexKeys::SomeStrings => None,
        _ => Some(false),
      });
    }
    if !keys.symbols.is_empty() {
      results.push(None);
    }
    if !has_common && self.is_weak(target)? {
      return Some(false);
    }
    all(results)
  }

  fn is_assignable_object(&mut self, source: usize, target: usize) -> Option<bool> {
    if self.lacks_common_property(source, target)? {
      return Some(false);
    }
    self.has_type_of_object(source, target, &BTreeSet::new())
  }

  /// Whether a type has properties, but all of them can be missing. TypeScript wants a common one then.
  fn is_weak(&mut self, scope: usize) -> Option<bool> {
    for kind in [SignatureKind::Call, SignatureKind::Construct] {
      if !self.signatures_of(&Type::Object(scope), kind)?.is_empty() {
        return Some(false);
      }
    }
    for part in self.parts(scope) {
      if self.inference.shapes.get(&part)?.is_list() {
        return Some(false);
      }
      let keys = self.all_keys(part)?;
      let has_other =
        !keys.lists.is_empty() || keys.index.is_some() || !keys.symbols.is_empty() || keys.has_private_names;
      let mut names = keys.names.iter().chain(&keys.hidden).peekable();
      if has_other || names.peek().is_none() || names.any(|name| !self.is_optional(part, name)) {
        return Some(false);
      }
    }
    Some(true)
  }

  /// Whether the target needs a property that the source has, too, but there is none.
  fn lacks_common_property(&mut self, source: usize, target: usize) -> Option<bool> {
    if self.inference.shapes.get(&target)?.is_list() || !self.is_weak(target)? {
      return Some(false);
    }
    let mut names = vec![];
    for part in self.parts(target) {
      let keys = self.all_keys(part)?;
      names.extend(keys.names);
      names.extend(keys.hidden);
    }
    let mut has_property = self.inference.is_callable(source);
    for scope in self.lineage(source) {
      let Some(shape) = self.inference.shapes.get(&scope) else {
        // The members of a function can have further declarations.
        continue;
      };
      if shape.is_open {
        return Some(false);
      }
      has_property |= shape.is_list() || !shape.names.is_empty() || self.inference.is_callable(scope);
      let is_built_in = |name: &Atom| shape.is_list() && Self::built_in_member(shape, scope, name).is_some();
      let is_known = |name: &&Atom| shape.names.contains_key(*name) || !is_numeric(name) && is_built_in(name);
      if names.iter().any(|name| is_known(&name)) {
        return Some(false);
      }
    }
    Some(has_property)
  }

  /// The arrays and tuples that an object is or inherits from.
  pub(super) fn lists_of(&mut self, scope: usize) -> Vec<usize> {
    let mut scopes = self.lineage(scope);
    scopes.retain(|scope| self.inference.shapes.get(scope).is_some_and(Shape::is_list));
    scopes
  }

  /// Compares the members of two objects, except the ones that something else has compared already.
  fn has_type_of_object(&mut self, source: usize, target: usize, compared: &BTreeSet<Atom>) -> Option<bool> {
    let parts = self.parts(target);
    if parts.len() > 1 {
      let results = parts
        .iter()
        .map(|part| self.has_type_of_object(source, *part, compared));
      return all(results.collect::<Vec<_>>());
    }
    let parts = self.parts(source);
    if parts.len() > 1 && compared.is_empty() {
      // An index signature does not follow from the members of a single part.
      let needs_index = self.all_keys(target).is_some_and(|keys| {
        let has_any =
          |symbols: &mut Self, index| symbols.declaration(|symbols| symbols.field(index)) == Some(Type::Any);
        let index = keys.index;
        index.is_some_and(|index| !(keys.index_keys.has_strings() && has_any(self, index)))
      });
      let results = parts.iter().map(|part| {
        if needs_index && self.all_keys(*part)?.index.is_none() {
          return Some(false);
        }
        self.is_assignable_object(*part, target)
      });
      if any(results.collect::<Vec<_>>()) == Some(true) {
        // Another part can still have an optional property with a different type.
        return if parts.contains(&target) || self.inference.shapes.get(&target)?.is_list() {
          Some(true)
        } else {
          self.has_optional_properties(source, target)
        };
      }
    }
    if self.inference.shapes.get(&target)?.is_list() {
      return self.has_type_of_list(source, target, compared);
    }
    let mut results = vec![self.has_properties(source, target, compared)];
    if results[0] != Some(false) {
      results.push(self.has_signatures(&Type::Object(source), target));
    }
    all(results)
  }

  fn has_type_of_list(&mut self, source: usize, target: usize, compared: &BTreeSet<Atom>) -> Option<bool> {
    let lists = self.lists_of(source);
    if lists.is_empty() {
      let scopes = self.lineage(source);
      let is_unknown = |scope: usize| {
        let shape = self.inference.shapes.get(&scope);
        shape.is_none_or(|shape| shape.is_open || shape.bases.iter().any(|(_, base)| matches!(base, Base::Unknown)))
      };
      return (!scopes.into_iter().any(is_unknown)).then_some(false);
    }
    let results = lists
      .iter()
      .map(|list| self.is_assignable_list(*list, target, compared));
    let result = any(results.collect::<Vec<_>>());
    if result != Some(false) || lists.contains(&source) || self.inference.shapes.get(&target)?.kind == Kind::Array {
      return result;
    }
    // An interface can extend an array and declare the elements and the length of a tuple.
    let shape = self.inference.shapes.get(&target)?;
    let required = shape.names.len() - shape.optional;
    let names: Vec<Atom> = (0..required).map(|index| index.to_string().into()).collect();
    let is_missing = |name: &Atom| matches!(self.explicit_property(source, name), Property::Missing);
    if names.iter().any(is_missing) {
      return Some(false);
    }
    let length: Atom = "length".into();
    let (length, expected) = (self.property(source, &length)?, self.property(target, &length)?);
    self
      .is_assignable(&length, &expected)
      .filter(|is_assignable| !is_assignable)
  }

  fn is_assignable_list(&mut self, source: usize, target: usize, compared: &BTreeSet<Atom>) -> Option<bool> {
    let (from, to) = (self.inference.shapes.get(&source)?, self.inference.shapes.get(&target)?);
    if from.is_readonly && !to.is_readonly {
      return Some(false);
    }
    if to.kind == Kind::Array {
      let (source, target) = (Type::Object(source), Type::Object(target));
      let (source, target) = (self.element(&source)?, self.element(&target)?);
      return self.is_assignable(&source, &target);
    }
    let (source, target) = (self.list_elements(source)?, self.list_elements(target)?);
    let is_rest = |element: &Element| element.kind == ElementKind::Rest;
    let required = target.iter().filter(|element| element.kind == ElementKind::Required);
    let is_source_open = source.iter().any(is_rest);
    if !is_source_open && source.len() < required.count() {
      return Some(false);
    }
    let rest = target.iter().position(is_rest);
    if rest.is_none() && (is_source_open || target.len() < source.len()) {
      return Some(false);
    }
    let results = source.iter().enumerate().map(|(index, element)| {
      let from_end = source.len() - 1 - index;
      let expected = match rest {
        // The elements before the rest element count from the start, and the ones after it from the end.
        Some(rest) if index >= rest => &target[target.len() - 1 - from_end.min(target.len() - 1 - rest)],
        _ => &target[index],
      };
      if expected.kind == ElementKind::Required && element.kind != ElementKind::Required {
        return Some(false);
      }
      if !compared.is_empty() && compared.contains(&Atom::from(index.to_string())) {
        return Some(true);
      }
      self.is_assignable(element.ty.as_ref()?, expected.ty.as_ref()?)
    });
    all(results)
  }

  /// Whether an object has the properties of another one, which are not the elements of a list.
  fn has_properties(&mut self, source: usize, target: usize, compared: &BTreeSet<Atom>) -> Option<bool> {
    let keys = self.all_keys(target)?;
    let mut results = vec![];
    if keys.has_private_names {
      results.push(self.has_private_names_of(source, target));
    }
    for list in keys.lists {
      results.push(self.has_type_of_object(source, list, compared));
    }
    for name in keys.names.iter().chain(&keys.hidden) {
      if compared.contains(name) {
        continue;
      }
      let result = self.has_type_of_property(source, target, name);
      if result == Some(false) {
        return result;
      }
      results.push(result);
    }
    if let Some(index) = keys.index {
      let expected = self.declaration(|symbols| symbols.field(index));
      results.push(self.has_index(source, keys.index_keys, expected?));
    }
    if !keys.symbols.is_empty() {
      results.push(None);
    }
    all(results)
  }

  fn has_optional_properties(&mut self, source: usize, target: usize) -> Option<bool> {
    let keys = self.all_keys(target)?;
    let results = keys.names.iter().map(|name| {
      if self.is_optional(target, name) {
        self.has_type_of_property(source, target, name)
      } else {
        Some(true)
      }
    });
    all(results)
  }

  fn has_type_of_property(&mut self, source: usize, target: usize, name: &Atom) -> Option<bool> {
    let is_required = !self.is_optional(target, name);
    match self.declared_property(source, name) {
      // TypeScript compares the arguments of `Record` before the properties.
      Property::Missing if is_required && self.are_records(source, target) => {
        let (ty, expected) = (self.property(source, name)?, self.property(target, name)?);
        self.is_assignable(&ty, &expected)
      }
      Property::Missing => Some(!is_required),
      _ if is_required && self.is_optional(source, name) => Some(false),
      property => match (self.is_visible(source, target, name)?, property) {
        (true, Property::Known(ty)) => {
          let expected = self.property(target, name)?;
          self.is_assignable(&ty, &expected)
        }
        (true, _) => None,
        (false, _) => Some(false),
      },
    }
  }

  /// Whether two objects have the type `Record`, and the first one of them for all strings.
  fn are_records(&self, source: usize, target: usize) -> bool {
    let shapes = [source, target].map(|scope| self.inference.shapes.get(&scope));
    let has_strings = shapes[0].is_some_and(|shape| shape.index.is_some() && shape.index_keys.has_strings());
    has_strings && shapes.iter().all(|shape| shape.is_some_and(|shape| shape.is_record))
  }

  /// Whether an object belongs to the classes of the target that have names such as `#a`, which have no known types.
  fn has_private_names_of(&mut self, source: usize, target: usize) -> Option<bool> {
    let scopes = self.lineage(source);
    let mut results = vec![];
    for scope in self.lineage(target) {
      let shape = self.inference.shapes.get(&scope)?;
      if !shape.has_private_names {
        continue;
      }
      let class = shape.class;
      let mut shapes = scopes.iter().map(|scope| (scope, self.inference.shapes.get(scope)));
      let own = shapes.find(|(_, shape)| shape.is_some_and(|shape| shape.class == class));
      results.push(match own {
        // The arguments of a generic class can also change the types.
        Some((own, _)) => (*own == scope).then_some(true),
        None => self.all_keys(source).map(|_| false),
      });
    }
    all(results)
  }

  /// The nearest declaration of a member. The one of an intersection is as visible as its most private one.
  fn site(&mut self, scope: usize, name: &Atom) -> Option<Site> {
    let mut sites = vec![];
    for part in self.parts(scope) {
      let scopes = self.lineage(part);
      let mut shapes = scopes
        .iter()
        .filter_map(|scope| Some((*scope, self.inference.shapes.get(scope)?)));
      sites.extend(
        shapes
          .find(|(_, shape)| shape.names.contains_key(name))
          .map(|(scope, shape)| Site {
            class: shape.class,
            scope,
            visibility: shape.hidden.get(name).copied(),
          }),
      );
    }
    let order = [Some(Visibility::Private), None, Some(Visibility::Protected)];
    let rank = |site: &Site| order.iter().position(|visibility| *visibility == site.visibility);
    sites.into_iter().min_by_key(rank)
  }

  /// Whether a member of an object is as visible as the target asks. A private one must be the same, and a protected one
  /// can only be replaced in a derived class.
  fn is_visible(&mut self, source: usize, target: usize, name: &Atom) -> Option<bool> {
    let (from, to) = (self.site(source, name), self.site(target, name));
    if from.is_none() && matches!(self.explicit_property(source, name), Property::Unknown) {
      return None;
    }
    let visibility = |site: &Option<Site>| site.as_ref().and_then(|site| site.visibility);
    let class = |site: &Option<Site>| site.as_ref().and_then(|site| site.class);
    Some(match (visibility(&from), visibility(&to)) {
      (Some(Visibility::Private), _) | (_, Some(Visibility::Private)) => class(&from) == class(&to),
      (_, Some(Visibility::Protected)) => {
        let scopes = from
          .filter(|site| site.class.is_some())
          .map(|site| self.lineage(site.scope));
        let class = class(&to);
        scopes.unwrap_or_default().iter().any(|scope| {
          let shape = self.inference.shapes.get(scope);
          shape.is_some_and(|shape| shape.class == class)
        })
      }
      (from, None) => from.is_none(),
    })
  }

  /// The type of a property of an object that surely exists, or that the object declares as an optional one.
  pub(super) fn declared_property(&mut self, scope: usize, name: &Atom) -> Property {
    match self.explicit_property(scope, name) {
      Property::Missing if is_object_member(name) => Property::Known(self.object_member(name)),
      property => property,
    }
  }

  /// Whether all members of an object that an index signature covers have its type.
  fn has_index(&mut self, source: usize, index_keys: IndexKeys<'a>, expected: Type) -> Option<bool> {
    let has_strings = index_keys.has_strings();
    if index_keys == IndexKeys::SomeStrings {
      return None;
    }
    if has_strings && expected.is_any() {
      return Some(true);
    }
    if !self.lists_of(source).is_empty() {
      if has_strings {
        return Some(false);
      }
      let element = self.element(&Type::Object(source))?;
      return self.is_assignable(&element, &expected);
    }
    let keys = self.keys(source)?;
    let mut results = vec![];
    if self.inference.is_enum(source) {
      // The object of an enum also has the names of its numbers.
      let members = self.expand(&Type::Enum(source));
      let is_number = |ty: &Type| matches!(ty, Type::Literal(Literal::Number(_), _) | Type::Number);
      if members.iter().any(is_number) {
        results.push(self.is_assignable(&Type::String, &expected));
      }
    }
    let parts = self.parts(source).into_iter();
    let indices = parts.filter(|part| {
      self
        .inference
        .shapes
        .get(part)
        .is_some_and(|shape| shape.index.is_some())
    });
    if indices.count() > 1 {
      return None;
    }
    if let Some(index) = keys.index {
      if keys.index_keys == IndexKeys::SomeStrings {
        return None;
      }
      let ty = self.declaration(|symbols| symbols.field(index))?;
      let result = self.is_assignable(&ty, &expected);
      if keys.index_keys.has_strings() || !has_strings {
        return result;
      }
      results.push(result);
    }
    // Other code can add members to an interface, and a class can have more of them.
    let scopes = self.lineage(source);
    let mut shapes = scopes.iter().filter_map(|scope| self.inference.shapes.get(scope));
    let is_complete = |shape: &Shape| !shape.is_interface && !shape.is_instance && shape.kind != Kind::Class;
    if !shapes.all(is_complete) || scopes.iter().any(|scope| self.inference.is_callable(*scope)) {
      return Some(false);
    }
    for name in keys.names {
      if !has_strings && !is_numeric(&name) {
        continue;
      }
      let ty = self.property(source, &name);
      let undefined = Type::fixed(Literal::Undefined);
      results.push(ty.and_then(|ty| {
        let is_optional = has_strings && !ty.is_same(&undefined) && self.is_optional(source, &name);
        let ty = if is_optional {
          ty.without(Type::is_undefined)
        } else {
          ty
        };
        self.is_assignable(&ty, &expected)
      }));
    }
    all(results)
  }

  /// The names of the properties that tell the members of a union apart. TypeScript only looks at the ones whose types
  /// differ, and of which one is a literal type.
  fn discriminants(&mut self, source: usize, targets: &[usize]) -> Option<Vec<Atom>> {
    let shape = self.inference.shapes.get(&source)?;
    let names: Vec<_> = if shape.kind == Kind::Tuple {
      let length: Atom = "length".into();
      shape.names.keys().cloned().chain([length]).collect()
    } else if shape.is_list() {
      return Some(vec![]);
    } else {
      self.all_keys(source)?.names
    };
    if names.len() * targets.len() > MAX_TYPES * MAX_TYPES {
      return None;
    }
    let mut discriminants = vec![];
    for name in names {
      let mut types: Vec<Type> = vec![];
      for target in targets {
        match self.explicit_member(*target, &name) {
          Property::Known(ty) => types.push(ty),
          Property::Missing => {}
          Property::Unknown => return None,
        }
      }
      let differs = types.windows(2).any(|types| !types[0].is_same(&types[1]));
      if differs && types.iter().any(Type::is_literal) {
        discriminants.push(name);
      }
    }
    Some(discriminants)
  }

  /// The type of a member that an object declares, or of the length of a tuple.
  fn explicit_member(&mut self, scope: usize, name: &Atom) -> Property {
    let is_tuple = self
      .inference
      .shapes
      .get(&scope)
      .is_some_and(|shape| shape.kind == Kind::Tuple);
    if is_tuple && name == "length" {
      self.find_property(scope, name)
    } else {
      self.explicit_property(scope, name)
    }
  }

  /// Whether each value that an object can have belongs to one of several object types, e.g. `{ a: boolean }` to
  /// `{ a: true } | { a: false }`.
  fn has_alternatives(&mut self, source: usize, targets: &[Type]) -> Option<bool> {
    let targets: Vec<_> = targets
      .iter()
      .filter_map(|ty| match ty.plain() {
        Type::Object(scope) => Some(*scope),
        _ => None,
      })
      .collect();
    if targets.len() < 2 {
      return Some(false);
    }
    let names = self.discriminants(source, &targets)?;
    if names.is_empty() {
      return Some(false);
    }
    let mut combinations: Vec<Vec<Type>> = vec![vec![]];
    for name in &names {
      let ty = match self.explicit_member(source, name) {
        Property::Known(ty) => ty,
        _ => return None,
      };
      let values = self.expand(&ty);
      if combinations.len() * values.len() > MAX_COMBINATIONS {
        return Some(false);
      }
      let combine = |known: Vec<Type>| {
        let combined = values.iter().map(move |value| {
          let mut known = known.clone();
          known.push(value.clone());
          known
        });
        combined.collect::<Vec<_>>()
      };
      combinations = combinations.into_iter().flat_map(combine).collect();
    }
    let mut matching = BTreeSet::new();
    for values in combinations {
      let mut has_match = false;
      for target in &targets {
        let results = names.iter().zip(&values).map(|(name, value)| {
          let expected = match self.explicit_member(*target, name) {
            Property::Known(ty) => ty,
            Property::Missing => return Some(false),
            Property::Unknown => return None,
          };
          all([
            self.is_assignable(value, &expected),
            self.is_visible(source, *target, name),
          ])
        });
        if all(results.collect::<Vec<_>>())? {
          matching.insert(*target);
          has_match = true;
        }
      }
      if !has_match {
        return Some(false);
      }
    }
    let compared: BTreeSet<_> = names.into_iter().collect();
    let results = matching
      .into_iter()
      .map(|target| self.has_type_of_object(source, target, &compared));
    all(results.collect::<Vec<_>>())
  }
}
