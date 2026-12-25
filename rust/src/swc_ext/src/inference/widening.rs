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

//! What TypeScript does with the types of literals before a declaration, a function or a call gets them.

use std::collections::BTreeMap;

use swc_atoms::Atom;

use super::arguments::is_key_type;
use super::declarations::{Field, Relation};
use super::signatures::SignatureKind;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// More alternatives than these stay as they are, because each one is compared with all others.
const MAX_ALTERNATIVES: usize = 25;

/// Whether a type can be a function or an object with one.
fn has_function(ty: &Type) -> bool {
  ty.members()
    .iter()
    .any(|ty| matches!(ty, Type::Function(_) | Type::Object(_)))
}

impl<'a> Symbols<'a> {
  /// The type of an object literal after its declaration. The alternatives of a union know the properties of each other, so
  /// `{ a: 1 }` or `{ b: 2 }` becomes `{ a: number; b?: undefined }` or `{ b: number; a?: undefined }`.
  pub(super) fn normalized(&mut self, ty: Type) -> Type {
    let is_empty = |symbols: &Self, ty: &Type| {
      symbols
        .literal_scope(ty)
        .is_some_and(|scope| symbols.is_empty_object(scope))
    };
    let has_empty = ty.members().iter().any(|ty| is_empty(self, ty));
    self.normalize(&ty, None);
    if has_empty && ty.members().len() > 1 {
      // Only now, `{}` stands for any other type, unless it knows a property of another alternative.
      let members = ty.members().to_vec();
      return self.union_of_results(members.into_iter().map(Some)).unwrap_or(ty);
    }
    ty
  }

  /// The same type with copies of its literals, so that a change of them leaves the original values alone.
  pub(super) fn with_own_literals(&mut self, ty: Type) -> Type {
    if !ty.members().iter().any(|ty| self.literal_scope(ty).is_some()) {
      return ty;
    }
    let members = ty.members().iter().map(|ty| {
      let Some(scope) = self.literal_scope(ty) else {
        return ty.clone();
      };
      let copy = self.nested(|symbols| symbols.copied_literal(scope));
      copy.unwrap_or_else(|| ty.clone())
    });
    Type::from_members(members.collect())
  }

  fn copied_literal(&mut self, scope: usize) -> Option<Type> {
    self.inference.spend()?;
    let mut shape = self.inference.shapes.get(&scope)?.clone();
    let fields = shape.names.values_mut().filter_map(|field| match field {
      Field::Known(Some(ty)) => Some(ty),
      _ => None,
    });
    let parts = fields.chain(shape.element.iter_mut().flatten());
    let tail = shape.tail.iter_mut();
    let tail = tail
      .flat_map(|tail| tail.ends.iter_mut().chain([&mut tail.rest]))
      .flatten();
    for ty in parts.chain(tail) {
      *ty = self.with_own_literals(ty.clone());
    }
    Some(self.shape(shape))
  }

  /// The scope of an object literal or an array literal.
  fn literal_scope(&self, ty: &Type) -> Option<usize> {
    let Type::Object(scope) = ty else { return None };
    let shape = self.inference.shapes.get(scope)?;
    shape.is_literal.then_some(*scope)
  }

  /// `siblings` are the types that the same place can also have.
  fn normalize(&mut self, ty: &Type, siblings: Option<&[Type]>) {
    let members: Vec<_> = ty.members().iter().filter_map(|ty| self.literal_scope(ty)).collect();
    if members.is_empty() {
      return;
    }
    let own;
    let siblings = match siblings {
      Some(siblings) => siblings,
      None => {
        own = ty.members().to_vec();
        &own
      }
    };
    let siblings: Vec<_> = siblings.iter().filter_map(|ty| self.literal_scope(ty)).collect();
    let mut names: Vec<Atom> = vec![];
    if siblings.len() > 1 {
      for scope in &siblings {
        let Some(shape) = self.inference.shapes.get(scope) else {
          continue;
        };
        if !shape.is_list() && !shape.has_spread {
          names.extend(
            shape
              .names
              .keys()
              .filter(|name| !names.contains(*name))
              .cloned()
              .collect::<Vec<_>>(),
          );
        }
      }
    }
    let known: Vec<_> = members.iter().map(|scope| self.literal_parts(*scope)).collect();
    for (scope, parts) in members.iter().zip(known) {
      let is_list = self.inference.shapes.get(scope).is_some_and(|shape| shape.is_list());
      for (name, part) in parts {
        if is_list || siblings.len() < 2 {
          self.nested_normalize(&part, None);
          continue;
        }
        // The same property of the other alternatives.
        let mut others = vec![];
        for sibling in &siblings {
          if let Some(Field::Known(Some(ty))) = name
            .as_ref()
            .and_then(|name| self.inference.shapes.get(sibling)?.names.get(name))
          {
            others.extend(ty.members().iter().cloned());
          }
        }
        self.nested_normalize(&part, Some(&others));
      }
    }
    for scope in members {
      let Some(shape) = self.inference.shapes.get_mut(&scope) else {
        continue;
      };
      shape.is_literal = false;
      if shape.is_list() || shape.is_open {
        continue;
      }
      for name in &names {
        if !shape.names.contains_key(name) {
          shape
            .names
            .insert(name.clone(), Field::Known(Some(Type::fixed(Literal::Undefined))));
          shape.optionals.insert(name.clone());
          shape.order.push(name.clone());
        }
      }
    }
  }

  fn nested_normalize(&mut self, ty: &Type, siblings: Option<&[Type]>) {
    self.nested(|symbols| {
      symbols.normalize(ty, siblings);
      Some(())
    });
  }

  /// The types in a literal and the names of its properties.
  fn literal_parts(&self, scope: usize) -> Vec<(Option<Atom>, Type)> {
    let Some(shape) = self.inference.shapes.get(&scope) else {
      return vec![];
    };
    let is_list = shape.is_list();
    let fields = shape.names.iter().filter_map(|(name, field)| match field {
      Field::Known(Some(ty)) => Some(((!is_list).then(|| name.clone()), ty.clone())),
      _ => None,
    });
    let element = shape.element.iter().flatten().map(|ty| (None, ty.clone()));
    let tail = shape.tail.iter().flat_map(|tail| tail.ends.iter().chain([&tail.rest]));
    let tail = tail.flatten().map(|ty| (None, ty.clone()));
    fields.chain(element).chain(tail).collect()
  }

  /// The union of the results of an expression or a function. TypeScript leaves out each type that belongs to another one.
  pub(super) fn union_of_results(&mut self, types: impl IntoIterator<Item = Option<Type>>) -> Option<Type> {
    let ty = Type::union_of_results(types)?;
    let members = ty.members();
    let is_object = |ty: &Type| {
      matches!(
        ty,
        Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::NonPrimitive | Type::Object(_)
      )
    };
    let count = members.iter().filter(|ty| is_object(ty)).count();
    if members.len() < 2 || members.len() > MAX_ALTERNATIVES || count == 0 {
      return Some(ty);
    }
    let has_empty = members
      .iter()
      .any(|ty| matches!(ty, Type::Object(scope) if self.is_empty_object(*scope)));
    if count < 2 && !has_empty {
      return Some(ty);
    }
    let mut members = members.to_vec();
    self.mark_compared(&members, false);
    let mut index = members.len();
    while index > 0 {
      index -= 1;
      let source = members[index].clone();
      if !has_empty && !is_object(&source) {
        continue;
      }
      let mut others = (0..members.len()).filter(|other| *other != index);
      if others.any(|other| self.is_replaced(&source, &members[other].clone())) {
        members.remove(index);
      }
    }
    Some(Type::from_members(members))
  }

  /// Remember the functions in these types that TypeScript compares with each other, e.g. for `[() => 1, () => 2]`. In the
  /// arguments of a call, the first function also tells what a later one is for, e.g. for `f(() => 1, () => 2)`.
  pub(super) fn mark_compared(&mut self, types: &[Type], is_call: bool) {
    let mut first: Vec<usize> = vec![];
    let mut result = None;
    let mut is_marked = false;
    let mut compared = vec![];
    for ty in types {
      let functions = ty.members().iter().filter_map(|ty| match ty {
        Type::Function(function) => Some(*function),
        _ => None,
      });
      let functions: Vec<_> = functions.collect();
      if functions.is_empty() {
        continue;
      }
      compared.extend(functions.iter().copied());
      if first.is_empty() {
        first = functions;
        continue;
      }
      if !is_marked {
        is_marked = true;
        for function in &first {
          self.mark_compared_function(*function, None);
        }
        result = if is_call { self.return_type(first[0]) } else { None };
      }
      for function in functions {
        self.mark_compared_function(function, result.clone());
      }
    }
    if is_marked {
      // The functions that they return are also compared.
      let results = compared.into_iter().map(|function| self.return_type(function));
      let results: Vec<_> = results.flatten().collect();
      if results.iter().filter(|ty| has_function(ty)).count() > 1 {
        self.nested(|symbols| {
          symbols.mark_compared(&results, is_call);
          Some(())
        });
      }
    }
    // The members of literals with the same name belong together, and so do the elements of arrays.
    let mut members: BTreeMap<Option<Atom>, Vec<Type>> = BTreeMap::new();
    for ty in types.iter().flat_map(|ty| ty.members()) {
      let Some(shape) = self
        .literal_scope(ty)
        .and_then(|scope| self.inference.shapes.get(&scope))
      else {
        continue;
      };
      if shape.is_list() {
        if let Some(Some(ty)) = &shape.element {
          members.entry(None).or_default().push(ty.clone());
        }
        continue;
      }
      for (name, field) in &shape.names {
        if let Field::Known(Some(ty)) = field {
          members.entry(Some(name.clone())).or_default().push(ty.clone());
        }
      }
    }
    for types in members.into_values().filter(|types| types.len() > 1) {
      self.nested(|symbols| {
        symbols.mark_compared(&types, is_call);
        Some(())
      });
    }
  }

  /// A comparison with a function type needs the results of the functions in a type, unless every result is possible.
  pub(super) fn compare_results(&mut self, ty: &Type, target: &Type) {
    for ty in ty.members() {
      if let Type::Function(function) = ty {
        let Some(signatures) = self.signatures_of(&target.without_nullish(), SignatureKind::Call) else {
          continue;
        };
        for signature in signatures {
          let result = self.return_type(signature);
          if !result.is_some_and(|result| result.is_any() || result.is_same(&Type::fixed(Literal::Void))) {
            self.mark_compared_function(*function, None);
          }
        }
        continue;
      }
      let shape = self
        .literal_scope(ty)
        .and_then(|scope| self.inference.shapes.get(&scope));
      let Some(shape) = shape.filter(|shape| !shape.is_list()) else {
        continue;
      };
      let members = shape.names.iter().filter_map(|(name, field)| match field {
        Field::Known(Some(ty)) => Some((name.clone(), ty.clone())),
        _ => None,
      });
      for (name, ty) in members.collect::<Vec<_>>() {
        if ty
          .members()
          .iter()
          .any(|ty| matches!(ty, Type::Function(_) | Type::Object(_)))
          && let Type::Object(_) = target
          && let Some(target) = self.member(target, &name)
        {
          self.nested(|symbols| {
            symbols.compare_results(&ty, &target);
            Some(())
          });
        }
      }
    }
  }

  pub(super) fn mark_compared_function(&mut self, function: usize, result: Option<Type>) {
    let signature = &self.inference.functions[function];
    if signature.annotation.is_none()
      && let Some(body) = signature.body
      && self.is_waiting_for_call(body.address())
    {
      let is_asked = self.inference.asked_functions.contains(&body.address());
      let result = result.filter(|_| !is_asked);
      let (block, address) = (signature.block, body.address());
      if !self.inference.compared_functions.contains_key(&address) {
        self.inference.decide_result(address, result.clone());
        self.ask_returned_functions(block, body, result.as_ref(), &[]);
      }
    }
  }

  /// Whether a type adds nothing to a union with another one.
  fn is_replaced(&mut self, source: &Type, target: &Type) -> bool {
    if let (Some(source), Type::Object(target)) = (self.literal_scope(source), target) {
      // An object literal with other properties stays.
      let names = self
        .inference
        .shapes
        .get(&source)
        .map(|shape| shape.names.keys().cloned().collect::<Vec<_>>());
      let scopes = self.lineage(*target);
      let is_known = |name: &Atom| {
        scopes.iter().any(|scope| {
          let shape = self.inference.shapes.get(scope);
          shape.is_some_and(|shape| shape.names.contains_key(name) || !shape.indexes.is_empty() || shape.is_open)
        })
      };
      if !names.is_some_and(|names| names.iter().all(is_known)) {
        return false;
      }
    }
    if self
      .literal_scope(target)
      .is_some_and(|scope| self.is_empty_object(scope))
      && !matches!(source, Type::Object(scope) if self.is_empty_object(*scope))
    {
      return false;
    }
    let class = |symbols: &Self, ty: &Type| match ty {
      Type::Object(scope) => symbols
        .inference
        .shapes
        .get(scope)
        .is_some_and(|shape| shape.is_instance),
      _ => false,
    };
    self.is_related(Relation::StrictSubtype, source, target) == Some(true)
      && (!class(self, source) || !class(self, target) || self.is_derived(source, target) == Some(true))
  }

  /// Whether the place for a template literal keeps its texts.
  pub(super) fn keeps_templates(&mut self, expected: &Type) -> bool {
    expected.members().iter().any(|ty| match ty {
      Type::Literal(value, _) => value.is_string(),
      ty if let Some(id) = ty.as_parameter() => self.constraint_or_unknown(id).is_some_and(|constraint| {
        constraint.members().iter().any(|ty| match ty.plain() {
          Type::Literal(value, _) => value.is_string(),
          ty => matches!(ty, Type::String | Type::Template(_)),
        })
      }),
      ty => matches!(ty, Type::Template(_)),
    })
  }

  /// Whether the place for a value keeps the type of a literal. A type parameter keeps the ones that its constraint names,
  /// e.g. a string for `T extends string`.
  pub(super) fn is_literal_of(&mut self, ty: &Type, expected: &Type) -> bool {
    let members = ty.members().to_vec();
    !members.is_empty() && members.iter().all(|ty| self.keeps_literal(ty, expected))
  }

  fn keeps_literal(&mut self, ty: &Type, expected: &Type) -> bool {
    if !matches!(ty, Type::Literal(..) | Type::Template(_) | Type::Unique(_)) {
      return false;
    }
    expected.members().iter().any(|expected| match (ty, expected.plain()) {
      (_, Type::Branded(..) | Type::Parameter(_) | Type::Spread(_)) => {
        let constraint = match expected.plain() {
          Type::Spread(id) => self.spread_constraint(id),
          ty => ty.as_parameter().and_then(|id| self.constraint_or_unknown(id)),
        };
        if constraint.is_none()
          && let Some(id) = expected.as_parameter()
          && let Some((_, Some(constraint))) = self.inference.call_constraints.get(id)
          && is_key_type(constraint)
        {
          return !matches!(ty, Type::Literal(value, _) if !value.is_string() && !value.is_number());
        }
        constraint.is_some_and(|constraint| {
          let has_kind = constraint
            .members()
            .iter()
            .any(|constraint| match (ty, constraint.plain()) {
              (Type::Literal(value, _), Type::BigInt) => matches!(value, Literal::BigInt(_)),
              (Type::Literal(value, _), Type::Number | Type::Enum(_)) => value.is_number(),
              (Type::Literal(value, _), Type::String) => value.is_string(),
              (Type::Template(_), Type::String) => true,
              (Type::Unique(_), Type::Symbol) => true,
              _ => false,
            });
          has_kind || self.keeps_literal(ty, &constraint)
        })
      }
      (Type::Literal(a, _), Type::Literal(b, _)) => {
        std::mem::discriminant(a) == std::mem::discriminant(b) || a.is_number() && b.is_number()
      }
      (Type::Literal(value, _), Type::Template(_)) => value.is_string(),
      (Type::Literal(_, origin), Type::Enum(owner)) => origin.owner() == Some(*owner),
      (Type::Template(_), Type::Literal(value, _)) => value.is_string(),
      (Type::Template(_), Type::Template(_)) => true,
      (Type::Unique(_), Type::Unique(_)) => true,
      _ => false,
    })
  }

  /// The type of a value with a single literal type that a function returns to a place. Several ones stay, but a variable
  /// that can change still makes them wider.
  pub(super) fn returned_literal_type(&mut self, ty: Type, expected: Option<&Type>) -> Type {
    if !ty.is_unit() {
      return ty;
    }
    let is_kept = expected.is_some_and(|expected| self.is_literal_of(&ty, expected));
    if is_kept { ty.fix() } else { ty.widen().fix() }
  }
}
