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
//! Whether TypeScript reads the results of the functions in a list while it still looks for the type arguments of a call.
//!
//! For `f<const T>(x: T)`, the place of a list is the list itself. So the function in `f([() => 1])` keeps its literal type. For an
//! intersection such as `T & object`, TypeScript compares the members of the list with the ones of all types. If one of these
//! is a list that no code can change, it needs the result of the function before it knows the place, and `() => 1` becomes
//! `() => number`.

use swc_ecma_ast::*;

use super::annotations::without_parens;
use super::declarations::{FunctionBody, Shape};
use super::facts::is_primitive;
use super::signatures::SignatureKind;
use super::types::Type;
use crate::symbols::Symbols;

/// How many members a type of a place can have.
const MAX_ALTERNATIVES: usize = 32;

/// What a member of an intersection says about a list.
pub(super) enum PlacePart {
  /// It accepts each list, and does not change the intersection.
  Any,
  /// It has the elements of the list.
  Copy(CopiedList),
  /// It has the list as an element, e.g. `T[]`, or the elements of the list.
  List(Type),
  /// It accepts no list, e.g. `number`.
  NoList,
  /// It accepts each list.
  Object,
  /// Any other type.
  Other(Type),
}

/// A type with the elements of the list for a type parameter, e.g. `T` or `Partial<T>`.
#[derive(Default)]
pub(super) struct CopiedList {
  /// Whether it is `NoInfer<T>`.
  pub is_blocked: bool,
  /// Whether the type parameter is one such as `const T`.
  pub is_const: bool,
  /// Whether it is a mapped type.
  pub is_mapped: bool,
  pub is_optional: bool,
  /// Whether it is a type such as `Pick<T, keyof T>`.
  pub is_pick: bool,
  pub is_readonly: bool,
  pub name: Id,
}

impl PlacePart {
  /// Whether two members of an intersection are the same type for a list.
  fn is_same(&self, other: &Self) -> bool {
    match (self, other) {
      (Self::Any, Self::Any) | (Self::NoList, Self::NoList) | (Self::Object, Self::Object) => true,
      (Self::Copy(first), Self::Copy(second)) => {
        let key = |copy: &CopiedList| (copy.is_blocked, copy.is_optional, copy.is_pick, copy.is_readonly);
        first.name == second.name && key(first) == key(second)
      }
      (Self::List(first), Self::List(second)) | (Self::Other(first), Self::Other(second)) => first.is_same(second),
      _ => false,
    }
  }
}

/// Whether a list in this place is a tuple, so that each element keeps its own type.
fn is_tuple_place(parts: &[PlacePart]) -> bool {
  let mut mapped = 0;
  for part in parts {
    match part {
      PlacePart::Copy(copy) if copy.is_const => return true,
      PlacePart::Copy(copy) if copy.is_pick => return false,
      PlacePart::Copy(copy) if copy.is_mapped => mapped += 1,
      PlacePart::List(_) | PlacePart::Other(_) => return false,
      _ => {}
    }
  }
  mapped == 1
}

/// When TypeScript needs the results of the functions in a list.
pub(super) enum ListResults {
  /// Only after the call has its type arguments.
  Later,
  Now,
  /// Now, and an element of the list has this place.
  Placed(Type),
}

/// The parts of the intersections in a type, for each member of its unions.
fn alternatives(ty: &TsType) -> Option<Vec<Vec<&TsType>>> {
  match without_parens(ty) {
    TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty)) => {
      let mut all: Vec<Vec<&TsType>> = vec![vec![]];
      for ty in &ty.types {
        let parts = alternatives(ty)?;
        let combined = all
          .iter()
          .flat_map(|known| parts.iter().map(|parts| [known.as_slice(), parts].concat()));
        all = combined.collect();
        if all.len() > MAX_ALTERNATIVES {
          return None;
        }
      }
      Some(all)
    }
    TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(ty)) => {
      let types = ty.types.iter().map(|ty| alternatives(ty));
      let types: Vec<_> = types.collect::<Option<_>>()?;
      Some(types.concat()).filter(|all| all.len() <= MAX_ALTERNATIVES)
    }
    ty => Some(vec![vec![ty]]),
  }
}

impl<'a> Symbols<'a> {
  /// When something needs the results of the functions in a list. In the scope, the type parameters with these names stand for
  /// themselves. There is no result if other rules decide.
  pub(super) fn results_of_list(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    names: &[Id],
    count: usize,
  ) -> Option<ListResults> {
    let alternatives = alternatives(annotation)?;
    if alternatives.len() == 1 && alternatives[0].len() == 1 {
      return None;
    }
    let mut places = vec![];
    for parts in alternatives {
      let parts = parts.into_iter().map(|ty| self.place_part(scope, ty, names));
      places.push(parts.collect::<Option<Vec<_>>>()?);
    }
    let has_mutable_list = places.iter().flatten().any(|part| match part {
      PlacePart::List(ty) | PlacePart::Other(ty) => self.is_mutable_list(ty),
      _ => false,
    });
    for part in places.iter_mut().flatten() {
      if let PlacePart::Copy(copy) = part {
        // The list for a type parameter such as `const T` cannot change.
        copy.is_const = self.inference.const_params.contains(&copy.name);
        copy.is_readonly |= copy.is_const && !has_mutable_list && !self.has_mutable_lists(&copy.name);
      }
    }
    for parts in &mut places {
      let mut own: Vec<PlacePart> = vec![];
      for part in parts.drain(..) {
        if !own.iter().any(|other| other.is_same(&part)) {
          own.push(part);
        }
      }
      // `T & object` is `T` if the constraint of `T` says so.
      let is_object = own.iter().any(|part| match part {
        PlacePart::Copy(copy) if !copy.is_mapped => self.constraint_or_unknown(&copy.name) == Some(Type::NonPrimitive),
        _ => false,
      });
      own.retain(|part| !matches!(part, PlacePart::Any) && !(is_object && matches!(part, PlacePart::Object)));
      *parts = own;
    }
    // Such an intersection accepts no list.
    places.retain(|parts| !parts.iter().any(|part| matches!(part, PlacePart::NoList)));
    let is_list = |part: &PlacePart| matches!(part, PlacePart::List(_));
    let is_copy = |part: &PlacePart| matches!(part, PlacePart::Copy(_));
    // The elements of an array are always compared with each other.
    if count > 1 && (places.iter().flatten().any(is_list) || !places.iter().any(|parts| is_tuple_place(parts))) {
      return None;
    }
    let mut functions = vec![];
    for parts in &places {
      let list = parts.iter().find_map(|part| match part {
        PlacePart::Other(ty) if self.has_functions(ty) => Some(self.element(ty)),
        _ => None,
      });
      if list.is_some() && !parts.iter().any(is_copy) {
        return None;
      }
      functions.extend(list.flatten());
    }
    // One type is enough for the whole list, and TypeScript looks at the simple ones first.
    let is_mixed = |parts: &Vec<PlacePart>| parts.iter().any(is_list) && parts.iter().any(is_copy);
    let has_mixed = places.iter().any(is_mixed);
    // `NoInfer<T>` only counts next to the same type.
    let has_blocked = |part: &PlacePart| matches!(part, PlacePart::Copy(copy) if copy.is_blocked);
    let is_blocked = places.iter().all(|parts| parts.iter().any(has_blocked));
    let is_simple = |parts: &Vec<PlacePart>| match parts.as_slice() {
      [PlacePart::List(_)] => true,
      [PlacePart::Copy(copy)] => (!copy.is_blocked || is_blocked) && !(copy.is_pick && copy.is_readonly),
      [] | [PlacePart::Object] => !has_mixed,
      [PlacePart::Other(ty)] => !has_mixed && self.element(ty) == Some(Type::Unknown),
      _ => false,
    };
    if places.iter().any(is_simple) {
      return Some(ListResults::Later);
    }
    if !functions.is_empty() {
      return Some(ListResults::Placed(functions.remove(0)));
    }
    let mut has_later = false;
    let mut has_now = false;
    for parts in places.iter().filter(|parts| parts.iter().any(is_copy)) {
      if parts.iter().any(is_list) {
        // The type parameter is the list and an element of it.
        return None;
      }
      let is_fixed = |part: &PlacePart| matches!(part, PlacePart::Copy(copy) if copy.is_readonly);
      if parts.iter().any(is_fixed) {
        has_now = true;
      } else {
        has_later = true;
      }
    }
    if has_later {
      Some(ListResults::Later)
    } else {
      has_now.then_some(ListResults::Now)
    }
  }

  /// Whether a type is a list of functions, which ask the ones of an argument for their results.
  fn has_functions(&mut self, ty: &Type) -> bool {
    let element = self.element(ty);
    let signatures = element.and_then(|ty| self.signatures_of(&ty, SignatureKind::Call));
    signatures.is_some_and(|signatures| !signatures.is_empty())
  }

  /// Whether a member of a type is a list that code can change, next to other types.
  pub(super) fn has_mutable_part(&mut self, scope: usize, annotation: &'a TsType) -> bool {
    let Some(alternatives) = alternatives(annotation) else {
      return false;
    };
    let mut parts = alternatives.into_iter().filter(|parts| parts.len() > 1).flatten();
    parts.any(|part| self.type_of(scope, part).is_some_and(|ty| self.is_mutable_list(&ty)))
  }

  /// Decides about the results of the functions in a list. Without a place, either something needs them now, or nothing does
  /// before the call has its type arguments.
  pub(super) fn settle_list(&mut self, block: usize, expr: &'a Expr, is_needed: bool) {
    let body = match expr.unwrap_parens() {
      Expr::Array(array) => {
        for element in array.elems.iter().flatten() {
          self.settle_list(block, &element.expr, is_needed);
        }
        return;
      }
      Expr::Object(object) => {
        for prop in &object.props {
          if let PropOrSpread::Prop(prop) = prop
            && let Prop::KeyValue(pair) = &**prop
          {
            self.settle_list(block, &pair.value, is_needed);
          }
        }
        return;
      }
      Expr::Arrow(arrow) => FunctionBody::Arrow(arrow),
      Expr::Fn(function) => FunctionBody::Function(&function.function),
      _ => return,
    };
    let address = body.address();
    if body.return_type().is_some() || self.inference.compared_functions.contains_key(&address) {
      return;
    }
    if is_needed {
      self.inference.decide_result(address, None);
      self.ask_returned_functions(block, body, None, &[]);
    } else {
      self.inference.settled_functions.insert(address);
    }
  }

  fn place_part(&mut self, scope: usize, annotation: &'a TsType, names: &[Id]) -> Option<PlacePart> {
    if let Some(mapping) = self.mapping_of(scope, annotation, names) {
      return Some(mapping.place_part());
    }
    let Some(ty) = self.type_of(scope, annotation) else {
      // A function is no place for a list. Nothing tells enough about the other types.
      return matches!(without_parens(annotation), TsType::TsFnOrConstructorType(_)).then_some(PlacePart::NoList);
    };
    let plain = self.without_barrier(ty.clone());
    let shapes = &self.inference.shapes;
    let is_list = matches!(&plain, Type::Object(scope) if shapes.get(scope).is_some_and(Shape::is_list));
    let is_open = self.parameters_of(&plain).iter().any(|name| names.contains(name));
    match &plain {
      Type::Parameter(name) if names.contains(name) => Some(PlacePart::Copy(CopiedList {
        is_blocked: plain != ty,
        name: name.clone(),
        ..Default::default()
      })),
      Type::Any | Type::Unknown => Some(PlacePart::Any),
      Type::NonPrimitive => Some(PlacePart::Object),
      Type::Object(scope) if self.is_anonymous_empty_object(*scope) => Some(PlacePart::Any),
      _ if is_open && is_list => Some(PlacePart::List(plain)),
      Type::Function(_) => Some(PlacePart::NoList),
      Type::Library(_) if is_open => None,
      ty if is_primitive(ty) || ty.is_nullish() => Some(PlacePart::NoList),
      _ => Some(PlacePart::Other(plain)),
    }
  }
}
