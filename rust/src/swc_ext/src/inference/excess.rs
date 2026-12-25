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
//! TypeScript does not accept an object literal for a type that does not know one of its properties, e.g. `{ a: 1, b: 2 }` for
//! `{ a: number }`. This is an error in most places, but it also decides which overload a call uses.

use swc_atoms::Atom;

use super::declarations::{Property, Relation};
use super::lists::ElementKind;
use super::relations::any;
use super::types::{Literal, Type, is_symbol_name, name_type};
use crate::symbols::Symbols;

impl<'a> Symbols<'a> {
  /// Whether an object literal in a value has a property that the type of its place does not know. Otherwise, the types fit.
  pub(super) fn has_excess(&mut self, source: &Type, target: &Type, relation: Relation) -> Option<bool> {
    let members: Vec<_> = source.members().to_vec();
    let results = members
      .iter()
      .map(|ty| self.nested(|symbols| symbols.has_nested_excess(ty, target, relation)));
    any(results.collect::<Vec<_>>())
  }

  fn has_nested_excess(&mut self, source: &Type, target: &Type, relation: Relation) -> Option<bool> {
    let Type::Object(scope) = source else {
      return Some(false);
    };
    // Next to `null` and `undefined`, a single type counts as if it were alone.
    let void = Type::fixed(Literal::Void);
    let mut others = target
      .members()
      .iter()
      .filter(|ty| !ty.is_nullish() || ty.is_same(&void));
    let target = match (others.next(), others.next()) {
      (Some(target), None) => target,
      _ => target,
    };
    let shape = self.inference.shapes.get(scope)?;
    // Every object is an `object`, without a look at its properties.
    if !shape.is_literal || target.is_any() || matches!(target.plain(), Type::NonPrimitive | Type::Unknown) {
      return Some(false);
    }
    if shape.is_list() {
      let mut results = vec![];
      let elements = self.list_elements(*scope)?;
      let is_known_length = elements.iter().all(|element| element.kind != ElementKind::Rest);
      let length = is_known_length.then_some(elements.len());
      for (index, element) in elements.into_iter().enumerate() {
        let Some(ty) = element.ty else { continue };
        if !ty.members().iter().any(|ty| self.is_fresh(ty)) {
          continue;
        }
        let expected = self.expected_of_list(target, index, length);
        let expected = expected.or_else(|| self.expected_element(target, Some(index)))?;
        results.push(self.has_excess(&ty, &expected, relation));
      }
      return any(results);
    }
    let names: Vec<Atom> = shape
      .names
      .keys()
      .filter(|name| !shape.spread.contains(*name))
      .cloned()
      .collect();
    let is_open = shape.is_open;
    let is_empty = |ty: &Type| match ty.plain() {
      Type::NonPrimitive => true,
      Type::Object(scope) => self.is_empty_object(*scope),
      _ => false,
    };
    if !relation.is_subtype() && target.members().iter().any(is_empty) {
      return Some(false);
    }
    let is_target = |ty: &Type| {
      matches!(
        ty.plain(),
        Type::Function(_)
          | Type::Global(_)
          | Type::Library(_)
          | Type::Method(..)
          | Type::NonPrimitive
          | Type::Object(_)
      )
    };
    let targets: Vec<_> = target.members().iter().filter(|ty| is_target(ty)).cloned().collect();
    if targets.is_empty() {
      return Some(false);
    }
    if !relation.is_subtype() && targets.iter().any(|ty| self.is_library_object(ty)) {
      return Some(false);
    }
    let targets = if target.members().len() > 1 {
      self.discriminated(*scope, targets, relation)?
    } else {
      targets
    };
    let mut results = vec![(!is_open).then_some(false)];
    for name in names {
      let is_known = any(
        targets
          .iter()
          .map(|ty| self.knows_property(ty, &name))
          .collect::<Vec<_>>(),
      );
      if is_known != Some(true) {
        results.push(is_known.map(|_| true));
        continue;
      }
      let ty = self.property(*scope, &name);
      // Several alternatives together accept a property. The ones without it accept `undefined`.
      let types: Vec<_> = targets.iter().map(|ty| self.accepted_value(ty, &name)).collect();
      let (Some(ty), Some(expected)) = (ty, Type::union(types)) else {
        results.push(None);
        continue;
      };
      if targets.len() > 1 || target.members().len() > 1 {
        // They do not accept all values of the property.
        results.push(self.is_related(relation, &ty, &expected).map(|is_related| !is_related));
      }
      if ty.members().iter().any(|ty| self.is_fresh(ty)) {
        results.push(self.has_excess(&ty, &expected, relation));
      }
    }
    any(results)
  }

  /// Whether a type is the one of an object literal or an array literal that no variable has.
  fn is_fresh(&self, ty: &Type) -> bool {
    match ty {
      Type::Object(scope) => self.inference.shapes.get(scope).is_some_and(|shape| shape.is_literal),
      _ => false,
    }
  }

  fn is_library_object(&self, ty: &Type) -> bool {
    matches!(ty.plain(), Type::Library(library) if library.name == "Object")
  }

  /// The type that one of several alternatives has for a property.
  fn accepted_value(&mut self, ty: &Type, name: &Atom) -> Option<Type> {
    let undefined = Type::fixed(Literal::Undefined);
    let scope = match ty.plain() {
      Type::NonPrimitive | Type::Function(_) => return Some(undefined),
      ty => self.object_of(ty)?,
    };
    match self.explicit_property(scope, name) {
      Property::Known(ty) => Some(ty),
      Property::Missing => match self.index_type(scope, &name_type(name)) {
        Property::Known(ty) => Some(ty),
        Property::Missing => Some(undefined),
        Property::Unknown => None,
      },
      Property::Unknown => None,
    }
  }

  /// Whether a type declares a property or has an index signature for a name. The members of all objects do not count.
  fn knows_property(&mut self, ty: &Type, name: &Atom) -> Option<bool> {
    let scope = match ty.plain() {
      Type::NonPrimitive | Type::Function(_) => return Some(false),
      ty => self.object_of(ty)?,
    };
    // An index signature for strings also accepts symbols here.
    if is_symbol_name(name) && self.indexes(scope)?.strings.is_some() {
      return Some(true);
    }
    match self.explicit_property(scope, name) {
      Property::Known(_) => Some(true),
      Property::Missing => match self.index_type(scope, &name_type(name)) {
        Property::Known(_) => Some(true),
        Property::Missing => Some(false),
        Property::Unknown => None,
      },
      // Its type does not matter.
      Property::Unknown => {
        let keys = self.all_keys(scope)?;
        (keys.names.contains(name) || !keys.indexes.is_empty()).then_some(true)
      }
    }
  }

  /// The members of a union that a property with a literal type allows for an object.
  fn discriminated(&mut self, source: usize, types: Vec<Type>, relation: Relation) -> Option<Vec<Type>> {
    let names: Vec<Atom> = self.inference.shapes.get(&source)?.names.keys().cloned().collect();
    let target = Type::from_members(types.clone());
    let mut is_included = vec![true; types.len()];
    for name in names {
      if !self.is_discriminant(&target, &name)? {
        continue;
      }
      let ty = self.property(source, &name)?;
      let mut results = vec![];
      for (index, target) in types.iter().enumerate() {
        let scope = match target.plain() {
          Type::Object(_) | Type::Library(_) => self.object_of(target)?,
          _ => {
            results.push(None);
            continue;
          }
        };
        let accepts = match self.find_property(scope, &name) {
          Property::Known(expected) => {
            let mut accepts = false;
            for ty in ty.members() {
              accepts |= self.is_related(relation, ty, &expected)?;
            }
            Some(accepts)
          }
          Property::Missing => None,
          Property::Unknown => return None,
        };
        results.push(accepts.filter(|_| is_included[index]));
      }
      if results.contains(&Some(true)) {
        for (is_included, accepts) in is_included.iter_mut().zip(results) {
          *is_included &= accepts != Some(false);
        }
      }
    }
    if !is_included.contains(&true) {
      return Some(types);
    }
    let types = types.into_iter().zip(is_included);
    Some(
      types
        .filter(|(_, is_included)| *is_included)
        .map(|(ty, _)| ty)
        .collect(),
    )
  }

  /// Whether an object type accepts a value without any property.
  pub(super) fn has_only_optional_members(&mut self, scope: usize) -> Option<bool> {
    Some(self.is_empty_object(scope) || self.is_weak(scope)?)
  }
}
