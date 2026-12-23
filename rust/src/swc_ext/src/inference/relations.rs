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

use swc_atoms::Atom;

use super::declarations::{CacheKey, IndexKeys, Kind, Property, Shape};
use super::library::{is_function_member, is_object_member, is_primitive_member};
use super::lists::{Element, ElementKind};
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// Whether all of several conditions hold, if that is known.
fn all(results: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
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
fn any(results: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
  let opposites = results.into_iter().map(|result| result.map(|result| !result));
  all(opposites).map(|result| !result)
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
      return any(members.iter().map(|ty| self.is_assignable(source, ty)));
    }
    if let Type::Branded(primitive, scope) = target {
      let parts = [&**primitive, &Type::Object(*scope)];
      return all(parts.map(|part| self.is_assignable(source, part)));
    }
    if let Type::Branded(primitive, scope) = source {
      let result = self.is_assignable(primitive, target);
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
        let is_number = matches!(a, Literal::Number(_)) && x.owner().is_none();
        let is_void = *a == Literal::Undefined && *b == Literal::Void;
        Some(is_void || a == b && (y.owner().is_none() || is_number))
      }
      (Type::Literal(Literal::String(_), _), Type::String) | (Type::Literal(Literal::Number(_), _), Type::Number) => {
        Some(true)
      }
      (Type::Literal(value, _), Type::Object(_)) if value.is_nullish() => Some(false),
      (Type::Literal(..) | Type::Number | Type::String, Type::Object(scope)) => {
        self.has_known_members(*scope, is_primitive_member)
      }
      (Type::Object(scope), Type::Function(_)) => {
        let shape = self.inference.shapes.get(scope)?;
        let is_callable = !self.inference.signatures(*scope).is_empty();
        (shape.kind != Kind::Intersection && !shape.is_open && !is_callable).then_some(false)
      }
      (Type::Function(_), Type::Object(scope)) => self.has_known_members(*scope, is_function_member),
      (Type::Function(source), Type::Function(target)) => {
        // A function without parameters accepts any arguments.
        let has_params = |function: &usize| !self.inference.functions[*function].params.is_empty();
        if has_params(source) {
          return None;
        }
        // Any function can stand for one whose result nobody uses.
        let target = self.return_type(*target)?;
        if target.is_same(&Type::fixed(Literal::Void)) {
          return Some(true);
        }
        let source = self.return_type(*source)?;
        self.is_assignable(&source, &target)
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
      (Type::NonPrimitive, Type::Object(scope)) if self.is_empty_object(*scope) => Some(true),
      (Type::NonPrimitive, Type::Function(_)) => Some(false),
      (Type::NonPrimitive, _) | (_, Type::NonPrimitive) if source.is_disjoint(target) => Some(false),
      (Type::Other, Type::Other) => None,
      (Type::Other, Type::Literal(..) | Type::Number | Type::String) => None,
      (_, Type::Other) => match source {
        Type::Literal(Literal::Number(_) | Literal::String(_), _) => Some(false),
        _ => None,
      },
      (
        Type::Function(_) | Type::Literal(..) | Type::Number | Type::Object(_) | Type::String,
        Type::Literal(..) | Type::Number | Type::String | Type::Symbol,
      )
      | (Type::Literal(..) | Type::Number | Type::String | Type::Symbol, Type::Function(_))
      | (Type::Symbol, Type::Literal(..) | Type::Number | Type::String) => Some(false),
      _ => None,
    }
  }

  /// Compares a value that is no object literal with an object type. Only some of its members are known.
  fn has_known_members(&mut self, target: usize, is_member: impl Fn(&str) -> bool) -> Option<bool> {
    if self.is_empty_object(target) {
      return Some(true);
    }
    if self.inference.shapes.get(&target)?.is_list() {
      return Some(false);
    }
    let names = self.keys(target)?.names;
    let is_missing = |symbols: &mut Self, name: &Atom| !is_member(name) && !symbols.is_optional(target, name);
    if names.iter().any(|name| is_missing(self, name)) {
      return Some(false);
    }
    let has_common = names.iter().any(|name| is_member(name));
    (!has_common && self.is_weak(target)?).then_some(false)
  }

  fn is_assignable_object(&mut self, source: usize, target: usize) -> Option<bool> {
    if self.lacks_common_property(source, target)? {
      return Some(false);
    }
    self.has_type_of_object(source, target)
  }

  /// Whether a type has properties, but all of them can be missing. TypeScript wants a common one then.
  fn is_weak(&mut self, scope: usize) -> Option<bool> {
    for part in self.parts(scope) {
      if self.inference.shapes.get(&part)?.is_list() || !self.inference.signatures(part).is_empty() {
        return Some(false);
      }
      let keys = self.keys(part)?;
      let is_open = keys.names.is_empty() || keys.index.is_some() || keys.has_symbols;
      if is_open || keys.names.iter().any(|name| !self.is_optional(part, name)) {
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
    let names = self.keys(target)?.names;
    let mut has_property = !self.inference.signatures(source).is_empty();
    for scope in self.lineage(source) {
      let shape = self.inference.shapes.get(&scope)?;
      if shape.is_open {
        return Some(false);
      }
      has_property |= shape.is_list() || !shape.names.is_empty();
      let is_built_in = |name: &Atom| shape.is_list() && Self::built_in_member(shape, scope, name).is_some();
      let is_index = |name: &Atom| name.parse::<usize>().is_ok();
      let is_known = |name: &&Atom| shape.names.contains_key(*name) || !is_index(name) && is_built_in(name);
      if names.iter().any(|name| is_known(&name)) {
        return Some(false);
      }
    }
    Some(has_property)
  }

  /// Compares the members of two objects.
  fn has_type_of_object(&mut self, source: usize, target: usize) -> Option<bool> {
    let (from, to) = (self.inference.shapes.get(&source)?, self.inference.shapes.get(&target)?);
    let (is_list, is_open) = (from.is_list(), from.is_open);
    let (source_parts, target_parts) = (self.parts(source), self.parts(target));
    let is_list_part = |scope: &usize| self.inference.shapes.get(scope).is_some_and(Shape::is_list);
    let has_index = |scope: &usize| {
      self
        .inference
        .shapes
        .get(scope)
        .is_some_and(|shape| shape.index.is_some())
    };
    if !to.is_list() {
      if target_parts.len() > 1 && target_parts.iter().any(|part| is_list_part(part) || has_index(part)) {
        return all(target_parts.iter().map(|part| self.has_type_of_object(source, *part)));
      }
      return self.has_properties(source, target);
    }
    if is_list {
      return self.is_assignable_list(source, target);
    }
    if is_open {
      return None;
    }
    if source_parts.len() < 2 || !source_parts.iter().any(is_list_part) {
      return Some(false);
    }
    any(source_parts.iter().map(|part| self.has_type_of_object(*part, target))).filter(|result| *result)
  }

  fn is_assignable_list(&mut self, source: usize, target: usize) -> Option<bool> {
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
      self.is_assignable(element.ty.as_ref()?, expected.ty.as_ref()?)
    });
    all(results)
  }

  /// Whether an object has the properties of another one, which are not the elements of a list.
  fn has_properties(&mut self, source: usize, target: usize) -> Option<bool> {
    let keys = self.keys(target)?;
    let mut names = keys.names;
    let mut results = vec![];
    // The classes whose objects have members that other code cannot use.
    let classes = |symbols: &mut Self, scope| -> Vec<(usize, usize, Vec<Atom>)> {
      let scopes = symbols.lineage(scope).into_iter();
      let class = |scope| {
        let shape = symbols.inference.shapes.get(&scope)?;
        Some((shape.nominal?, scope, shape.hidden.iter().cloned().collect()))
      };
      scopes.filter_map(class).collect()
    };
    let from = classes(self, source);
    for (class, scope, hidden) in classes(self, target) {
      if !from.iter().any(|(known, ..)| *known == class) {
        return self.keys(source).map(|_| false);
      }
      names.extend(hidden);
      if scope != class {
        // The arguments of a generic class can also change the private names, which have no known type.
        results.push(None);
      }
    }
    for name in &names {
      let is_required = !self.is_optional(target, name);
      let result = match self.declared_property(source, name) {
        Property::Missing => Some(!is_required),
        _ if is_required && self.is_optional(source, name) => Some(false),
        _ if self.is_hidden(source, name) != self.is_hidden(target, name) => Some(false),
        Property::Known(ty) => self
          .property(target, name)
          .and_then(|expected| self.is_assignable(&ty, &expected)),
        Property::Unknown => None,
      };
      if result == Some(false) {
        return result;
      }
      results.push(result);
    }
    if let Some(index) = keys.index {
      let expected = self.declaration(|symbols| symbols.field(index));
      results.push(self.has_index(source, keys.index_keys, expected?));
    }
    if keys.has_symbols {
      results.push(None);
    }
    all(results)
  }

  /// Whether other code cannot use a member of an object.
  fn is_hidden(&mut self, scope: usize, name: &Atom) -> bool {
    let scopes = self.lineage(scope);
    let mut shapes = scopes.iter().filter_map(|scope| self.inference.shapes.get(scope));
    let shape = shapes.find(|shape| shape.names.contains_key(name));
    shape.is_some_and(|shape| shape.hidden.contains(name))
  }

  /// The type of a property of an object that surely exists, or that the object declares as an optional one.
  pub(super) fn declared_property(&mut self, scope: usize, name: &Atom) -> Property {
    match self.explicit_property(scope, name) {
      Property::Missing if is_object_member(name) => Property::Known(Type::Other),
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
    if self.inference.shapes.get(&source)?.is_list() {
      if has_strings {
        return Some(false);
      }
      let element = self.element(&Type::Object(source))?;
      return self.is_assignable(&element, &expected);
    }
    let keys = self.keys(source)?;
    let mut results = vec![];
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
    if !shapes.all(is_complete) || !self.inference.signatures(source).is_empty() {
      return Some(false);
    }
    for name in keys.names {
      if !has_strings && name.parse::<f64>().is_err() {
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
}
