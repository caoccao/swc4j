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

//! Whether a value of one type is also one of another type, as TypeScript compares them.

use std::collections::BTreeSet;
use std::rc::Rc;

use swc_atoms::Atom;

use super::declarations::{AliasOrigin, Base, Comparison, Kind, Property, Relation, Shape, TypeName, Visibility};
use super::library::{has_own_member, is_object_member};
use super::lists::{Element, ElementKind};
use super::signatures::SignatureKind;
use super::substitution::WaitingValue;
use super::templates::{is_any_case, is_part_of};
use super::types::{Literal, MAX_TYPES, Type, is_numeric};
use super::variances::Relationship;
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

/// What the arguments of two types with the same generic alias tell about the types.
enum Arguments {
  /// They exclude each other, whatever the members are.
  Excluded,
  /// They are enough, whatever the members are.
  Matching,
  /// The members decide.
  Members,
  /// The members only decide if they match.
  Unclear,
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

  /// Compares two types in another way.
  pub(super) fn is_related(&mut self, relation: Relation, source: &Type, target: &Type) -> Option<bool> {
    let parent = std::mem::replace(&mut self.inference.relation, relation);
    let is_part = std::mem::replace(&mut self.inference.is_target_part, false);
    let result = self.is_assignable(source, target);
    self.inference.is_target_part = is_part;
    self.inference.relation = parent;
    result
  }

  /// Whether a type is `{} | null | undefined`, which TypeScript treats like `unknown`.
  fn has_all_values(&self, ty: &Type) -> bool {
    let is_empty = |ty: &Type| matches!(ty, Type::Object(scope) if self.is_empty_object(*scope));
    let nullish = [Literal::Null, Literal::Undefined].map(Type::fixed);
    ty.members().iter().any(is_empty) && nullish.iter().all(|nullish| ty.has(nullish))
  }

  fn nested_assignable(&mut self, source: &Type, target: &Type) -> Option<bool> {
    if let Type::Literal(value, _) = source
      && source.is_recent() != target.is_recent()
    {
      if target.is_recent() {
        return (!source.is_same(target)).then_some(false);
      }
      if !target.members().iter().any(|ty| ty.is_recent() && ty.is_same(source)) {
        // Without this key, the type has no value, which is assignable to everything.
        let source = Type::fixed(value.clone());
        return self.is_assignable(&source, target).filter(|result| *result);
      }
    }
    // A type parameter belongs to a union that contains it, even before its argument is known.
    if source.is_same(target) || matches!(source, Type::Parameter(_)) && target.members().contains(source) {
      let is_unclear = |ty: &Type| self.inference.unclear.contains(ty);
      return (!source.members().iter().any(is_unclear)).then_some(true);
    }
    let relation = self.inference.relation;
    match (source, target) {
      (source, target) if source.is_any() && target.is_never() => return Some(false),
      (source, Type::Unknown) if source.is_any() => return Some(relation != Relation::StrictSubtype),
      (_, target) if target.is_any() || *target == Type::Unknown => return Some(true),
      (source, _) if source.is_any() => return Some(!relation.is_subtype()),
      (_, target) if !relation.is_subtype() && self.has_all_values(target) => return Some(true),
      (source, target) if self.inference.open.is_active && (self.is_open(source) || self.is_open(target)) => {
        return self.compare_open_types(source, target);
      }
      (Type::Unknown, _) => return Some(false),
      // In the code of a generic function, a value of its type parameter has the type of the constraint.
      (Type::Parameter(id), target)
        if relation != Relation::Comparable
          && !self.is_open_parameter(id)
          && matches!(self.inference.type_names.get(id), Some(TypeName::Parameter(..)))
          && self.parameters_of(target).is_empty() =>
      {
        return match self.constraint_or_unknown(id)? {
          Type::Unknown => Some(false),
          constraint => self.is_assignable(&constraint, target),
        };
      }
      (source, target) if source.as_parameter().or(target.as_parameter()).is_some() => return None,
      (Type::Waiting(_), target) if let Some(WaitingValue::Uninferred(source)) = self.waited_value(source) => {
        return self.is_assignable(&source, target);
      }
      (source, Type::Waiting(_)) if let Some(WaitingValue::Uninferred(target)) = self.waited_value(target) => {
        return self.is_assignable(source, &target);
      }
      (Type::Spread(_) | Type::Waiting(_), _) | (_, Type::Spread(_) | Type::Waiting(_)) => return None,
      (Type::Deferred(source), target) => {
        let source = source.limit.clone()?;
        return self.is_assignable(&source, target);
      }
      (source, Type::Deferred(target)) => {
        let accepted = target.accepted.clone()?;
        return all(accepted.iter().map(|target| self.is_assignable(source, target)));
      }
      (Type::Opaque(source), target) => return self.is_assignable(source, target),
      (source, Type::Opaque(target)) => return self.is_assignable(source, target),
      _ => {}
    }
    if let Type::Union(_) | Type::Enum(_) = source {
      let members = self.expand(source);
      if members.contains(source) {
        return None;
      }
      let results = members.iter().map(|ty| self.is_assignable(ty, target));
      return if relation == Relation::Comparable && !members.is_empty() {
        any(results)
      } else {
        all(results)
      };
    }
    if let Type::Union(_) | Type::Enum(_) = target {
      let members = self.expand(target);
      if members.contains(target) {
        return None;
      }
      let mut result = any(members.iter().map(|ty| self.is_assignable(source, ty)));
      if result != Some(true)
        && let (Type::Object(scope), Type::Union(types)) = (source, target)
        && let Some((_, origin)) = self.inference.union_origins.get(&(types.as_ptr() as usize))
        && ![source, target]
          .iter()
          .any(|ty| self.inference.open.markers.contains(*ty))
      {
        let origins = [
          self.inference.shapes.get(scope).and_then(|shape| shape.origin.clone()),
          Some(origin.clone()),
        ];
        match self.compare_aliases(origins, false) {
          Arguments::Matching => return Some(true),
          Arguments::Excluded | Arguments::Members => {}
          Arguments::Unclear => result = None,
        }
      }
      return match source {
        // The members can also cover the values of an object together.
        Type::Object(scope) if result != Some(true) => any([result, self.has_alternatives(*scope, &members)]),
        _ => result,
      };
    }
    if self.is_literal_without_members(target) {
      return Some(matches!(source, Type::Object(scope) if self.is_empty_object(*scope)));
    }
    // A concrete instance cannot stand in for every subtype of the receiver.
    if matches!(target, Type::This(_)) {
      return Some(false);
    }
    if let Type::This(scope) = source {
      return self.is_assignable(&Type::Object(*scope), target);
    }
    if let Type::Branded(primitive, scope) = target {
      let parts = [&**primitive, &Type::Object(*scope)];
      let result = self.with_target_part(|symbols| all(parts.map(|part| symbols.is_assignable(source, part))));
      return match source {
        // The primitive part alone fits an object with optional members, although the other part can have different ones.
        Type::Branded(_, object) if result == Some(true) => self.has_same_members(*object, *scope),
        _ => result,
      };
    }
    if let Type::Branded(primitive, scope) = source {
      let result = self.is_assignable(primitive, target);
      if result != Some(true) && matches!(target, Type::Function(_)) {
        return self.is_assignable(&Type::Object(*scope), target);
      }
      if result == Some(true) {
        return result;
      }
      let declared = match target {
        Type::Global(_) | Type::Library(_) | Type::Method(..) => Type::Object(self.object_of(target)?),
        Type::NonPrimitive | Type::Object(_) => target.clone(),
        _ => return result,
      };
      if result == Some(false)
        && !primitive.is_nullish()
        && let Type::Object(target) = declared
        && self.has_nothing(*scope)?
        // The intersection is still an object for the permissive string index signature.
        && !self.has_any_string_index(target)?
      {
        return result;
      }
      let target = &declared;
      if let Type::Object(target) = target
        && !self.inference.is_target_part
        && self.is_weak(*target)?
      {
        // The value needs one of the names, wherever it comes from.
        let names = self.all_keys(*target)?.names;
        let has_name = |symbols: &mut Self, name: &Atom| {
          let member = symbols.apparent_member(primitive, name);
          has_own_member(primitive, name) && !matches!(member, Property::Missing)
            || !matches!(symbols.explicit_property(*scope, name), Property::Missing)
        };
        let has_property = !primitive.is_nullish() || !self.has_nothing(*scope)?;
        if has_property && !names.iter().any(|name| has_name(self, name)) {
          return Some(false);
        }
      }
      // The members of a string or a number and the ones of the object can also be enough together.
      let object = match target {
        Type::Object(target) => self.is_assignable_object(*scope, *target, true),
        target => self.is_assignable(&Type::Object(*scope), target),
      };
      if let (Some(true), Type::Object(target)) = (object, target)
        && let Some(keys) = self.all_keys(*target)
      {
        // The arguments of an alias can be enough for the object alone, but not for both types together.
        let is_missing = |symbols: &mut Self, name: &Atom| {
          matches!(symbols.declared_property(*scope, name), Property::Missing)
            && matches!(symbols.apparent_member(primitive, name), Property::Missing)
        };
        let mut names = keys.names.iter();
        if names.any(|name| !self.is_optional(*target, name) && is_missing(self, name)) {
          return Some(false);
        }
        // The members of the primitive value count for the optional properties, too.
        for name in keys
          .names
          .iter()
          .filter(|name| self.is_optional(*target, name))
          .collect::<Vec<_>>()
        {
          let types = [
            self.declared_property(*scope, name),
            self.apparent_member(primitive, name),
          ];
          let types = types.into_iter().filter_map(|property| match property {
            Property::Known(ty) => Some(Some(ty)),
            Property::Missing => None,
            Property::Unknown => Some(None),
          });
          let types: Vec<_> = types.collect();
          if types.is_empty() {
            continue;
          }
          let (ty, expected) = (self.intersection(types)?, self.property(*target, name)?);
          match self.is_assignable(&ty, &expected) {
            Some(true) => {}
            result => return result,
          }
        }
      }
      return object.filter(|is_assignable| *is_assignable || primitive.is_nullish());
    }
    // TypeScript does not keep the alias of an array or a tuple.
    let origins = [source, target].map(|ty| match ty {
      Type::Function(_) => self.inference.other_origins.get(ty).cloned(),
      _ => None,
    });
    if let [Some(from), Some(to)] = origins
      && from.name == to.name
      && ![source, target]
        .iter()
        .any(|ty| self.inference.open.markers.contains(*ty))
    {
      match self.compare_by_variance(&from.name, &from.args, &to.args, false) {
        Relationship::Known(is_related) => return Some(is_related),
        Relationship::Members | Relationship::Unknown => {}
      }
    }
    if let Some(library) = self.collection_type(source) {
      return self.is_assignable(&Type::Library(library), target);
    }
    if let Some(library) = self.collection_type(target) {
      return self.is_assignable(source, &Type::Library(library));
    }
    if let Type::Template(template) = target
      && is_any_case(template)
      && !matches!(source.base(), Type::String)
    {
      // Other types stay the same after a change of the case.
      return Some(match source {
        Type::Object(scope) => self.is_intersection(*scope),
        Type::BigInt | Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Method(..) | Type::Number => {
          false
        }
        _ => true,
      });
    }
    if relation == Relation::Comparable
      && let Some(result) = self.is_comparable_primitive(source, target)
    {
      return Some(result);
    }
    match (source, target) {
      (Type::Literal(a, x), Type::Literal(b, y)) => {
        let is_void = *a == Literal::Undefined && *b == Literal::Void;
        Some(match (x.owner(), y.owner()) {
          (None, Some(_)) if relation.is_subtype() => false,
          // The number of such a member is not known, so any number can be it.
          (None, Some(_)) if matches!(b, Literal::Computed(_)) => a.is_number(),
          _ if a != b => is_void,
          (_, None) => true,
          (None, Some(_)) => a.is_number(),
          (Some(x), Some(y)) => self.is_same_enum(x, y),
        })
      }
      (Type::Literal(value, _), Type::BigInt | Type::Number | Type::String) => Some(
        source.base().is_same(target) || {
          let is_string = value.is_string() && *target == Type::String;
          is_string || value.is_number() && *target == Type::Number
        },
      ),
      (Type::Template(_), Type::String) => Some(true),
      (Type::Literal(Literal::String(text), _), Type::Template(target)) => {
        is_part_of(&(vec![text.clone()], vec![]), target)
      }
      (Type::Literal(..), Type::Template(_)) => Some(false),
      (Type::Template(source), Type::Template(target)) => is_part_of(source, target),
      // Any number is assignable to the member of an enum.
      (Type::Number, Type::Literal(value, origin)) if value.is_number() => {
        Some(origin.owner().is_some() && !relation.is_subtype())
      }
      (Type::Unique(_), Type::Symbol) => Some(true),
      (Type::Literal(value, _), Type::Object(_)) if value.is_nullish() => Some(false),
      (
        Type::BigInt
        | Type::Function(_)
        | Type::Literal(..)
        | Type::NonPrimitive
        | Type::Number
        | Type::String
        | Type::Symbol
        | Type::Template(_)
        | Type::Unique(_),
        Type::Object(scope),
      ) => self.has_members(source, *scope),
      (
        Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Method(..) | Type::Object(_),
        Type::Function(function),
      ) => {
        let signatures = self.signatures_of(source, SignatureKind::Call)?;
        self.has_each_signature(&signatures, &[*function])
      }
      (Type::Object(source), Type::Object(target)) => {
        let comparison = self.object_comparison(*source, *target);
        self.compared(comparison, |symbols| {
          symbols.is_assignable_object(*source, *target, false)
        })
      }
      (Type::Object(scope), Type::NonPrimitive)
        if relation == Relation::StrictSubtype && self.is_anonymous_empty_object(*scope) =>
      {
        Some(false)
      }
      (
        Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Method(..) | Type::Object(_),
        Type::NonPrimitive,
      ) => Some(true),
      (Type::Library(source), Type::Library(target)) if source.name == target.name => {
        let result = self.has_arguments(source, target);
        let void = Type::fixed(Literal::Void);
        if result == Some(false) && target.args.iter().flatten().any(|arg| arg.has(&void)) {
          // TypeScript also looks at the members then.
          let (source, target) = (self.library_object(source)?, self.library_object(target)?);
          return self.is_assignable(&Type::Object(source), &Type::Object(target));
        }
        result
      }
      (Type::Literal(value, _), Type::Global(_) | Type::Library(_) | Type::Method(..)) if value.is_nullish() => {
        Some(false)
      }
      (Type::Library(source), Type::Library(target))
        if source.name == "Function"
          && matches!(target.name.as_str(), "CallableFunction" | "NewableFunction")
          && !self.inference.augmentations.contains_key(&target.name) =>
      {
        Some(true)
      }
      // TypeScript has a rule for this one.
      (_, Type::Library(library)) if library.name == "Function" && self.is_function(source)? => Some(true),
      (Type::NonPrimitive, Type::Function(_)) => Some(false),
      (
        Type::BigInt
        | Type::Function(_)
        | Type::Global(_)
        | Type::Library(_)
        | Type::Literal(..)
        | Type::Method(..)
        | Type::NonPrimitive
        | Type::Number
        | Type::Object(_)
        | Type::String
        | Type::Symbol
        | Type::Template(_)
        | Type::Unique(_),
        Type::Global(_) | Type::Library(_) | Type::Method(..),
      )
      | (Type::Global(_) | Type::Library(_) | Type::Method(..), Type::Object(_)) => {
        let target = Type::Object(self.object_of(target)?);
        let source = match source {
          Type::NonPrimitive => Type::NonPrimitive,
          source => Type::Object(self.object_of(source)?),
        };
        self.is_assignable(&source, &target)
      }
      (_, Type::Object(scope)) if self.is_empty_object(*scope) => Some(true),
      (Type::NonPrimitive, _) | (_, Type::NonPrimitive) if source.is_disjoint(target) => Some(false),
      (Type::Other, Type::Other) => None,
      (Type::Other, Type::BigInt | Type::Literal(..) | Type::Number | Type::String | Type::Template(_)) => None,
      (_, Type::Other) => match source {
        Type::Literal(value, _) if value.name().is_some() => Some(false),
        _ => None,
      },
      (
        Type::BigInt
        | Type::Function(_)
        | Type::Global(_)
        | Type::Library(_)
        | Type::Literal(..)
        | Type::Method(..)
        | Type::Number
        | Type::Object(_)
        | Type::String
        | Type::Symbol
        | Type::Template(_)
        | Type::Unique(_),
        Type::BigInt
        | Type::Literal(..)
        | Type::Number
        | Type::String
        | Type::Symbol
        | Type::Template(_)
        | Type::Unique(_),
      )
      | (
        Type::BigInt
        | Type::Literal(..)
        | Type::Number
        | Type::String
        | Type::Symbol
        | Type::Template(_)
        | Type::Unique(_),
        Type::Function(_),
      ) => Some(false),
      _ => None,
    }
  }

  /// Whether two primitive types can have the same value. TypeScript compares these in both directions.
  fn is_comparable_primitive(&self, source: &Type, target: &Type) -> Option<bool> {
    let is_wider = |wide: &Type, narrow: &Type| match (wide, narrow) {
      (Type::String, narrow) => narrow.base() == Type::String,
      (Type::Number, Type::Literal(value, _)) => value.is_number(),
      (Type::BigInt, Type::Literal(value, _)) => matches!(value, Literal::BigInt(_)),
      (Type::Symbol, Type::Unique(_)) => true,
      (Type::Template(template), Type::Literal(Literal::String(text), _)) => {
        is_part_of(&(vec![text.clone()], vec![]), template) != Some(false)
      }
      _ => false,
    };
    (is_wider(source, target) || is_wider(target, source)).then_some(true)
  }

  /// Whether an object is the literal `{}`. In TypeScript, only empty objects are subtypes of it.
  fn is_literal_without_members(&self, ty: &Type) -> bool {
    let Type::Object(scope) = ty else { return false };
    let is_literal = |scope| {
      let shape = self.inference.shapes.get(scope);
      shape.is_some_and(|shape| shape.is_literal)
    };
    self.inference.relation.is_subtype() && self.is_empty_object(*scope) && is_literal(scope)
  }

  /// `{}` as a type or an object literal, but not an interface or a class, which has a name.
  pub(super) fn is_anonymous_empty_object(&self, scope: usize) -> bool {
    self.is_empty_object(scope)
      && self
        .inference
        .shapes
        .get(&scope)
        .is_some_and(|shape| !shape.is_interface && !shape.is_instance)
  }

  /// Compares a value with the parts of an intersection.
  pub(super) fn with_target_part<T>(&mut self, compare: impl FnOnce(&mut Self) -> T) -> T {
    let parent = std::mem::replace(&mut self.inference.is_target_part, true);
    let result = compare(self);
    self.inference.is_target_part = parent;
    result
  }

  /// The key for the result of a comparison, which can be another one for a part of an intersection.
  pub(super) fn object_comparison(&self, source: usize, target: usize) -> Comparison {
    let is_part = self.inference.is_target_part;
    Comparison::Objects(source, if is_part { usize::MAX - target } else { target })
  }

  /// Whether a program can call a value, also with `new`.
  fn is_function(&mut self, ty: &Type) -> Option<bool> {
    if matches!(ty.plain(), Type::Object(scope) if self.inference.instances.contains_key(scope)) {
      return Some(true);
    }
    let kinds = [SignatureKind::Call, SignatureKind::Construct];
    any(kinds.map(|kind| Some(!self.signatures_of(ty, kind)?.is_empty())))
  }

  /// Whether the members of an object that another one also has are assignable to the ones there.
  fn has_same_members(&mut self, source: usize, target: usize) -> Option<bool> {
    if !self.lists_of(target).is_empty() {
      // The elements are the ones that something else has compared.
      return Some(true);
    }
    let mut results = vec![];
    for name in self.all_keys(target)?.names {
      results.push(match self.find_property(source, &name) {
        Property::Known(ty) => self
          .property(target, &name)
          .and_then(|expected| self.is_assignable(&ty, &expected)),
        Property::Missing => Some(true),
        Property::Unknown => None,
      });
    }
    all(results)
  }

  /// Compares a value that is no object with an object type by the members that all values of its kind have.
  fn has_members(&mut self, source: &Type, target: usize) -> Option<bool> {
    let is_compared = self.inference.relation != Relation::Comparable || source.is_unit();
    if *source != Type::NonPrimitive && is_compared && !self.inference.is_target_part && self.is_weak(target)? {
      // The value needs one of the names.
      let mut names = vec![];
      for part in self.parts(target) {
        let keys = self.all_keys(part)?;
        names.extend(keys.names.into_iter().chain(keys.hidden));
      }
      let is_common =
        |name: &Atom| has_own_member(source, name) && !matches!(self.apparent_member(source, name), Property::Missing);
      if !names.iter().any(is_common) {
        return Some(false);
      }
    }
    if self.is_intersection(target) {
      let parts = self.parts(target);
      let is_nonprimitive = self.inference.shapes.get(&target)?.is_nonprimitive;
      if is_nonprimitive && !matches!(source, Type::Function(_) | Type::NonPrimitive) {
        return Some(false);
      }
      return self.with_target_part(|symbols| {
        let results = parts.into_iter().map(|part| symbols.has_members(source, part));
        all(results.collect::<Vec<_>>())
      });
    }
    if self.is_empty_object(target) {
      return Some(true);
    }
    let shape = self.inference.shapes.get(&target)?;
    if shape.is_list() {
      return Some(false);
    }
    let keys = self.all_keys(target)?;
    if !keys.lists.is_empty() || keys.has_private_names {
      return Some(false);
    }
    let is_subtype = self.inference.relation.is_subtype();
    if *source == Type::NonPrimitive && !is_subtype && self.inference.shapes.get(&target)?.is_partial {
      return Some(true);
    }
    let mut results = vec![];
    for (name, is_hidden) in keys
      .names
      .iter()
      .map(|name| (name, false))
      .chain(keys.hidden.iter().map(|name| (name, true)))
    {
      results.push(match self.apparent_member(source, name) {
        Property::Missing => Some(!is_subtype && self.is_optional(target, name)),
        _ if is_hidden => Some(false),
        Property::Known(ty) => {
          let expected = self.property(target, name);
          expected.and_then(|expected| self.is_assignable(&ty, &expected))
        }
        Property::Unknown => None,
      });
    }
    results.push(self.has_signatures(source, target));
    results.push(self.has_indexes(source, &keys.indexes, false));
    all(results)
  }

  /// `is_part` tells that the source is a part of an intersection, whose other parts can have more members.
  pub(super) fn is_assignable_object(&mut self, source: usize, target: usize, is_part: bool) -> Option<bool> {
    let (source, target) = (self.without_additions(source), self.without_additions(target));
    if source == target {
      return (!self.inference.unclear.contains(&Type::Object(source))).then_some(true);
    }
    if !self.inference.instances.contains_key(&source)
      && let Some(library) = self.inference.library_objects.get(&target).cloned()
    {
      // An interface or a class can only extend a type that it is assignable to.
      let scopes = self.lineage(source);
      let mut bases = scopes
        .iter()
        .filter_map(|scope| self.inference.library_objects.get(scope));
      if let Some(base) = bases.find(|base| base.name == library.name).cloned()
        && self.has_arguments(&base, &library) == Some(true)
      {
        return Some(true);
      }
    }
    if self.lacks_common_property(source, target)? {
      return Some(false);
    }
    // TypeScript compares the arguments of the same declaration first, and does not always look at the members.
    let mut is_unclear = false;
    if let (Some((name, from)), Some((other, to))) = (
      self.inference.generic_objects.get(&source).cloned(),
      self.inference.generic_objects.get(&target).cloned(),
    ) && name == other
      && !self.is_marked(source, target)
    {
      match self.compare_by_variance(&name, &from, &to, is_part) {
        Relationship::Known(is_related) => return Some(is_related),
        Relationship::Members => {}
        Relationship::Unknown if self.has_same_arguments(&from, &to) => return Some(true),
        Relationship::Unknown => is_unclear = true,
      }
    }
    if !self.inference.relation.is_subtype()
      && self.inference.shapes.get(&target)?.is_partial
      && self.has_nothing(source)?
    {
      return Some(true);
    }
    match self.compare_arguments(source, target, is_part) {
      Arguments::Excluded => Some(false),
      Arguments::Matching => Some(true),
      Arguments::Members if !is_unclear => self.has_type_of_object(source, target, &BTreeSet::new(), is_part),
      // The arguments could exclude each other.
      Arguments::Members => {
        let result = self.has_type_of_object(source, target, &BTreeSet::new(), is_part);
        result.filter(|is_assignable| !is_assignable)
      }
      Arguments::Unclear => {
        let result = self.has_type_of_object(source, target, &BTreeSet::new(), is_part);
        result.filter(|is_assignable| *is_assignable && !is_unclear)
      }
    }
  }

  /// Whether one of the objects stands for its declaration while TypeScript finds out how to compare its arguments.
  fn is_marked(&self, source: usize, target: usize) -> bool {
    let markers = &self.inference.open.markers;
    !markers.is_empty()
      && [source, target]
        .iter()
        .any(|scope| markers.contains(&Type::Object(*scope)))
  }

  /// Compares two type arguments. `is_part` tells that their types are parts of an intersection, and so are the arguments.
  pub(super) fn is_assignable_argument(&mut self, source: &Type, target: &Type, is_part: bool) -> Option<bool> {
    match (source, target) {
      (Type::Object(source), Type::Object(target)) if is_part => self.is_assignable_object(*source, *target, true),
      _ => self.is_assignable(source, target),
    }
  }

  /// Whether two objects of the same generic interface or class have the same arguments. Then nothing else can differ.
  fn has_same_arguments(&mut self, from: &[Option<Type>], to: &[Option<Type>]) -> bool {
    from.len() == to.len()
      && from.iter().zip(to).all(|pair| match pair {
        (Some(source), Some(target)) => {
          source.is_same(target)
            || self.is_assignable(source, target) == Some(true) && self.is_assignable(target, source) == Some(true)
        }
        _ => false,
      })
  }

  /// An interface or a class without members of its own is the same as its only base.
  fn without_additions(&mut self, mut scope: usize) -> usize {
    for _ in 0..MAX_TYPES {
      let Some(shape) = self.inference.shapes.get(&scope) else {
        break;
      };
      let is_empty = (shape.is_interface || shape.is_instance)
        && !shape.is_open
        && !shape.has_private_names
        && shape.bases.len() == 1
        && shape.calls.is_empty()
        && shape.computed.is_empty()
        && shape.constructs.is_empty()
        && shape.indexes.is_empty()
        && shape.names.is_empty();
      match is_empty.then(|| self.base(scope, 0)).flatten() {
        Some(base) => scope = base,
        None => break,
      }
    }
    scope
  }

  /// Compares the arguments of two types that belong to the same generic alias. TypeScript does this before it looks at the
  /// members, so it accepts `Record<number, 1>` for `Record<2, 1>`.
  /// `is_part` tells that the source is a part of an intersection, and so are its arguments.
  fn compare_arguments(&mut self, source: usize, target: usize, is_part: bool) -> Arguments {
    if self.is_marked(source, target) {
      return Arguments::Members;
    }
    let origins = [source, target].map(|scope| self.inference.shapes.get(&scope)?.origin.clone());
    self.compare_aliases(origins, is_part)
  }

  /// The same for types that depend on type parameters. The result is none if the arguments do not decide.
  #[allow(clippy::option_option)]
  pub(super) fn compare_open_aliases(&mut self, origins: [Option<Rc<AliasOrigin>>; 2]) -> Option<Option<bool>> {
    if origins.iter().any(Option::is_none) {
      return None;
    }
    match self.compare_aliases(origins, false) {
      Arguments::Excluded => Some(Some(false)),
      Arguments::Matching => Some(Some(true)),
      Arguments::Members | Arguments::Unclear => None,
    }
  }

  fn compare_aliases(&mut self, mut origins: [Option<Rc<AliasOrigin>>; 2], is_part: bool) -> Arguments {
    let mut first = None;
    while let [Some(source), Some(target)] = &origins
      && source.name == target.name
      && source.args.len() == target.args.len()
    {
      let result = self.compare_origins(source, target, is_part);
      if matches!(result, Arguments::Excluded | Arguments::Matching) {
        return result;
      }
      first.get_or_insert(result);
      // An alias of another alias has the rules of that one.
      origins = [source.inner.clone(), target.inner.clone()];
    }
    first.unwrap_or(Arguments::Members)
  }

  fn compare_origins(&mut self, from: &AliasOrigin, to: &AliasOrigin, is_part: bool) -> Arguments {
    let (name, source, target) = (&from.name, &from.args, &to.args);
    if name.1 != Default::default() {
      match self.compare_by_variance(name, source, target, is_part) {
        Relationship::Known(true) => return Arguments::Matching,
        Relationship::Known(false) => return Arguments::Excluded,
        Relationship::Members => return Arguments::Members,
        Relationship::Unknown => {}
      }
    }
    let is_quirky = source.iter().chain(target).flatten().any(|ty| {
      let mut shapes = ty.members().iter().filter_map(|ty| match ty {
        Type::Object(scope) => self.inference.shapes.get(scope),
        _ => None,
      });
      shapes.any(|shape| shape.origin.is_some())
    });
    let mut results = vec![];
    for (source, target) in source.iter().zip(target) {
      let (Some(source), Some(target)) = (source, target) else {
        results.push([None; 2]);
        continue;
      };
      let mut compare = |source: &Type, target: &Type| self.is_assignable_argument(source, target, is_part);
      results.push([compare(source, target), compare(target, source)]);
    }
    let is_global = name.1 == Default::default();
    let result = match (name.0.as_str(), results.as_slice()) {
      ("Record", [[_, keys], [values, _]]) if is_global => all([*keys, *values]),
      ("Pick", [[object, _], [_, keys]]) if is_global => all([*object, *keys]),
      ("Omit", [[object, _], keys]) if is_global => all([*object, keys[0], keys[1]]),
      // Without the question marks, only the same argument tells something. TypeScript also counts an empty object as the
      // same type as one of `Partial`.
      ("Required", _) if is_global => match (source.as_slice(), target.as_slice()) {
        ([Some(Type::Object(source))], [Some(Type::Object(target))])
          if self.inference.shapes.get(target).is_some_and(|shape| shape.is_partial) =>
        {
          self.has_nothing(*source)
        }
        _ => Some(false),
      },
      (_, [[object, _]]) if is_global || from.is_copy => *object,
      _ => {
        // TypeScript compares the arguments in the direction that the declaration needs, if it finds one.
        let is_related = |[forward, backward]: &[Option<bool>; 2]| *forward != Some(false) || *backward != Some(false);
        let is_enough = (is_quirky || !from.is_plain) && results.iter().all(is_related);
        let is_known = results.iter().flatten().all(Option::is_some);
        return if is_enough || !is_known {
          Arguments::Unclear
        } else {
          Arguments::Members
        };
      }
    };
    match result {
      Some(true) => Arguments::Matching,
      Some(false) => Arguments::Members,
      None => Arguments::Unclear,
    }
  }

  /// Whether a type has properties, but all of them can be missing. TypeScript wants a common one then.
  pub(super) fn is_weak(&mut self, scope: usize) -> Option<bool> {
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
      let has_other = !keys.lists.is_empty() || !keys.indexes.is_empty() || keys.has_private_names;
      let mut names = keys.names.iter().chain(&keys.hidden).peekable();
      if has_other || names.peek().is_none() || names.any(|name| !self.is_optional(part, name)) {
        return Some(false);
      }
    }
    Some(true)
  }

  /// Whether the target needs a property that the source has, too, but there is none.
  fn lacks_common_property(&mut self, source: usize, target: usize) -> Option<bool> {
    let is_object = matches!(self.inference.library_objects.get(&source), Some(library) if library.name == "Object");
    let is_list = self.inference.shapes.get(&target)?.is_list();
    let is_comparable = self.inference.relation == Relation::Comparable;
    if is_object || is_list || is_comparable || self.inference.is_target_part || !self.is_weak(target)? {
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
      has_property |=
        shape.is_list() || !shape.names.is_empty() || shape.has_private_names || self.inference.is_callable(scope);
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
  fn has_type_of_object(
    &mut self,
    source: usize,
    target: usize,
    compared: &BTreeSet<Atom>,
    is_part: bool,
  ) -> Option<bool> {
    if self.is_intersection(target) {
      let parts = self.parts(target);
      let mut results = self.with_target_part(|symbols| {
        let results = parts
          .iter()
          .map(|part| symbols.has_type_of_object(source, *part, compared, is_part));
        results.collect::<Vec<_>>()
      });
      let is_whole = !is_part && !self.inference.is_target_part;
      if is_whole && results.iter().all(|result| *result != Some(false)) {
        // TypeScript also looks at the properties of all parts together.
        for name in self.all_keys(target)?.names {
          if !compared.contains(&name) {
            results.push(self.has_type_of_property(source, target, &name));
          }
        }
      }
      return all(results);
    }
    if self.is_intersection(source) && compared.is_empty() {
      let parts = self.parts(source);
      let results = parts.iter().map(|part| self.is_assignable_object(*part, target, true));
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
    let mut results = vec![self.has_properties(source, target, compared, is_part)];
    if results[0] != Some(false) {
      results.push(self.has_signatures(&Type::Object(source), target));
    }
    all(results)
  }

  fn has_type_of_list(&mut self, source: usize, target: usize, compared: &BTreeSet<Atom>) -> Option<bool> {
    let lists = self.lists_of(source);
    if lists.is_empty() {
      let has_member = |symbols: &mut Self, name: &str| {
        let member = symbols.explicit_property(source, &name.into());
        !matches!(member, Property::Missing)
      };
      if has_member(self, "concat") && has_member(self, "flatMap") {
        // This can have all members of an array.
        return None;
      }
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
      let target = self.element(&target)?;
      if matches!(target, Type::Any | Type::Unknown) {
        return Some(true);
      }
      let source = self.element(&source)?;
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
  fn has_properties(&mut self, source: usize, target: usize, compared: &BTreeSet<Atom>, is_part: bool) -> Option<bool> {
    let keys = self.all_keys(target)?;
    let mut results = vec![];
    if keys.has_private_names {
      results.push(self.has_private_names_of(source, target));
    }
    for list in keys.lists {
      results.push(self.has_type_of_object(source, list, compared, is_part));
    }
    // The order matters to a type that contains itself with other type arguments. A property before that one can decide.
    for name in keys.order.as_ref().unwrap_or(&keys.names).iter().chain(&keys.hidden) {
      if compared.contains(name) {
        continue;
      }
      let result = self.has_type_of_property(source, target, name);
      if result == Some(false) {
        return result;
      }
      results.push(result);
    }
    results.push(self.has_indexes(&Type::Object(source), &keys.indexes, is_part));
    if self.inference.shapes.get(&target)?.is_literal {
      results.push(self.has_other_properties(source, target).map(|has_others| !has_others));
    }
    all(results)
  }

  /// Whether an object has a value that the type of an object literal does not tell.
  fn has_other_properties(&mut self, source: usize, target: usize) -> Option<bool> {
    let names = self.all_keys(source)?.names;
    let mut results = vec![];
    for name in names {
      if matches!(self.explicit_property(target, &name), Property::Missing) {
        let ty = self.property(source, &name);
        results.push(ty.map(|ty| !ty.is_same(&Type::fixed(Literal::Undefined))));
      }
    }
    any(results)
  }

  /// Whether an object also has the optional properties of a target that one of its parts satisfies. A required one can only
  /// be missing if the arguments of an alias were enough.
  fn has_optional_properties(&mut self, source: usize, target: usize) -> Option<bool> {
    let keys = self.all_keys(target)?;
    let results = keys.names.iter().map(|name| {
      if self.is_optional(target, name) {
        self.has_type_of_property(source, target, name)
      } else {
        Some(!matches!(self.declared_property(source, name), Property::Missing))
      }
    });
    all(results)
  }

  fn has_type_of_property(&mut self, source: usize, target: usize, name: &Atom) -> Option<bool> {
    let is_required = !self.is_optional(target, name);
    if super::library::is_recent(name) && !self.lists_of(source).is_empty() {
      return None;
    }
    let relation = self.inference.relation;
    match self.declared_property(source, name) {
      Property::Missing if relation.is_subtype() => Some(!is_required && self.is_complete(source)),
      Property::Missing => Some(!is_required),
      _ if is_required && relation != Relation::Comparable && self.is_optional(source, name) => Some(false),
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

  /// Whether an object surely has no other properties than the ones in its type.
  fn is_complete(&self, scope: usize) -> bool {
    let shape = self.inference.shapes.get(&scope);
    shape.is_some_and(|shape| match shape.kind {
      // Only the literal `[]` counts.
      Kind::Array => shape.is_literal && matches!(&shape.element, Some(Some(ty)) if ty.is_never()),
      Kind::Tuple => true,
      _ => shape.is_literal,
    })
  }

  /// Whether the type of an object has no members at all.
  fn has_nothing(&mut self, scope: usize) -> Option<bool> {
    if self.inference.is_callable(scope) || !self.lists_of(scope).is_empty() {
      return Some(false);
    }
    let keys = self.all_keys(scope)?;
    let has_names = !keys.names.is_empty() || !keys.hidden.is_empty() || keys.has_private_names;
    Some(!has_names && keys.indexes.is_empty())
  }

  /// Whether an object belongs to the classes of the target that have names such as `#a`.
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
      let Some(own) = own.map(|(own, _)| *own) else {
        results.push(self.all_keys(source).map(|_| false));
        continue;
      };
      if own == scope {
        results.push(Some(true));
        continue;
      }
      // The arguments of a generic class can also change the types.
      let names: Vec<_> = shape.privates.keys().cloned().collect();
      for name in names {
        let types = [own, scope].map(|scope| self.private_property(scope, &name));
        results.push(match types {
          [Some(ty), Some(expected)] => self.is_assignable(&ty, &expected),
          _ => None,
        });
      }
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

  /// Whether several objects declare a private member with the same name, so that no object can be all of them.
  pub(super) fn has_private_conflict(&mut self, objects: &[usize], name: &Atom) -> bool {
    let mut declarations = BTreeSet::new();
    let mut is_private = false;
    for object in objects {
      let Some(site) = self.site(*object, name) else { continue };
      let shape = self.inference.shapes.get(&site.scope);
      // The properties of a mapped type have no declaration.
      if shape.is_some_and(|shape| shape.mapped.is_none()) {
        is_private |= site.visibility == Some(Visibility::Private);
        declarations.insert(site.class.unwrap_or(site.scope));
      }
    }
    is_private && declarations.len() > 1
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
      Property::Missing => self.inherited_object_property(name),
      property => property,
    }
  }

  /// A property inherited from Object in both indexed access and structural comparisons.
  pub(super) fn inherited_object_property(&mut self, name: &Atom) -> Property {
    if is_object_member(name) {
      return Property::Known(self.object_member(name));
    }
    if !self.inference.augmentations.contains_key(&Atom::from("Object")) {
      return Property::Missing;
    }
    let Some(object) = self
      .library_interface("Object", &[])
      .and_then(|library| self.library_object(&library))
    else {
      return Property::Unknown;
    };
    self.explicit_property(object, name)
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
      let mut values = self.expand(&ty);
      if values.is_empty() {
        values.push(Type::never());
      }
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
      .map(|target| self.has_type_of_object(source, target, &compared, false));
    all(results.collect::<Vec<_>>())
  }
}
