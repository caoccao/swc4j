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

//! What a condition tells about a type, as TypeScript decides it: the result of `typeof`, a comparison with a value, the
//! type of a guard, and the presence of a property.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_ecma_ast::{Id, TsType};

use super::declarations::{Base, Field, Kind, Property, Relation, Shape, TypeName};
use super::relations::{all, any};
use super::signatures::SignatureKind;
use super::substitution::WaitingValue;
use super::types::{Literal, Type, UniqueSymbol, name_type};
use crate::symbols::Symbols;

/// The names that `typeof` can return.
pub(super) const TYPE_NAMES: [&str; 8] = [
  "string",
  "number",
  "bigint",
  "boolean",
  "symbol",
  "undefined",
  "object",
  "function",
];
const FUNCTION: usize = 7;
const OBJECT: usize = 6;
const SYMBOL: usize = 4;
const UNDEFINED: usize = 5;

/// What can be true about the values of a type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Facts(u32);

impl Facts {
  pub const FALSY: Self = Self(1 << 16);
  pub const TRUTHY: Self = Self(1 << 17);
  pub const NULL: Self = Self(1 << 18);
  pub const NOT_NULL: Self = Self(1 << 19);
  pub const NULLISH: Self = Self(1 << 20);
  pub const NOT_NULLISH: Self = Self(1 << 21);
  const ALL: Self = Self((1 << 22) - 1);
  /// `typeof` can return none of the known names, which only a host object would do.
  const OTHER: Self = Self(1 << 22);
  const NOT_OTHER: Self = Self(1 << 23);

  /// `typeof` can return this name.
  pub fn named(name: &str) -> Self {
    let index = TYPE_NAMES.iter().position(|known| *known == name);
    index.map_or(Self::OTHER, |index| Self(1 << index))
  }

  /// `typeof` can return another name.
  pub fn not_named(name: &str) -> Self {
    let index = TYPE_NAMES.iter().position(|known| *known == name);
    index.map_or(Self::NOT_OTHER, |index| Self(1 << (index + 8)))
  }

  /// The facts about values for which `typeof` returns the same name.
  fn of_name(index: usize) -> Self {
    Self(1 << index | (0xFF00 & !(1 << (index + 8)))) | Self::NOT_OTHER
  }

  /// The facts about values that are not null and not undefined.
  fn of_value(index: usize) -> Self {
    Self::of_name(index) | Self::NOT_NULL | Self::NOT_NULLISH
  }

  fn with_truthiness(self, truthiness: Option<bool>) -> Self {
    self
      | match truthiness {
        Some(true) => Self::TRUTHY,
        Some(false) => Self::FALSY,
        None => Self::TRUTHY | Self::FALSY,
      }
  }

  pub fn has(self, other: Self) -> bool {
    self.0 & other.0 != 0
  }
}

impl std::ops::BitOr for Facts {
  type Output = Self;

  fn bitor(self, other: Self) -> Self {
    Self(self.0 | other.0)
  }
}

/// Whether an object has a member, and how.
#[derive(Clone, Copy, PartialEq)]
enum Presence {
  /// An index signature allows it.
  Indexed,
  Missing,
  Optional,
  Required,
}

impl<'a> Symbols<'a> {
  /// `{}`, `null` and `undefined`, which TypeScript puts into the place of `unknown` in a condition.
  fn all_values(&mut self) -> Type {
    Type::Union(
      [
        Type::Object(self.empty_object()),
        Type::fixed(Literal::Null),
        Type::fixed(Literal::Undefined),
      ]
      .into(),
    )
  }

  /// The members of a type in a condition.
  fn tested_members(&mut self, ty: &Type) -> Vec<Type> {
    if *ty == Type::Unknown {
      self.all_values().members().to_vec()
    } else {
      self.expand(ty)
    }
  }

  /// The type of some members of another one. All parts of `unknown` are `unknown` again.
  fn joined(&mut self, ty: &Type, members: Vec<Type>) -> Type {
    if *ty == Type::Unknown && members.len() == 3 {
      return Type::Unknown;
    }
    if members.len() == ty.members().len() && members.iter().zip(ty.members()).all(|(a, b)| a == b) {
      return ty.clone();
    }
    Type::from_members(members)
  }

  /// What can be true about the values of a type that is no union.
  pub(super) fn facts(&mut self, ty: &Type) -> Option<Facts> {
    Some(match ty.plain() {
      Type::Any | Type::Auto | Type::AutoArray | Type::Unknown | Type::Wildcard => {
        Facts::ALL | Facts::OTHER | Facts::NOT_OTHER
      }
      Type::BigInt => Facts::of_value(2).with_truthiness(None),
      Type::Branded(primitive, _) if matches!(**primitive, Type::Parameter(_)) => {
        let facts = self.facts(primitive)?;
        Facts(facts.0 & !(Facts::NULL | Facts::NULLISH | Facts::named("undefined")).0)
      }
      Type::Branded(primitive, _) => self.facts(primitive)?,
      Type::Enum(_) => Facts::of_value(1).with_truthiness(None),
      Type::Function(_) => Facts::of_value(FUNCTION) | Facts::TRUTHY,
      Type::Global(_) | Type::Library(_) | Type::Method(..) => {
        let is_callable = self.is_callable_type(ty)?;
        Facts::of_value(if is_callable { FUNCTION } else { OBJECT }) | Facts::TRUTHY
      }
      Type::Literal(Literal::Null, _) => Facts::of_name(OBJECT) | Facts::NULL | Facts::NULLISH | Facts::FALSY,
      Type::Literal(value, _) if value.is_nullish() => {
        Facts::of_name(UNDEFINED) | Facts::NOT_NULL | Facts::NULLISH | Facts::FALSY
      }
      Type::Literal(value, _) => {
        let index = TYPE_NAMES.iter().position(|name| *name == value.type_name())?;
        Facts::of_value(index).with_truthiness(value.is_truthy())
      }
      Type::Limited(id, excluded) => {
        let facts = self.facts(&Type::Parameter(id.clone()))?;
        let excluded = if *excluded == Literal::Null {
          Facts::NULL
        } else {
          Facts::named("undefined")
        };
        Facts(facts.0 & !excluded.0)
      }
      Type::NonPrimitive => Facts::of_value(OBJECT) | Facts::TRUTHY,
      Type::Number => Facts::of_value(1).with_truthiness(None),
      Type::Object(scope) if self.is_anonymous_empty_object(*scope) => {
        let nullish = Facts::NULL | Facts::NULLISH | Facts::named("undefined");
        Facts((Facts::ALL | Facts::OTHER | Facts::NOT_OTHER).0 & !nullish.0)
      }
      Type::Object(scope) | Type::This(scope) => {
        let is_callable = self.has_callable_part(*scope)?;
        Facts::of_value(if is_callable { FUNCTION } else { OBJECT }) | Facts::TRUTHY
      }
      Type::Parameter(id) => match self.constraint_or_unknown(id)? {
        Type::Parameter(_) => return None,
        constraint => {
          let mut facts = Facts(0);
          for member in self.tested_members(&constraint) {
            facts = facts | self.facts(&member)?;
          }
          facts
        }
      },
      ty @ Type::Waiting(_) => match self.waited_value(ty) {
        Some(WaitingValue::Intersection(parameter, ty)) => {
          let ty = self.constrained_values(&parameter, &ty)?;
          self.facts(&ty)?
        }
        Some(WaitingValue::Uninferred(ty)) => self.facts(&ty)?,
        _ => {
          let constraint = self.base_constraint(ty)?;
          let mut facts = Facts(0);
          for member in constraint.members() {
            if self.is_open(member) {
              return None;
            }
            facts = facts | self.facts(member)?;
          }
          facts
        }
      },
      Type::String | Type::Mapping(_) => Facts::of_value(0).with_truthiness(None),
      Type::Symbol | Type::Unique(_) => Facts::of_value(SYMBOL) | Facts::TRUTHY,
      // TypeScript does not look at the texts of a template.
      Type::Template(_) => Facts::of_value(0) | Facts::TRUTHY,
      _ => return None,
    })
  }

  /// The scope and the constraint that a type parameter declares.
  pub(super) fn declared_constraint(&self, id: &Id) -> Option<(usize, Option<&'a TsType>)> {
    match (
      self.inference.call_constraints.get(id),
      self.inference.type_names.get(id),
    ) {
      // A call knows the scope of the constraint.
      (Some(known), _) => Some(*known),
      (None, Some(TypeName::Parameter(block, constraint))) => Some((*block, *constraint)),
      _ => None,
    }
  }

  /// The constraint of a type parameter, also through other ones, or `unknown` without one.
  pub(super) fn constraint_or_unknown(&mut self, id: &Id) -> Option<Type> {
    let mut id = id.clone();
    let mut visited = HashSet::new();
    while visited.insert(id.clone()) {
      let (block, constraint) = self.declared_constraint(&id)?;
      let Some(constraint) = constraint else {
        return Some(Type::Unknown);
      };
      match self.type_of(block, constraint)? {
        Type::Parameter(next) => id = next,
        ty => return Some(ty),
      }
    }
    None
  }

  /// Whether a program can call a value of an object type, also with `new`. One part of an intersection is enough.
  fn has_callable_part(&mut self, scope: usize) -> Option<bool> {
    let parts = self.parts(scope);
    any(
      parts
        .into_iter()
        .map(|part| self.is_callable_type(&Type::Object(part)))
        .collect::<Vec<_>>(),
    )
  }

  pub(super) fn is_callable_type(&mut self, ty: &Type) -> Option<bool> {
    if let Type::Library(library) = ty
      && matches!(
        library.name.as_str(),
        "CallableFunction" | "Function" | "NewableFunction"
      )
    {
      return Some(true);
    }
    if matches!(ty, Type::Object(scope) if self.inference.instances.contains_key(scope)) {
      return Some(true);
    }
    let kinds = [SignatureKind::Call, SignatureKind::Construct];
    any(kinds.map(|kind| Some(!self.signatures_of(ty, kind)?.is_empty())))
  }

  /// The members of a type with one of some facts, e.g. the ones that can be truthy.
  pub(super) fn with_facts(&mut self, ty: &Type, facts: Facts) -> Option<Type> {
    let members = self.expand(ty);
    self.selected(ty, members, facts)
  }

  fn selected(&mut self, ty: &Type, members: Vec<Type>, facts: Facts) -> Option<Type> {
    let mut selected = vec![];
    for member in members {
      if self.facts(&member)?.has(facts) {
        selected.push(member);
      }
    }
    Some(self.joined(ty, selected))
  }

  /// The type of the values for which a fact holds. Unlike `with_facts`, this also limits `unknown` and the type parameters.
  pub(super) fn adjusted(&mut self, ty: &Type, facts: Facts) -> Option<Type> {
    let members = self.tested_members(ty);
    let narrowed = self.selected(ty, members, facts)?;
    let has_parameter = |ty: &Type| matches!(ty, Type::Limited(..) | Type::Parameter(_));
    if !narrowed.members().iter().any(has_parameter) {
      return Some(narrowed);
    }
    let excluded = if facts == Facts::NOT_NULLISH || facts == Facts::TRUTHY {
      Facts::NULLISH
    } else if facts == Facts::NOT_NULL {
      Facts::NULL
    } else if facts == Facts::not_named("undefined") {
      Facts::named("undefined")
    } else {
      return Some(narrowed);
    };
    let mut members = vec![];
    for member in narrowed.members() {
      members.push(if has_parameter(member) && self.facts(member)?.has(excluded) {
        match (member, excluded == Facts::NULL) {
          _ if excluded == Facts::NULLISH => {
            let id = member.as_parameter()?.clone();
            Type::Branded(Type::Parameter(id).into(), self.empty_object())
          }
          (Type::Parameter(id), true) => Type::Limited(id.clone(), Literal::Null),
          (Type::Parameter(id), false) => Type::Limited(id.clone(), Literal::Undefined),
          // Nothing is left of both.
          (Type::Limited(id, _), _) => Type::Branded(Type::Parameter(id.clone()).into(), self.empty_object()),
          _ => return None,
        }
      } else {
        member.clone()
      });
    }
    Some(Type::from_members(members))
  }

  /// The type without `null` and `undefined`, also for a type parameter and for `unknown`.
  pub(super) fn non_nullish(&mut self, ty: &Type) -> Option<Type> {
    let has_special = |ty: &Type| matches!(ty, Type::Limited(..) | Type::Parameter(_) | Type::Unknown);
    if !ty.members().iter().any(has_special) {
      return Some(ty.without_nullish());
    }
    self.adjusted(ty, Facts::NOT_NULLISH)
  }

  /// Whether two types can have the same value, so that TypeScript lets a program compare them. This also holds for types
  /// that are not known.
  pub(super) fn is_comparable(&mut self, left: &Type, right: &Type) -> bool {
    let mut is_related = |left: &Type, right: &Type| self.is_related(Relation::Comparable, left, right) != Some(false);
    is_related(left, right) || is_related(right, left)
  }

  /// The members of a type that can be equal to a value, or that can differ from it.
  pub(super) fn narrow_value(
    &mut self,
    ty: Option<Type>,
    value: Option<Type>,
    holds: bool,
    is_strict: bool,
  ) -> Option<Type> {
    let Some(ty) = ty else {
      // Only a string or a union with this value can be compared to it. Anything can be compared to null.
      // With `==`, a value of the type `unknown` keeps this type.
      return value.filter(|value| holds && is_strict && value.is_unit() && !value.is_nullish());
    };
    if ty.is_any() || ty.is_never() {
      return Some(ty);
    }
    let value = value?;
    if matches!(value, Type::Literal(Literal::Null | Literal::Undefined, _)) {
      let facts = match (is_strict, value.is_undefined(), holds) {
        (false, _, true) => Facts::NULLISH,
        (false, _, false) => Facts::NOT_NULLISH,
        (true, true, true) => Facts::named("undefined"),
        (true, true, false) => Facts::not_named("undefined"),
        (true, false, true) => Facts::NULL,
        (true, false, false) => Facts::NOT_NULL,
      };
      return self.adjusted(&ty, facts);
    }
    let is_empty = |ty: &Type| matches!(ty, Type::Object(scope) if self.is_anonymous_empty_object(*scope));
    if !holds {
      if !value.is_unit() {
        return Some(ty);
      }
      let mut different = vec![];
      for member in self.tested_members(&ty) {
        if !(is_unit_like(&member) && self.is_comparable(&member, &value)) {
          different.push(member);
        }
      }
      return Some(self.joined(&ty, different));
    }
    if is_strict && (ty == Type::Unknown || ty.members().iter().any(is_empty)) {
      let is_object = |ty: &Type| {
        matches!(
          ty,
          Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Method(..) | Type::Object(_)
        )
      };
      match &value {
        value if is_empty(value) => return Some(value.clone()),
        value if is_object(value) => return Some(Type::NonPrimitive),
        value if is_primitive(value) => return Some(value.clone()),
        _ => {}
      }
    }
    let mut equal = vec![];
    for member in self.expand(&ty) {
      if self.is_comparable(&member, &value) || !is_strict && is_coercible(&member, &value) {
        equal.push(member);
      }
    }
    let equal = self.joined(&ty, equal);
    self.with_literals(equal, &value)
  }

  /// `string` and `number` become the literal types of the same kind in another type.
  pub(super) fn with_literals(&mut self, ty: Type, literals: &Type) -> Option<Type> {
    let literals = self.expand(literals);
    let is_string = |literal: &Type| {
      matches!(
        literal,
        Type::Literal(Literal::String(_) | Literal::Surrogate(_), _) | Type::String | Type::Template(_)
      )
    };
    let types = ty.members().iter().map(|ty| {
      let is_kind = |literal: &&Type| match ty {
        Type::BigInt => matches!(literal, Type::BigInt | Type::Literal(Literal::BigInt(_), _)),
        Type::Number => match literal {
          Type::Literal(value, _) => value.is_number(),
          literal => **literal == Type::Number,
        },
        Type::String => is_string(literal),
        Type::Template(_) => is_string(literal) && literal.is_unit(),
        _ => false,
      };
      let has_wide = matches!(ty, Type::Template(_)) && literals.iter().any(|ty| is_string(ty) && !ty.is_unit());
      let same: Vec<_> = literals.iter().filter(is_kind).cloned().collect();
      Some(if same.is_empty() || has_wide {
        ty.clone()
      } else {
        Type::from_members(same)
      })
    });
    Type::union(types)
  }

  /// The members of a type for which `typeof` gives this name, or another one.
  pub(super) fn narrow_type_name(&mut self, ty: Option<Type>, name: &str, holds: bool) -> Option<Type> {
    let ty = ty?;
    if ty.is_never() {
      return Some(ty);
    }
    if !holds {
      return self.adjusted(&ty, Facts::not_named(name));
    }
    let facts = Facts::named(name);
    let implied = match name {
      "bigint" => Type::BigInt,
      "boolean" => Type::boolean(),
      "function" | "object" if ty.is_any() => return Some(ty),
      "function" => self.library_type(&"Function".into(), &[])?,
      "number" => Type::Number,
      "object" => {
        let object = self.limited(&ty, &Type::NonPrimitive, facts)?;
        let null = self.limited(&ty, &Type::fixed(Literal::Null), Facts::NULL)?;
        return Type::union([Some(object), Some(null)]);
      }
      "string" => Type::String,
      "symbol" => Type::Symbol,
      "undefined" => Type::fixed(Literal::Undefined),
      _ => Type::NonPrimitive,
    };
    self.limited(&ty, &implied, facts)
  }

  /// The values of a type that also have the type which `typeof` implies.
  fn limited(&mut self, ty: &Type, implied: &Type, facts: Facts) -> Option<Type> {
    let mut types = vec![];
    for member in self.expand(ty) {
      if self.is_related(Relation::StrictSubtype, &member, implied) == Some(true) {
        if self.facts(&member)?.has(facts) {
          types.push(Some(member));
        }
        continue;
      }
      // No other type belongs to a type parameter.
      let is_parameter = member.as_parameter().is_some();
      if !is_parameter && self.is_related(Relation::Subtype, implied, &member)? {
        types.push(Some(implied.clone()));
      } else if self.facts(&member)?.has(facts) {
        types.push(self.shared_type(&member, implied));
      }
    }
    Type::union(types)
  }

  /// Whether the values of a type belong to a class or an interface or to one that extends it. TypeScript only looks at the
  /// declarations here, not at the members.
  pub(super) fn is_derived(&mut self, source: &Type, target: &Type) -> Option<bool> {
    let sources = self.expand(source);
    if sources.len() != 1 {
      let results = sources.iter().map(|source| self.is_derived(source, target));
      return all(results.collect::<Vec<_>>());
    }
    let targets = self.expand(target);
    if targets.len() != 1 {
      return any(
        targets
          .iter()
          .map(|target| self.is_derived(source, target))
          .collect::<Vec<_>>(),
      );
    }
    let (source, target) = (sources[0].plain(), targets[0].plain());
    let is_object = match source {
      Type::Function(_)
      | Type::Global(_)
      | Type::Library(_)
      | Type::Method(..)
      | Type::NonPrimitive
      | Type::Object(_)
      | Type::This(_) => true,
      Type::Parameter(id) => {
        let constraint = self.constraint_or_unknown(id)?;
        return self.is_derived(&constraint, &target.clone());
      }
      Type::Other | Type::Deferred(_) | Type::Waiting(_) => return None,
      Type::Branded(primitive, scope) => {
        let parts = [(**primitive).clone(), Type::Object(*scope)];
        let target = target.clone();
        return any(parts.map(|part| self.is_derived(&part, &target)));
      }
      _ => false,
    };
    if let Type::Object(scope) = source
      && self.is_intersection(*scope)
    {
      let parts = self.parts(*scope);
      let target = target.clone();
      return any(
        parts
          .into_iter()
          .map(|part| self.is_derived(&Type::Object(part), &target))
          .collect::<Vec<_>>(),
      );
    }
    let target = match self.collection_type(target) {
      Some(library) => Type::Library(library),
      None => target.clone(),
    };
    let target = &target;
    match target {
      Type::Library(library) if library.name == "Object" => {
        let is_empty = matches!(source, Type::Object(scope) if self.is_anonymous_empty_object(*scope));
        return Some(is_object && !is_empty);
      }
      Type::Library(library) if library.name == "Function" => {
        return match source {
          Type::NonPrimitive => Some(false),
          _ if !is_object => Some(false),
          source => self.is_callable_type(&source.clone()),
        };
      }
      Type::Object(scope) if self.is_anonymous_empty_object(*scope) => return Some(is_object),
      _ => {}
    }
    if !is_object {
      return Some(false);
    }
    // The declarations that the target has and the source can extend.
    let list = |symbols: &Self, scope: usize| {
      symbols
        .inference
        .shapes
        .get(&scope)
        .filter(|shape| shape.is_list())
        .cloned()
    };
    if let Type::Object(target) = target
      && let Some(target) = list(self, *target)
    {
      let Type::Object(source) = source else {
        return Some(false);
      };
      let is_array = |kind: Kind| kind == Kind::Array;
      let lists: Vec<_> = self
        .lists_of(*source)
        .iter()
        .filter_map(|scope| list(self, *scope))
        .collect();
      return Some(lists.iter().any(|source| {
        if is_array(target.kind) {
          !source.is_readonly || target.is_readonly
        } else {
          source.declaration.is_some() && source.declaration == target.declaration
        }
      }));
    }
    let library = |symbols: &Self, ty: &Type| match ty {
      Type::Library(library) => Some(library.name.clone()),
      Type::Object(scope) => symbols
        .inference
        .library_objects
        .get(scope)
        .map(|library| library.name.clone()),
      _ => None,
    };
    let identity = |symbols: &Self, scope: usize| {
      let generic = symbols.inference.generic_objects.get(&scope).map(|(id, _)| id.clone());
      let shape = symbols.inference.shapes.get(&scope);
      let class = shape.filter(|shape| shape.is_instance).and_then(|shape| shape.class);
      (generic, class)
    };
    let source = match self.collection_type(source) {
      Some(library) => Type::Library(library),
      None => source.clone(),
    };
    if let Some(name) = library(self, &source)
      && Some(&name) == library(self, target).as_ref()
    {
      return Some(true);
    }
    let scope = match &source {
      Type::NonPrimitive => return Some(false),
      Type::Object(scope) | Type::This(scope) => *scope,
      source => self.object_of(source)?,
    };
    let name = library(self, target);
    let expected = match target {
      Type::Object(target) => Some((*target, identity(self, *target))),
      _ => None,
    };
    if name.is_none() && expected.is_none() {
      // Nothing extends such a type.
      return (!matches!(target, Type::Deferred(_) | Type::Other | Type::Waiting(_))).then_some(false);
    }
    let mut is_known = true;
    for scope in self.lineage(scope) {
      if let Some(known) = library(self, &Type::Object(scope))
        && Some(&known) == name.as_ref()
      {
        return Some(true);
      }
      if let Some((target, (generic, class))) = &expected {
        let own = identity(self, scope);
        if scope == *target || class.is_some() && own.1 == *class || generic.is_some() && own.0 == *generic {
          return Some(true);
        }
      }
      let shape = self.inference.shapes.get(&scope);
      is_known &=
        shape.is_some_and(|shape| !shape.is_open && !shape.bases.iter().any(|(_, base)| matches!(base, Base::Unknown)));
    }
    is_known.then_some(false)
  }

  /// The members of a type that belong to another type, or that do not. `is_derived` tells that `instanceof` tests the
  /// class of a value, and not its members.
  pub(super) fn narrow_to(&mut self, ty: Option<Type>, expected: Type, holds: bool, is_derived: bool) -> Option<Type> {
    // A value of an unknown type can have a type with fewer values than the one of the guard.
    let ty = ty?;
    if ty.members().iter().any(|ty| matches!(ty, Type::Conflict(_))) {
      return self.narrow_conflicts(ty, expected, holds, is_derived);
    }
    if ty.is_never() {
      return Some(ty);
    }
    let is_any = ty.is_any() || ty == Type::Unknown;
    if holds && is_any {
      return Some(expected);
    }
    if ty.is_same(&expected) {
      return Some(if holds { ty } else { Type::never() });
    }
    if self.inference.has_constraints && ty.members().iter().any(|ty| matches!(ty, Type::Parameter(_))) {
      return self.narrow_constrained(&ty, &expected, holds, is_derived);
    }
    if !holds {
      let mut members = vec![];
      if is_derived {
        for member in self.expand(&ty) {
          if member.is_any() || !self.is_derived(&member, &expected)? {
            members.push(member);
          }
        }
        return Some(self.joined(&ty, members));
      }
      let tested = self.tested_members(&ty);
      if ty.is_any() {
        return Some(ty);
      }
      let accepted = self.narrow_to(Some(Type::from_members(tested.clone())), expected, true, false)?;
      let accepted = self.expand(&accepted);
      for member in tested {
        if !accepted.iter().any(|accepted| accepted.is_same(&member)) {
          members.push(member);
        }
      }
      return Some(self.joined(&ty, members));
    }
    let members = self.expand(&ty);
    let mut types = vec![];
    for candidate in self.expand(&expected) {
      let mut related = vec![];
      for member in &members {
        related.extend(self.closer_type(member, &candidate, is_derived)?);
      }
      if related.is_empty() {
        for member in &members {
          if let Type::Parameter(id) = member.plain() {
            let constraint = self.constraint_or_unknown(id)?;
            let is_possible = if is_derived {
              self.is_derived(&candidate, &constraint)?
            } else {
              self.is_related(Relation::Subtype, &candidate, &constraint)?
            };
            if is_possible {
              related.push(self.shared_type(member, &candidate)?);
            }
          }
        }
      }
      types.extend(related);
    }
    let narrowed = Type::union(types.into_iter().map(Some))?;
    if !narrowed.is_never() {
      return Some(narrowed);
    }
    let parameter = ty.as_parameter().cloned();
    if parameter.is_none() && self.is_related(Relation::Subtype, &expected, &ty)? {
      return Some(expected);
    }
    let is_accepted = match &parameter {
      Some(id) => match self.constraint_or_unknown(id)? {
        Type::Unknown => false,
        constraint => self.is_related(Relation::Assignable, &constraint, &expected)?,
      },
      None => self.is_related(Relation::Assignable, &ty, &expected)?,
    };
    if is_accepted {
      return Some(ty);
    }
    if parameter.is_none() && self.is_related(Relation::Assignable, &expected, &ty)? {
      return Some(expected);
    }
    // A value can still have both types.
    let mut types = vec![];
    for member in &members {
      for candidate in self.expand(&expected) {
        let both = self.shared_type(member, &candidate)?;
        if !both.is_never() {
          types.push(Some(both));
        } else if [member, &candidate].iter().all(|ty| is_object(ty)) {
          types.push(Some(Type::Conflict([member.clone(), candidate].into())));
        }
      }
    }
    let ty = Type::union(types)?;
    let is_empty = ty.members().iter().all(|ty| matches!(ty, Type::Conflict(_)));
    Some(if is_empty { Type::never() } else { ty })
  }

  /// TypeScript finds types that exclude each other in all types of a guard, so nothing else is left if no other type belongs
  /// to it. `instanceof` only looks at the classes.
  fn narrow_conflicts(&mut self, ty: Type, expected: Type, holds: bool, is_derived: bool) -> Option<Type> {
    let (conflicts, others): (Vec<_>, Vec<_>) = ty
      .members()
      .iter()
      .cloned()
      .partition(|ty| matches!(ty, Type::Conflict(_)));
    let others = Type::from_members(others);
    if !holds {
      return self.narrow_to(Some(others), expected, holds, is_derived);
    }
    let mut is_related = !is_derived;
    for conflict in conflicts {
      let Type::Conflict(types) = conflict else { continue };
      for ty in types.iter() {
        is_related = is_related || self.is_derived(ty, &expected)?;
      }
    }
    if !is_related {
      return self.narrow_to(Some(others), expected, holds, is_derived);
    }
    let mut types = vec![];
    for candidate in self.expand(&expected) {
      for member in others.members() {
        types.extend(self.closer_type(member, &candidate, is_derived)?.map(Some));
      }
    }
    Type::union(types)
  }

  /// The same for a type with type parameters whose constraints count. `T & "x"` only has the values of the constraint that
  /// belong to both types.
  fn narrow_constrained(&mut self, ty: &Type, expected: &Type, holds: bool, is_derived: bool) -> Option<Type> {
    let mut types = vec![];
    for member in self.expand(ty) {
      let tested = match &member {
        Type::Parameter(id) => self.constraint_of(id)?,
        member => member.clone(),
      };
      let narrowed = self.nested(|symbols| symbols.narrow_to(Some(tested), expected.clone(), holds, is_derived))?;
      if holds || !matches!(member, Type::Parameter(_)) {
        types.push(Some(narrowed));
      } else if !narrowed.is_never() {
        types.push(Some(member));
      }
    }
    Type::union(types)
  }

  /// The closer one of two types if one of them contains the other. The outer option is none if that is not known.
  fn closer_type(&mut self, member: &Type, candidate: &Type, is_derived: bool) -> Option<Option<Type>> {
    if let Some(id) = member.as_parameter() {
      // Only the constraint tells something, and no other type belongs to a type parameter.
      let constraint = self.constraint_or_unknown(id)?;
      let is_closer = if constraint == Type::Unknown {
        candidate == &Type::Unknown
      } else if is_derived {
        self.is_derived(&constraint, candidate)?
      } else {
        self.is_related(Relation::Subtype, &constraint, candidate)?
      };
      return Some(is_closer.then(|| member.clone()));
    }
    if is_derived {
      return Some(if self.is_derived(member, candidate)? {
        Some(member.clone())
      } else {
        self.is_derived(candidate, member)?.then(|| candidate.clone())
      });
    }
    if member.is_same(candidate) {
      return Some(Some(member.clone()));
    }
    for relation in [Relation::StrictSubtype, Relation::Subtype] {
      if self.is_related(relation, member, candidate)? {
        return Some(Some(member.clone()));
      }
      if self.is_related(relation, candidate, member)? {
        return Some(Some(candidate.clone()));
      }
    }
    Some(None)
  }

  /// The members of a type whose objects can have a property, or be without it.
  pub(super) fn narrow_presence_of(&mut self, ty: Type, key: &Type, holds: bool) -> Option<Type> {
    if ty.is_any() || ty.is_never() {
      return Some(ty);
    }
    let name = match key {
      Type::Literal(value, _) => value.name()?,
      Type::Unique(symbol) => symbol.name(),
      _ => return Some(ty),
    };
    let members = self.expand(&ty);
    let mut kinds = vec![];
    for member in &members {
      kinds.push(self.presence(member, &name)?);
    }
    if kinds.iter().any(|kind| *kind != Presence::Missing) {
      let is_kept = |kind: &Presence| match kind {
        Presence::Indexed | Presence::Required => holds,
        Presence::Missing => !holds,
        Presence::Optional => true,
      };
      // An index signature tells nothing about a name that is missing.
      let is_kept = |kind: &Presence| is_kept(kind) || *kind == Presence::Indexed;
      let members = members.into_iter().zip(&kinds).filter(|(_, kind)| is_kept(kind));
      let members = members.map(|(member, _)| member).collect();
      return Some(self.joined(&ty, members));
    }
    if !holds {
      return Some(ty);
    }
    let mut shape = Shape::object();
    shape.names.insert(name, Field::Known(Some(Type::Unknown)));
    let property = self.shape(shape);
    self.intersection([Some(ty), Some(property)])
  }

  fn presence(&mut self, ty: &Type, name: &Atom) -> Option<Presence> {
    let scope = match ty.plain() {
      Type::Other | Type::Deferred(_) | Type::Parameter(_) | Type::Waiting(_) => return None,
      Type::NonPrimitive => return Some(Presence::Missing),
      ty if ty.is_nullish() => return Some(Presence::Missing),
      Type::Branded(_, scope) => *scope,
      ty => self.object_of(ty)?,
    };
    let is_symbol = UniqueSymbol::from_name(name).is_some();
    match self.explicit_property(scope, name) {
      Property::Known(_) if self.is_optional(scope, name) => return Some(Presence::Optional),
      Property::Known(_) => return Some(Presence::Required),
      // The library has a different version.
      Property::Unknown => return None,
      Property::Missing => {}
    }
    Some(match self.index_type(scope, &name_type(name)) {
      Property::Known(_) => Presence::Indexed,
      Property::Unknown if !is_symbol => return None,
      _ => Presence::Missing,
    })
  }

  /// The type of the objects that a constructor creates, as its property `prototype` tells.
  pub(super) fn instance_of(&mut self, constructor: &Type) -> Option<Type> {
    let mut types = vec![];
    for member in constructor.members() {
      let prototype = match member.plain() {
        Type::Any => return Some(Type::Any),
        member @ (Type::Global(_) | Type::Library(_) | Type::Object(_)) => {
          let scope = self.object_of(member)?;
          match self.find_property(scope, &"prototype".into()) {
            Property::Known(ty) if !ty.is_any() => Some(ty),
            Property::Known(_) | Property::Missing => None,
            Property::Unknown => return None,
          }
        }
        Type::Function(_) | Type::Method(..) => None,
        _ => return None,
      };
      types.push(match prototype {
        Some(ty) => Some(ty),
        None => {
          let signatures = self.signatures_of(member, SignatureKind::Construct)?;
          if signatures.is_empty() {
            Some(Type::Object(self.empty_object()))
          } else {
            let results = signatures.into_iter().map(|function| self.erased_result(function));
            Type::union(results.collect::<Vec<_>>())
          }
        }
      });
    }
    Type::union(types)
  }

  /// The members of a type whose objects a constructor creates.
  pub(super) fn narrow_constructor(&mut self, ty: Option<Type>, constructor: &Type) -> Option<Type> {
    if self.is_callable_type(constructor)? {
      let scope = self.object_of(constructor)?;
      let candidate = match self.find_property(scope, &"prototype".into()) {
        Property::Known(ty) => ty,
        Property::Missing => return ty,
        Property::Unknown => return None,
      };
      let is_general =
        matches!(&candidate, Type::Library(library) if matches!(library.name.as_str(), "Function" | "Object"));
      if candidate.is_any() || is_general {
        return ty;
      }
      let ty = ty?;
      if ty.is_any() {
        return Some(candidate);
      }
      let class = |symbols: &Self, ty: &Type| match ty.plain() {
        Type::Object(scope) => {
          let shape = symbols.inference.shapes.get(scope)?;
          shape.is_instance.then_some(shape.class).flatten()
        }
        _ => None,
      };
      let mut members = vec![];
      for member in self.expand(&ty) {
        let classes = [&member, &candidate].map(|ty| class(self, ty));
        let is_created = if classes == [None; 2] {
          self.is_related(Relation::Subtype, &member, &candidate)?
        } else {
          classes[0] == classes[1]
        };
        if is_created {
          members.push(member);
        }
      }
      return Some(self.joined(&ty, members));
    }
    ty
  }
}

/// Whether TypeScript treats a type as one with a single value, which also has the members of another type.
fn is_unit_like(ty: &Type) -> bool {
  match ty {
    Type::Branded(primitive, _) => primitive.is_unit(),
    ty => ty.is_unit(),
  }
}

/// Whether `==` converts a value of the first type to compare it with one of the second one.
fn is_coercible(ty: &Type, value: &Type) -> bool {
  let is_converted = match ty {
    Type::Literal(value, _) => value.is_boolean(),
    ty => matches!(ty, Type::Number | Type::String),
  };
  is_converted && (matches!(value, Type::Number | Type::String) || value.is_same(&Type::boolean()))
}

/// Whether a type is a primitive one, or the type `object`.
pub(super) fn is_primitive(ty: &Type) -> bool {
  let is_primitive = |ty: &Type| {
    matches!(
      ty,
      Type::BigInt
        | Type::Enum(_)
        | Type::Literal(..)
        | Type::Number
        | Type::String
        | Type::Symbol
        | Type::Template(_)
        | Type::Unique(_)
    )
  };
  is_primitive(ty) || *ty == Type::NonPrimitive || ty.is_same(&Type::boolean())
}

/// Whether a type can exclude another one by a property.
fn is_object(ty: &Type) -> bool {
  matches!(
    ty.plain(),
    Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Object(_)
  )
}
