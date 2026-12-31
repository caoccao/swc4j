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

//! Finds out what the type parameters in a type stand for when another type takes its place, e.g. `V` in
//! `Map<1, 2> extends Map<1, infer V>`, or `T` for the argument of a call.
//!
//! This follows the inference of TypeScript. It compares types and not their source, so that an alias, an interface or a
//! function in the declaration does not matter. Each match adds a candidate. A parameter of a function adds one in the
//! other direction, and a less specific match only counts without a better one.

use std::collections::{BTreeSet, HashMap, HashSet};

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::annotations::without_parens;
use super::arguments::parts_of;
use super::declarations::{Base, Field, Kind, Parameter, Property, Shape, Signature, TypeName};
use super::flow::address;
use super::indexes::Indexes;
use super::lists::{Element, ElementKind, Part};
use super::relations::{all, any};
use super::signatures::SignatureKind;
use super::substitution::{Depths, WaitingType, WaitingValue};
use super::templates::{Template, parts};
use super::types::{Literal, MAX_TYPES, Type, UniqueSymbol, is_numeric, name_type};
use crate::symbols::Symbols;

/// How specific a match is. The lowest number counts.
type Priority = u16;
/// A type parameter that is a member of a union or an intersection.
const NAKED: Priority = 1;
/// The elements in front of an optional one.
const SPECULATIVE: Priority = 2;
/// The object that a mapped type such as `Readonly<T>` copies.
const MAPPED: Priority = 8;
/// The keys of a mapped type.
const KEYS: Priority = 32;
/// The object with a key, for `keyof T`.
const KEY_OF: Priority = 256;

/// A type that a match gives a type parameter.
#[derive(Clone)]
pub(super) struct Candidate {
  /// Whether it is a part of one member of a union. TypeScript looks at the members in the order in which it has created
  /// their types.
  pub is_alternative: bool,
  /// Whether it comes from a parameter of a function, so that the type parameter can only be a part of it.
  pub is_argument: bool,
  /// Whether it is the argument of a declaration that can also use it for the parameters of functions.
  is_unclear: bool,
  /// Whether the parameter has exactly this type, not a part of it.
  pub is_whole: bool,
  priority: Priority,
  pub ty: Option<Type>,
}

impl Candidate {
  /// Whether it is an object with a key for `keyof T`. The type argument has all of these keys.
  pub fn is_key_owner(&self) -> bool {
    self.priority & KEY_OF != 0
  }
}

/// The type parameters that something looks for, and what it has found.
pub(super) struct Candidates {
  /// Whether the current source and the current target contain themselves.
  endless: (bool, bool),
  /// The type parameters whose types cannot change anymore.
  fixed: HashMap<Id, Option<Type>>,
  found: HashMap<Id, Vec<Candidate>>,
  /// The generic functions in the arguments of a call with the types of their places, unless these are not known.
  instantiated: HashMap<usize, Option<usize>>,
  /// Whether the arguments of a call are the source. The types of their parameters can depend on the result.
  pub is_call: bool,
  is_alternative: bool,
  is_argument: bool,
  /// Whether a method is around the type, whose parameters TypeScript compares in both directions.
  is_method: bool,
  /// Whether the union of the current parameter also has `undefined`.
  is_optional: bool,
  is_unclear: bool,
  /// Whether the annotation is the only member that is left of a union. TypeScript then does not look for the same parts of
  /// two intersections.
  is_union_member: bool,
  /// Whether one of the last matches is not known.
  is_unknown: bool,
  /// The best priority of the last matches.
  last: Priority,
  names: Vec<Id>,
  /// The objects around the current match.
  nested: Vec<(usize, usize)>,
  priority: Priority,
  /// Whether the result of a call can be a function.
  pub returns_function: bool,
  /// The type parameters that the type of the current parameter of a call can be itself. Its arguments get wider types then.
  pub top: Option<Vec<Id>>,
  /// The scope of the annotation.
  scope: usize,
  visited: HashSet<(usize, usize)>,
}

impl Candidates {
  pub fn new(names: Vec<Id>, is_call: bool) -> Self {
    Self {
      endless: (false, false),
      fixed: HashMap::new(),
      found: HashMap::new(),
      instantiated: HashMap::new(),
      is_call,
      is_alternative: false,
      is_argument: false,
      is_method: false,
      is_optional: false,
      is_unclear: false,
      is_union_member: false,
      is_unknown: false,
      last: Priority::MAX,
      names,
      nested: vec![],
      priority: 0,
      returns_function: true,
      scope: 0,
      top: None,
      visited: HashSet::new(),
    }
  }

  fn add(&mut self, name: &Id, ty: Option<Type>, is_whole: bool) {
    let is_whole = self.top.as_ref().map_or(is_whole, |names| names.contains(name));
    self.last = self.last.min(self.priority);
    if self.fixed.contains_key(name) {
      return;
    }
    self.is_unknown |= ty.is_none();
    self.found.entry(name.clone()).or_default().push(Candidate {
      is_alternative: self.is_alternative,
      is_argument: self.is_argument && !self.is_method,
      is_unclear: self.is_unclear,
      is_whole,
      priority: self.priority,
      ty,
    });
  }

  /// Add the type of an argument that something else has found.
  pub fn add_known(&mut self, name: &Id, ty: Option<Type>) {
    self.add(name, ty, false);
  }

  /// Remove the candidates that say nothing.
  pub fn remove_never(&mut self) {
    for candidates in self.found.values_mut() {
      candidates.retain(|candidate| !candidate.ty.as_ref().is_some_and(Type::is_never));
    }
  }

  /// All candidates of a type parameter.
  pub fn candidates(&self, name: &Id) -> &[Candidate] {
    self.found.get(name).map_or(&[], Vec::as_slice)
  }

  /// The best candidates of a type parameter.
  pub fn best(&self, name: &Id) -> Vec<Candidate> {
    let candidates = self.candidates(name);
    let best = candidates.iter().map(|candidate| candidate.priority).min();
    let best = candidates.iter().filter(|candidate| Some(candidate.priority) == best);
    let mut candidates: Vec<_> = best.cloned().collect();
    let is_unclear = candidates.iter().any(|candidate| candidate.is_unclear);
    if is_unclear && candidates.windows(2).any(|pair| pair[0].ty != pair[1].ty) {
      // They only belong together if all of them have the same direction.
      candidates.iter_mut().for_each(|candidate| candidate.ty = None);
    }
    candidates
  }

  /// The type of a type parameter if it cannot change anymore.
  pub fn fixed(&self, name: &Id) -> Option<Option<Type>> {
    self.fixed.get(name).cloned()
  }

  pub fn fix(&mut self, name: &Id, ty: Option<Type>) {
    self.fixed.entry(name.clone()).or_insert(ty);
  }

  pub fn has_candidates(&self) -> bool {
    self.found.values().any(|candidates| !candidates.is_empty())
  }

  pub fn instantiate(&mut self, function: usize, applied: Option<usize>) {
    self.instantiated.insert(function, applied);
  }
}

/// The type parameters that the types have.
#[derive(Default)]
pub(crate) struct ParameterNames {
  /// The types that are being read, from the outer ones to the inner ones.
  current: Vec<Type>,
  /// The outermost one that a part contains again.
  first: usize,
  known: HashMap<Type, Vec<Id>>,
}

/// All names in a type or a member.
pub(crate) struct Names(BTreeSet<Id>);

impl Visit for Names {
  fn visit_ident(&mut self, id: &Ident) {
    self.0.insert(id.to_id());
  }
}

/// An element of a tuple type. A type parameter after `...` stands for several of them.
fn is_spread(element: &Element) -> bool {
  element.kind == ElementKind::Rest && matches!(element.ty, Some(Type::Spread(_)))
}

/// Whether a type belongs to several rest elements, one of which is a type parameter. Nothing tells where each of them ends.
fn has_spread(ty: &Type) -> bool {
  ty.members().iter().any(|ty| matches!(ty, Type::Spread(_)))
}

fn is_rest(element: &Element) -> bool {
  element.kind == ElementKind::Rest
}

/// The number of elements before the first one that stands for any number of them.
fn fixed_start(elements: &[Element]) -> usize {
  elements.iter().position(is_rest).unwrap_or(elements.len())
}

/// The number of elements after the last one that stands for any number of them. Like TypeScript, this also counts optional
/// ones.
fn fixed_end(elements: &[Element]) -> usize {
  elements.iter().rev().take_while(|element| !is_rest(element)).count()
}

impl<'a> Symbols<'a> {
  /// Match a type with an annotation. In its scope, the type parameters stand for themselves.
  pub(super) fn infer(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    ty: Option<&Type>,
    is_whole: bool,
    found: &mut Candidates,
  ) {
    found.visited.clear();
    found.scope = scope;
    self.match_annotation(scope, annotation, ty, is_whole, found);
  }

  /// The same for a type in which the type parameters stand for themselves.
  pub(super) fn infer_type(&mut self, ty: Option<&Type>, target: &Type, is_whole: bool, found: &mut Candidates) {
    found.visited.clear();
    self.match_types(ty, target, is_whole, found);
  }

  fn match_annotation(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    ty: Option<&Type>,
    is_whole: bool,
    found: &mut Candidates,
  ) {
    let is_union_member = std::mem::take(&mut found.is_union_member);
    let names = self.names_in(scope, annotation, found);
    if names.is_empty() {
      return;
    }
    if self.type_of(scope, annotation).is_some() {
      return self.match_known_annotation(scope, annotation, false, ty, is_whole, found);
    }
    if !is_union_member
      && matches!(annotation, TsType::TsUnionOrIntersectionType(_))
      && let Some(target) = self.open_target(scope, annotation)
    {
      return self.match_types(ty, &target, is_whole, found);
    }
    // Some parts can still tell something.
    match (annotation, ty) {
      (TsType::TsParenthesizedType(inner), ty) => {
        found.is_union_member = is_union_member;
        self.match_annotation(scope, &inner.type_ann, ty, is_whole, found);
      }
      (TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)), Some(ty))
        if let [rest] = union
          .types
          .iter()
          .filter(|ty| !is_nullish(ty))
          .collect::<Vec<_>>()
          .as_slice() =>
      {
        let count = ty.members().iter().filter(|ty| ty.is_nullish()).count();
        found.is_union_member = count + 1 == union.types.len();
        let others = ty.without_nullish().unchecked();
        self.match_rest(scope, rest, ty, &others, is_whole, found);
      }
      (
        TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(id),
          type_params: Some(args),
          ..
        }),
        Some(ty),
      ) if let Some(types) = self.origin_arguments(ty, id, args.params.len()) => {
        for (arg, ty) in args.params.iter().zip(types) {
          self.match_annotation(scope, arg, ty.as_ref(), false, found);
        }
      }
      (TsType::TsMappedType(mapped), Some(ty))
        if mapped.name_type.is_none()
          && let Some(keys) = mapped.type_param.constraint.as_deref()
          && matches!(self.type_of(scope, keys), Some(Type::Parameter(_))) =>
      {
        let types = self.record_arguments(ty);
        let priority = std::mem::replace(&mut found.priority, KEYS);
        self.match_annotation(scope, keys, types.0.as_ref(), false, found);
        found.priority = priority;
        if let Some(value) = &mapped.type_ann {
          self.match_annotation(scope, value, types.1.as_ref(), false, found);
        }
      }
      (TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(intersection)), Some(ty)) => {
        found.is_union_member = is_union_member;
        self.infer_intersection(scope, &intersection.types, ty, is_whole, found);
      }
      (
        TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(id),
          type_params: Some(args),
          ..
        }),
        Some(ty),
      ) if id.sym == "Record"
        && self.is_unresolved(id)
        && self.is_global_type(scope, &id.sym)
        && let [keys, value] = args.params.as_slice() =>
      {
        let (key, value) = (&**keys, &**value);
        let types = self.record_arguments(ty);
        let priority = std::mem::replace(&mut found.priority, KEYS);
        self.match_annotation(scope, key, types.0.as_ref(), false, found);
        found.priority = priority;
        self.match_annotation(scope, value, types.1.as_ref(), false, found);
      }
      (
        TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(id),
          ..
        }),
        _,
      ) if id.sym == "Omit" && self.is_unresolved(id) && self.is_global_type(scope, &id.sym) => {
        // No value tells anything about the other keys of an object.
      }
      (TsType::TsTypeOperator(operator), Some(ty)) if operator.op == TsTypeOperatorOp::KeyOf => {
        // Only literals and `string` tell something about the object.
        let is_literal = !ty.is_never() && (*ty == Type::boolean() || ty.members().iter().all(Type::is_unit));
        let keys = if is_literal {
          std::slice::from_ref(ty)
        } else {
          ty.members()
        };
        for keys in keys
          .iter()
          .filter(|keys| is_literal || keys.is_unit() || keys.plain() == &Type::String)
        {
          let object = self.object_with_keys(keys);
          let priority = found.priority;
          found.priority |= KEY_OF;
          found.is_argument = !found.is_argument;
          self.match_annotation(scope, &operator.type_ann, Some(&object), false, found);
          found.is_argument = !found.is_argument;
          found.priority = priority;
        }
      }
      (annotation, Some(ty)) if let Some(mapping) = self.mapping_of(scope, annotation, &found.names) => {
        let priority = found.priority;
        if let Some(keys) = mapping.keys {
          let names = self.record_arguments(ty).0;
          found.priority = KEYS;
          self.match_annotation(scope, keys, names.as_ref(), false, found);
          found.priority = priority;
        }
        if mapping.is_blocked {
          return;
        }
        found.priority |= MAPPED;
        let is_alternative = found.is_alternative;
        found.is_alternative |= ty.members().len() > 1;
        for ty in ty.members() {
          match self.unmapped(ty, &mapping) {
            Some(Some(ty)) => found.add(&mapping.parameter, Some(ty), false),
            Some(None) => {}
            None => found.add(&mapping.parameter, None, false),
          }
        }
        found.is_alternative = is_alternative;
        found.priority = priority;
      }
      // A value tells nothing about the object that has it as a member, e.g. for `T[0]`.
      (TsType::TsIndexedAccessType(access), _)
        if matches!(self.type_of(scope, &access.obj_type), Some(Type::Parameter(_)))
          && self.names_in(scope, &*access.index_type, found).is_empty() => {}
      _ => names.iter().for_each(|name| found.add(name, None, is_whole)),
    }
  }

  /// Match an annotation with the types that the other members of its union leave. If there are none, all of them are a less
  /// specific match.
  fn match_rest(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    ty: &Type,
    rest: &Type,
    is_whole: bool,
    found: &mut Candidates,
  ) {
    let priority = found.priority;
    let is_exhausted = rest.is_never() && !ty.is_never();
    if is_exhausted {
      found.priority |= NAKED;
    }
    let ty = if is_exhausted { ty } else { rest };
    self.match_annotation(scope, annotation, Some(ty), is_whole, found);
    found.priority = priority;
  }

  /// The same as `infer` for an optional parameter, whose type is a union with `undefined`.
  pub(super) fn infer_optional(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    ty: &Type,
    rest: &Type,
    found: &mut Candidates,
  ) {
    found.visited.clear();
    found.scope = scope;
    if ty.members().iter().all(Type::is_nullish) && self.type_of(scope, annotation).is_some() {
      return self.match_known_annotation(scope, annotation, true, Some(ty), true, found);
    }
    found.is_optional = self
      .open_target(scope, annotation)
      .is_some_and(|ty| ty.members().len() > 1);
    self.match_rest(scope, annotation, ty, rest, true, found);
    found.is_optional = false;
  }

  /// The object that TypeScript sees in keys such as `"a" | "b"`.
  fn object_with_keys(&mut self, keys: &Type) -> Type {
    let mut shape = Shape::object();
    for key in keys.members() {
      if let Type::Literal(Literal::String(name), _) = key {
        shape.names.insert(name.clone(), Field::Known(Some(Type::Any)));
      }
    }
    if keys.has(&Type::String) {
      let empty = self.shape(Shape::object());
      shape.indexes = Indexes::of_strings(Field::Known(Some(empty)));
    }
    self.shape(shape)
  }

  /// Match a type with an annotation whose own type is known, although the one of some parts is not, e.g. `Partial<T>[]`. What
  /// belongs to such a part is matched with its annotation. An optional type also has `undefined`.
  fn match_known_annotation(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    is_optional: bool,
    ty: Option<&Type>,
    is_whole: bool,
    found: &mut Candidates,
  ) {
    let mut parts = vec![];
    self.unknown_parts(scope, annotation, &found.names, &mut parts);
    // In this scope, a type parameter of its own stands for each part.
    let block = if parts.is_empty() {
      scope
    } else {
      self.type_scope(scope)
    };
    let mut names: Vec<Id> = vec![];
    for part in &parts {
      let name = (format!("\0{}", address(*part)).into(), Default::default());
      let ty = Some(Type::Parameter(Id::clone(&name)));
      self.inference.annotations.insert((block, address(*part)), ty);
      names.push(name);
    }
    let count = found.names.len();
    found.names.extend(names.iter().cloned());
    let target = self.type_of(block, annotation);
    match if is_optional { Type::optional(target) } else { target } {
      Some(target) => self.match_types(ty, &target, is_whole, found),
      None => names.iter().for_each(|name| found.add(name, None, false)),
    }
    found.names.truncate(count);
    let (priority, is_argument, is_alternative) = (found.priority, found.is_argument, found.is_alternative);
    for (name, part) in names.iter().zip(parts) {
      for candidate in found.found.remove(name).unwrap_or_default() {
        found.priority = candidate.priority;
        found.is_argument = candidate.is_argument;
        found.is_alternative = candidate.is_alternative;
        self.match_annotation(scope, part, candidate.ty.as_ref(), false, found);
      }
    }
    found.priority = priority;
    found.is_argument = is_argument;
    found.is_alternative = is_alternative;
  }

  /// The parts of a type that are not known, although the type is.
  pub(super) fn unknown_parts(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    names: &[Id],
    parts: &mut Vec<&'a TsType>,
  ) {
    let types: Vec<&'a TsType> = match annotation {
      TsType::TsArrayType(array) => vec![&array.elem_type],
      TsType::TsIndexedAccessType(access) => vec![&access.obj_type, &access.index_type],
      TsType::TsLitType(TsLitType {
        lit: TsLit::Tpl(template),
        ..
      }) => template.types.iter().map(|ty| &**ty).collect(),
      TsType::TsOptionalType(optional) => vec![&optional.type_ann],
      TsType::TsParenthesizedType(ty) => vec![&ty.type_ann],
      TsType::TsRestType(rest) => vec![&rest.type_ann],
      TsType::TsTupleType(tuple) => tuple.elem_types.iter().map(|element| &*element.ty).collect(),
      TsType::TsTypeOperator(operator) => vec![&operator.type_ann],
      TsType::TsTypeRef(TsTypeRef {
        type_params: Some(args),
        ..
      }) => args.params.iter().map(|ty| &**ty).collect(),
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty)) => {
        ty.types.iter().map(|ty| &**ty).collect()
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(ty)) => {
        ty.types.iter().map(|ty| &**ty).collect()
      }
      _ => return,
    };
    for ty in types {
      if !self.parameters_in(scope, ty).iter().any(|name| names.contains(name)) {
        continue;
      }
      let is_wrapper = matches!(ty, TsType::TsOptionalType(_) | TsType::TsRestType(_));
      if is_wrapper || self.type_of(scope, ty).is_some() {
        self.unknown_parts(scope, ty, names, parts);
      } else {
        parts.push(without_parens(ty));
      }
    }
  }

  /// Match a type with the one of a property or a parameter. An optional one also has the type `undefined`.
  fn match_declared(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    is_optional: bool,
    ty: Option<&Type>,
    found: &mut Candidates,
  ) {
    if !is_optional {
      return self.match_annotation(scope, annotation, ty, false, found);
    }
    if self.names_in(scope, annotation, found).is_empty() {
      return;
    }
    match self.type_of(scope, annotation) {
      Some(_) => self.match_known_annotation(scope, annotation, true, ty, false, found),
      None => {
        found.is_union_member = ty.is_some_and(|ty| ty.members().iter().any(Type::is_undefined));
        match ty {
          Some(ty) => self.match_rest(scope, annotation, ty, &ty.without(Type::is_undefined), false, found),
          None => self.match_annotation(scope, annotation, None, false, found),
        }
      }
    }
  }

  /// The arguments of a type that comes from the same generic alias.
  fn origin_arguments(&self, ty: &Type, alias: &Ident, count: usize) -> Option<Vec<Option<Type>>> {
    let Type::Object(scope) = ty.plain() else { return None };
    let origin = self.inference.shapes.get(scope)?.origin.as_ref()?;
    let is_global = origin.name.1 == Default::default() && self.is_unresolved(alias);
    let is_same = origin.name.0 == alias.sym && (is_global || origin.name.1 == alias.ctxt);
    (is_same && origin.args.len() == count).then(|| origin.args.clone())
  }

  /// A type parameter in an intersection gets the parts of the type that the other ones do not have.
  fn infer_intersection(
    &mut self,
    scope: usize,
    targets: &'a [Box<TsType>],
    ty: &Type,
    is_whole: bool,
    found: &mut Candidates,
  ) {
    let is_union_member = std::mem::take(&mut found.is_union_member);
    // The types of the parts, and whether each is a type parameter of the call.
    let mut left = vec![];
    for target in targets {
      let known = self.type_of(scope, target);
      let is_naked = matches!(&known, Some(Type::Parameter(name)) if found.names.contains(name));
      let has_names = is_naked || !self.names_in(scope, &**target, found).is_empty();
      left.push((&**target, known, is_naked, has_names));
    }
    let naked: Vec<_> = left.iter().filter(|(_, _, is_naked, _)| *is_naked).collect();
    if is_union_member && let [(target, ..)] = naked.as_slice() {
      let target: &'a TsType = target;
      let others: Vec<_> = left
        .iter()
        .filter(|(_, _, is_naked, has_names)| !is_naked && *has_names)
        .collect();
      for (target, ..) in others {
        self.match_annotation(scope, target, Some(ty), false, found);
      }
      let priority = found.priority;
      found.priority |= NAKED;
      self.match_annotation(scope, target, Some(ty), is_whole, found);
      found.priority = priority;
      return;
    }
    // Types that are the same on both sides tell nothing about the other ones. TypeScript does not look for them in an
    // intersection of ordinary objects.
    let is_object = |ty: &Option<Type>| {
      let ty = ty.as_ref().map(Type::plain);
      matches!(ty, Some(Type::Function(_) | Type::Library(_) | Type::Object(_)))
    };
    let mut source = Some(ty.clone());
    if ty.members().len() == 1 && !left.iter().all(|(_, known, ..)| is_object(known)) {
      let parts = match ty.plain() {
        Type::Object(scope) => self.parts(*scope).into_iter().map(Type::Object).collect(),
        _ => vec![ty.clone()],
      };
      let count = parts.len();
      let mut matched = vec![false; left.len()];
      let mut rest = vec![];
      for part in parts {
        // Two types with the same source are identical for TypeScript.
        let mut is_known = Some(false);
        for (index, (_, other, is_naked, has_names)) in left.iter().enumerate() {
          if *is_naked || *has_names && other.is_none() {
            continue;
          }
          match other.as_ref().and_then(|other| self.is_identical(&part, other)) {
            Some(true) => {
              is_known = Some(true);
              matched[index] = true;
            }
            Some(false) => {}
            None if *has_names => {}
            None => is_known = is_known.filter(|is_known| *is_known),
          }
        }
        match is_known {
          Some(true) => {}
          Some(false) => rest.push(Some(part)),
          None => rest.push(None),
        }
      }
      let mut is_matched = matched.into_iter();
      left.retain(|_| is_matched.next() != Some(true));
      if rest.is_empty() || left.is_empty() {
        return;
      }
      if rest.len() < count || rest.contains(&None) {
        source = self.intersection(rest);
      }
    }
    if let [(target, _, is_naked, has_names)] = left.as_slice() {
      if *has_names {
        self.match_annotation(scope, target, source.as_ref(), is_whole && *is_naked, found);
      }
      return;
    }
    for (target, _, is_naked, has_names) in &left {
      if !is_naked && *has_names {
        self.match_annotation(scope, target, source.as_ref(), false, found);
      }
    }
    // Nothing tells which part belongs to which of several type parameters.
    let mut naked = left.iter().filter(|(_, _, is_naked, _)| *is_naked);
    if let (Some((target, ..)), None) = (naked.next(), naked.next()) {
      let priority = found.priority;
      found.priority |= NAKED;
      self.match_annotation(scope, target, source.as_ref(), is_whole, found);
      found.priority = priority;
    }
  }

  /// The type parameters that an annotation uses, also through the arguments of the declaration around it.
  pub(super) fn names_in<T: VisitWith<Names>>(&mut self, scope: usize, node: &T, found: &Candidates) -> Vec<Id> {
    let mut names = self.parameters_in(scope, node);
    names.retain(|name| found.names.contains(name));
    names
  }

  /// Whether a type has one of these type parameters.
  pub(super) fn has_parameters(&mut self, ty: &Type, names: &[Id]) -> bool {
    self.parameters_of(ty).iter().any(|name| names.contains(name))
  }

  /// The type parameters in a type.
  fn names_of(&mut self, ty: &Type, found: &Candidates) -> Vec<Id> {
    let mut names = self.parameters_of(ty);
    names.retain(|name| found.names.contains(name));
    names
  }

  pub(super) fn parameters_in<T: VisitWith<Names>>(&mut self, scope: usize, node: &T) -> Vec<Id> {
    let types: Vec<_> = self
      .argument_types_in(scope, node)
      .into_iter()
      .map(|(_, ty)| ty)
      .collect();
    self.parameters_of_all(&types)
  }

  /// The names of type parameters in an annotation with the types that they stand for.
  pub(super) fn argument_types_in<T: VisitWith<Names>>(&self, scope: usize, node: &T) -> Vec<(Id, Type)> {
    let mut names = Names(BTreeSet::new());
    node.visit_with(&mut names);
    let types = names.0.into_iter().filter_map(|name| {
      let ty = match self.type_argument(scope, &name) {
        Some(ty) => ty?,
        // In the body of a generic function, its type parameters stand for themselves.
        None => match self.inference.type_names.get(&name) {
          Some(TypeName::Parameter(..)) => Type::Parameter(name.clone()),
          _ => return None,
        },
      };
      Some((name, ty))
    });
    types.collect()
  }

  /// The type parameters that the names in an annotation stand for. This does not read the types of functions, whose results
  /// can depend on the current call.
  pub(super) fn direct_parameters_in(&self, scope: usize, node: &TsType) -> Vec<Id> {
    let mut names = Names(BTreeSet::new());
    node.visit_with(&mut names);
    let parameters = names
      .0
      .into_iter()
      .filter_map(|name| match self.type_argument(scope, &name) {
        Some(ty) => ty?.members().iter().find_map(Type::as_parameter).cloned(),
        None => match self.inference.type_names.get(&name) {
          Some(TypeName::Parameter(..)) => Some(name),
          _ => None,
        },
      });
    parameters.collect()
  }

  fn parameters_of_all(&mut self, types: &[Type]) -> Vec<Id> {
    let mut names = vec![];
    for ty in types {
      for name in self.parameters_of(ty) {
        if !names.contains(&name) {
          names.push(name);
        }
      }
    }
    names
  }

  /// All type parameters in a type. Types share their parts, and can contain themselves, so each one is read once.
  pub(super) fn parameters_of(&mut self, ty: &Type) -> Vec<Id> {
    match ty {
      Type::Branded(primitive, scope) => return self.parameters_of_all(&[(**primitive).clone(), Type::Object(*scope)]),
      Type::Deferred(deferred) => return self.parameters_of_all(deferred.limit.as_slice()),
      Type::Mapping(mapping) => return self.parameters_of(&mapping.1),
      Type::Opaque(ty) => return self.parameters_of(ty),
      Type::Limited(name, _) | Type::Parameter(name) | Type::Spread(name) => return vec![name.clone()],
      Type::Waiting(index) => {
        return match self.inference.waiting[*index].clone() {
          WaitingType::Annotation(block, annotation) => self.parameters_in(block, annotation),
          WaitingType::Value(WaitingValue::Accessed(object, key)) => self.parameters_of_all(&[object, key]),
          WaitingType::Value(WaitingValue::Both(types)) => self.parameters_of_all(&types),
          WaitingType::Value(WaitingValue::Flat(ty, Depths::Open(depth))) => self.parameters_of_all(&[ty, *depth]),
          WaitingType::Value(
            WaitingValue::Awaited(ty)
            | WaitingValue::Flat(ty, Depths::Known(_))
            | WaitingValue::Intersection(ty, _)
            | WaitingValue::Keys(ty)
            | WaitingValue::Uninferred(ty),
          ) => self.parameters_of(&ty),
        };
      }
      Type::Template(template) => return self.parameters_of_all(&template.1),
      Type::Function(_) | Type::Library(_) | Type::Object(_) | Type::Union(_) => {}
      _ => return vec![],
    }
    let parameters = &mut self.inference.parameters;
    if let Some(known) = parameters.known.get(ty) {
      return known.clone();
    }
    if let Some(position) = parameters.current.iter().position(|current| current == ty) {
      parameters.first = parameters.first.min(position);
      return vec![];
    }
    let position = parameters.current.len();
    parameters.current.push(ty.clone());
    let first = std::mem::replace(&mut parameters.first, usize::MAX);
    let mut names = self
      .nested(|symbols| Some(symbols.nested_parameters(ty)))
      .unwrap_or_default();
    // Several parts can share a type. Without this, the names would double with each level.
    let mut seen = HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    let parameters = &mut self.inference.parameters;
    parameters.current.pop();
    // A part of a type that contains itself is only complete with the whole type.
    if parameters.first >= position {
      parameters.known.insert(ty.clone(), names.clone());
      parameters.first = first;
    } else {
      parameters.first = parameters.first.min(first);
    }
    names
  }

  pub(super) fn nested_parameters(&mut self, ty: &Type) -> Vec<Id> {
    match ty {
      Type::Function(function) => {
        let origin = self.inference.other_origins.get(ty).cloned();
        let args = origin.iter().flat_map(|origin| origin.args.iter().flatten());
        let mut names = self.parameters_of_all(&args.cloned().collect::<Vec<_>>());
        names.extend(self.parameters_of_signature(*function));
        names
      }
      Type::Library(library) => self.parameters_of_all(&library.args.iter().flatten().cloned().collect::<Vec<_>>()),
      Type::Object(scope) => self.parameters_of_object(*scope),
      Type::Union(types) => {
        let origin = self.inference.union_origins.get(&(types.as_ptr() as usize));
        let args = origin.map(|(_, origin)| origin.args.clone()).unwrap_or_default();
        let types: Vec<_> = types.iter().chain(args.iter().flatten()).cloned().collect();
        self.parameters_of_all(&types)
      }
      _ => vec![],
    }
  }

  fn parameters_of_signature(&mut self, function: usize) -> Vec<Id> {
    let Signature {
      block,
      annotation,
      body,
      params,
      receiver,
      type_params,
      ..
    } = self.inference.functions[function].clone();
    let annotations = params.iter().filter_map(|param| param.annotation);
    let annotations = annotations.chain(annotation).chain(receiver.flatten());
    let names = annotations.flat_map(|annotation| self.parameters_in(block, annotation));
    let mut names: Vec<_> = names.collect();
    // Without a written type, the type of the result can have some of them, too. Outside of generic code, there are none, and
    // reading the result would decide about it.
    let mut types: Vec<_> = params.iter().filter_map(|param| param.inferred.clone()).collect();
    let has_result = match body {
      Some(_) => type_params.is_some() || self.is_generic_function_code(block),
      None => self.inference.functions[function].result.is_some(),
    };
    if annotation.is_none() && has_result {
      types.extend(self.return_type(function));
    }
    names.extend(self.parameters_of_all(&types));
    // The type parameters of the signature itself do not depend on the code around it.
    let own = type_params.iter().flat_map(|params| &params.params);
    let own: Vec<_> = own.map(|param| param.name.to_id()).collect();
    names.retain(|name| !own.contains(name));
    names
  }

  fn parameters_of_object(&mut self, scope: usize) -> Vec<Id> {
    if let Some((_, args)) = self.inference.generic_objects.get(&scope) {
      let args: Vec<_> = args.iter().flatten().cloned().collect();
      return self.parameters_of_all(&args);
    }
    self.read_computed(scope);
    self.read_indexes(scope);
    let Some(shape) = self.inference.shapes.get(&scope) else {
      return vec![];
    };
    let mut types: Vec<Type> = vec![];
    if let Some(origin) = &shape.origin {
      types.extend(origin.args.iter().flatten().cloned());
    }
    let mut fields = vec![];
    if !shape.is_interface && !shape.is_instance && shape.class.is_none() {
      fields.extend(shape.names.keys().filter_map(|name| shape.field(name).cloned()));
      fields.extend(shape.indexes.iter().map(|(_, field)| field.clone()));
      types.extend(shape.element.clone().flatten());
      let tail = shape.tail.iter().flat_map(|tail| tail.ends.iter().chain([&tail.rest]));
      types.extend(tail.flatten().cloned());
      if shape.bases.iter().any(|(_, base)| matches!(base, Base::Object(_))) {
        types.extend(
          self
            .part_types(scope)
            .into_iter()
            .filter(|ty| *ty != Type::Object(scope)),
        );
      }
      let functions = shape.calls.iter().chain(&shape.constructs);
      types.extend(functions.map(|function| Type::Function(*function)));
    }
    let mut names = self.parameters_of_all(&types);
    for field in fields {
      names.extend(self.parameters_of_field(field));
    }
    names
  }

  fn parameters_of_field(&mut self, field: Field<'a>) -> Vec<Id> {
    match field {
      Field::Known(Some(ty)) => self.parameters_of(&ty),
      Field::Element(scope) | Field::Property(scope, ..) => self.parameters_of(&Type::Object(scope)),
      Field::Intersection(fields) | Field::Overloads(fields) | Field::Union(fields) => {
        let names = fields.into_iter().flat_map(|field| self.parameters_of_field(field));
        names.collect()
      }
      Field::Class(block, member) => self.parameters_in(block, member),
      Field::Mapped(block, Some(ty), _) => self.parameters_in(block, ty),
      Field::Parameter(block, param) => self.parameters_in(block, param),
      Field::Signature(block, member) => self.parameters_in(block, member),
      Field::Assigned(..) | Field::Binding(_) | Field::Getter(_) | Field::Known(None) | Field::Mapped(..) => vec![],
    }
  }

  /// Match a type with one that has type parameters.
  fn match_types(&mut self, source: Option<&Type>, target: &Type, is_whole: bool, found: &mut Candidates) {
    if let Type::Parameter(name) = target
      && found.names.contains(name)
    {
      if !source.is_some_and(|source| self.has_skipped_function(source)) {
        found.add(name, source.cloned(), is_whole);
      }
      return;
    }
    if matches!(source, Some(source @ Type::Function(_)) if self.has_skipped_function(source)) {
      return;
    }
    let names = self.names_of(target, found);
    if names.is_empty() || matches!(self.waited_value(target), Some(WaitingValue::Uninferred(_))) {
      return;
    }
    let is_matched = source.and_then(|source| {
      let priority = found.priority;
      let is_matched = self.nested(|symbols| symbols.match_known_types(source, target, is_whole, found));
      found.priority = priority;
      is_matched
    });
    if is_matched.is_none() {
      names.iter().for_each(|name| found.add(name, None, is_whole));
    }
  }

  /// The result is none if some part is not known, so that nothing tells about the type parameters.
  fn match_known_types(&mut self, source: &Type, target: &Type, is_whole: bool, found: &mut Candidates) -> Option<()> {
    if let Some(result) = self.match_origins(source, target, found) {
      return result;
    }
    if let Type::Union(targets) = target {
      return self.match_union(source, targets.to_vec(), is_whole, found);
    }
    if let (Type::Library(source), Type::Library(target)) = (source.plain(), target)
      && source.name == target.name
    {
      return self.match_arguments(&source.args.clone(), &target.args.clone(), found);
    }
    if let (Type::Object(source), Type::Object(target)) = (source.plain(), target)
      && let Some((name, args)) = self.inference.generic_objects.get(source).cloned()
      && let Some((other, targets)) = self.inference.generic_objects.get(target).cloned()
      && name == other
    {
      return self.match_own_arguments(&args, &targets, found);
    }
    if let Some(library) = self.collection_type(target) {
      return self.match_known_types(source, &Type::Library(library), is_whole, found);
    }
    if let Some(library) = self.collection_type(source) {
      return self.match_known_types(&Type::Library(library), target, is_whole, found);
    }
    // `Awaited<T>` is a conditional type whose result can be `T`.
    if let Some(WaitingValue::Awaited(ty)) = self.waited_value(target) {
      self.match_types(Some(source), &ty, false, found);
      return Some(());
    }
    if self.is_member_of_parameter(target) {
      return Some(());
    }
    if let Some(WaitingValue::Both(targets)) = self.waited_value(target) {
      return self.match_intersection(source, targets, is_whole, found);
    }
    if let Type::Branded(plain, scope) = target
      && !matches!(source, Type::Any)
    {
      let mut targets = vec![(**plain).clone()];
      targets.extend(self.part_types(*scope));
      return self.match_intersection(source, targets, is_whole, found);
    }
    // Each part of an intersection of objects tells something on its own.
    if let Type::Object(scope) = target
      && self.is_intersection(*scope)
    {
      for part in self.part_types(*scope) {
        self.match_types(Some(source), &part, false, found);
      }
      return Some(());
    }
    if matches!(source, Type::Union(_)) || *source == Type::boolean() {
      let is_alternative = std::mem::replace(&mut found.is_alternative, true);
      for ty in source.members() {
        self.match_types(Some(ty), target, false, found);
      }
      found.is_alternative = is_alternative;
      return Some(());
    }
    if let Type::Template(target) = target {
      return self.match_template(source, target, found);
    }
    // A type parameter of a function around the call has the members of its constraint.
    let own = match source.plain() {
      Type::Branded(plain, _) => plain.as_parameter(),
      ty => ty.as_parameter(),
    };
    if let Some(name) = own
      && !found.names.contains(name)
      && !self.is_open_parameter(name)
    {
      let limits = match (self.constraint_or_unknown(name)?, source.plain()) {
        (Type::Unknown, Type::Branded(_, scope)) => Type::Object(*scope),
        (Type::Unknown, _) => return Some(()),
        (ty, Type::Branded(_, scope)) => self.intersection([Some(ty), Some(Type::Object(*scope))])?,
        (ty, _) => ty,
      };
      if limits.as_parameter().is_none() && !matches!(limits, Type::Branded(..)) {
        return self.match_known_types(&limits, target, false, found);
      }
    }
    match source.plain() {
      Type::Any | Type::Wildcard => {
        // TypeScript finds nothing in `any`.
        return Some(());
      }
      Type::Auto
      | Type::AutoArray
      | Type::Other
      | Type::Parameter(_)
      | Type::Spread(_)
      | Type::This(_)
      | Type::Waiting(_) => return None,
      _ => {}
    }
    self.inference.spend()?;
    match target {
      Type::Function(function) => {
        let origins = &self.inference.other_origins;
        if let Some(target) = origins.get(target).cloned()
          && let Some(source) = origins.get(source.plain()).cloned()
          && source.name == target.name
          && source.args.len() == target.args.len()
        {
          // The signature tells the direction of each argument, unless it does not use one.
          let used = self.parameters_of_signature(*function);
          for (source, target) in source.args.iter().zip(&target.args) {
            if let Some(ty @ Type::Parameter(name)) = target
              && !used.contains(name)
            {
              self.match_types(source.as_ref(), ty, false, found);
            }
          }
        }
        self.match_signatures(source, &[*function], SignatureKind::Call, found)
      }
      Type::Library(library) => self.match_library(source, &library.name.clone(), &library.args.clone(), found),
      Type::Object(scope) => {
        if matches!(source.plain(), Type::Unknown | Type::NonPrimitive) || source.is_nullish() {
          return Some(());
        }
        let object = self.object_of(source)?;
        if !found.visited.insert((object, *scope)) {
          return Some(());
        }
        if self.has_same_declaration(object, *scope) {
          return self.match_objects(source, object, *scope, found);
        }
        let endless = found.endless;
        found.nested.push((object, *scope));
        found.endless.0 |= self.is_deeply_nested(found.nested.iter().map(|(source, _)| *source));
        found.endless.1 |= self.is_deeply_nested(found.nested.iter().map(|(_, target)| *target));
        let result = match found.endless {
          // Such types might never end.
          (true, true) => Some(()),
          _ => self.match_objects(source, object, *scope, found),
        };
        found.nested.pop();
        found.endless = endless;
        result
      }
      _ => None,
    }
  }

  /// Two types of the same generic alias tell their arguments, whatever the alias stands for. The outer result is none for
  /// other types.
  fn match_origins(&mut self, source: &Type, target: &Type, found: &mut Candidates) -> Option<Option<()>> {
    let origin = |symbols: &Self, ty: &Type| match ty {
      Type::Object(scope) => symbols.inference.shapes.get(scope)?.origin.clone(),
      Type::Union(types) => {
        let origins = &symbols.inference.union_origins;
        origins
          .get(&(types.as_ptr() as usize))
          .map(|(_, origin)| origin.clone())
      }
      _ => None,
    };
    let (source, target) = (origin(self, source)?, origin(self, target)?);
    let is_same = source.name == target.name && source.args.len() == target.args.len();
    is_same.then(|| self.match_own_arguments(&source.args, &target.args, found))
  }

  /// Match the arguments of a declaration in the program.
  fn match_own_arguments(
    &mut self,
    source: &[Option<Type>],
    target: &[Option<Type>],
    found: &mut Candidates,
  ) -> Option<()> {
    let is_unclear = std::mem::replace(&mut found.is_unclear, true);
    let result = self.match_arguments(source, target, found);
    found.is_unclear = is_unclear;
    result
  }

  fn match_arguments(
    &mut self,
    source: &[Option<Type>],
    target: &[Option<Type>],
    found: &mut Candidates,
  ) -> Option<()> {
    self.inference.spend()?;
    for (source, target) in source.iter().zip(target) {
      self.match_types(source.as_ref(), target.as_ref()?, false, found);
    }
    Some(())
  }

  /// The matches of an intersection. Its other parts tell nothing about a type parameter if the source is the same.
  fn match_intersection(
    &mut self,
    source: &Type,
    targets: Vec<Type>,
    is_whole: bool,
    found: &mut Candidates,
  ) -> Option<()> {
    let is_naked = |found: &Candidates, ty: &Type| matches!(ty, Type::Parameter(name) if found.names.contains(name));
    // The parts of `"a" & { .. }` also count one by one.
    let parts = targets.into_iter().flat_map(|ty| match ty {
      Type::Branded(plain, scope) => std::iter::once((*plain).clone())
        .chain(self.part_types(scope))
        .collect(),
      Type::Object(scope) => self.part_types(scope),
      ty => vec![ty],
    });
    let mut targets: Vec<_> = parts.collect();
    let mut source = source.clone();
    if source.members().len() == 1 {
      let mut sources = match source.plain() {
        Type::Object(scope) => self.parts(*scope).into_iter().map(Type::Object).collect(),
        _ => vec![source.clone()],
      };
      let count = sources.len();
      let mut matched = (vec![], vec![]);
      for (position, target) in targets.iter().enumerate() {
        for (index, source) in sources.iter().enumerate() {
          if !is_naked(found, target) && self.is_identical(source, target)? {
            matched.0.push(index);
            matched.1.push(position);
          }
        }
      }
      let mut index = 0..;
      sources.retain(|_| index.next().is_some_and(|index| !matched.0.contains(&index)));
      let mut position = 0..;
      targets.retain(|_| position.next().is_some_and(|position| !matched.1.contains(&position)));
      if sources.is_empty() || targets.is_empty() {
        return Some(());
      }
      if sources.len() < count {
        source = self.intersection(sources.into_iter().map(Some))?;
      }
      // The type of a literal stays as it is.
      source = if source.is_unit() { source.fix() } else { source };
    }
    if let [target] = targets.as_slice() {
      self.match_types(Some(&source), target, is_whole, found);
      return Some(());
    }
    let (naked, others): (Vec<_>, Vec<_>) = targets.into_iter().partition(|ty| is_naked(found, ty));
    for target in others {
      self.match_types(Some(&source), &target, false, found);
    }
    // Nothing tells which part belongs to which of several type parameters.
    if let [target] = naked.as_slice() {
      let priority = found.priority;
      found.priority |= NAKED;
      self.match_types(Some(&source), target, is_whole, found);
      found.priority = priority;
    }
    Some(())
  }

  /// Match the members of a union that belong together first. What is left belongs to the type parameter in the union.
  fn match_union(
    &mut self,
    source: &Type,
    mut targets: Vec<Type>,
    is_whole: bool,
    found: &mut Candidates,
  ) -> Option<()> {
    let is_optional = std::mem::take(&mut found.is_optional);
    let mut members = source.members().to_vec();
    if members.is_empty() {
      // `never` is a type of its own here and no union without members.
      members.push(source.clone());
    }
    let mut sources = members.clone();
    let mut generic = vec![];
    for target in &targets {
      generic.extend((!self.names_of(target, found).is_empty()).then(|| target.clone()));
    }
    for is_exact in [true, false] {
      let mut matched = (vec![], vec![]);
      for (position, target) in targets.iter().enumerate() {
        for (index, source) in sources.iter().enumerate() {
          let is_match = if !is_exact {
            let is_same = self.is_same_declaration(source, target);
            if is_same && self.is_partial_union(source, &members) {
              return None;
            }
            is_same
          } else if generic.contains(target) {
            false
          } else {
            let is_literal = matches!(target, Type::Number | Type::String) && source.is_unit();
            is_literal && source.base() == *target || self.is_identical(source, target)?
          };
          if is_match {
            self.match_types(Some(source), target, false, found);
            matched.0.push(index);
            matched.1.push(position);
          }
        }
      }
      let keep = |types: Vec<Type>, matched: Vec<usize>| {
        let types = types.into_iter().enumerate();
        let types = types.filter(|(index, _)| !matched.contains(index));
        types.map(|(_, ty)| ty).collect::<Vec<_>>()
      };
      (sources, targets) = (keep(sources, matched.0), keep(targets, matched.1));
    }
    if targets.is_empty() {
      return Some(());
    }
    let is_exhausted = sources.is_empty();
    if is_exhausted {
      // A less specific match is better than none.
      sources = members;
      found.priority |= NAKED;
    }
    let is_naked = |found: &Candidates, ty: &Type| matches!(ty, Type::Parameter(name) if found.names.contains(name));
    if let [target] = targets.as_slice() {
      let source = Type::from_members(sources).unchecked();
      self.match_types(Some(&source), target, is_whole, found);
      return Some(());
    }
    let (naked, others): (Vec<_>, Vec<_>) = targets.into_iter().partition(|ty| is_naked(found, ty));
    let mut rest = vec![];
    let mut is_known = true;
    for source in &sources {
      let mut is_matched = false;
      for target in &others {
        let last = std::mem::replace(&mut found.last, Priority::MAX);
        let is_unknown = std::mem::take(&mut found.is_unknown);
        let is_whole = is_whole && self.variable_of_intersection(target, found).is_some();
        self.match_types(Some(source), target, is_whole, found);
        is_matched |= found.last == found.priority;
        is_known &= !found.is_unknown;
        found.is_unknown |= is_unknown;
        found.last = last.min(found.last);
      }
      if !is_matched {
        rest.push(source.clone());
      }
    }
    if !is_known {
      naked
        .iter()
        .for_each(|target| self.match_types(None, target, is_whole, found));
      return Some(());
    }
    if let [target] = naked.as_slice()
      && !rest.is_empty()
    {
      self.match_types(Some(&Type::from_members(rest).unchecked()), target, is_whole, found);
      return Some(());
    }
    found.priority |= NAKED;
    let source = Type::from_members(sources).unchecked();
    for target in &naked {
      self.match_types(Some(&source), target, is_whole, found);
    }
    if naked.is_empty() && !is_optional {
      // The union `T & (A | B)` has all of its members, too.
      let mut names = others.iter().map(|ty| self.variable_of_intersection(ty, found));
      if let Some(Some(name)) = names.next()
        && names.all(|other| other.as_ref() == Some(&name))
      {
        self.match_types(Some(&source), &Type::Parameter(name), is_whole, found);
      }
    }
    Some(())
  }

  /// The type parameter in an intersection.
  fn variable_of_intersection(&self, ty: &Type, found: &Candidates) -> Option<Id> {
    let types = match (ty, self.waited_value(ty)) {
      (_, Some(WaitingValue::Both(types))) => types,
      (Type::Branded(plain, _), _) => vec![(**plain).clone()],
      _ => return None,
    };
    let mut names = types.iter().filter_map(Type::as_parameter);
    names.find(|name| found.names.contains(name)).cloned()
  }

  /// TypeScript does not find an alias such as `Partial` in a union with `{}`.
  fn is_partial_union(&self, ty: &Type, types: &[Type]) -> bool {
    let is_mapped = |ty: &Type| match ty {
      Type::Object(scope) => {
        let shape = self.inference.shapes.get(scope);
        shape.is_some_and(|shape| shape.mapped.is_some())
      }
      _ => false,
    };
    let is_empty = |ty: &Type| matches!(ty, Type::Object(scope) if self.is_empty_object(*scope));
    is_mapped(ty) && types.iter().any(is_empty)
  }

  /// Whether two types have the same structure, if that is known.
  pub(super) fn is_identical(&mut self, first: &Type, second: &Type) -> Option<bool> {
    if first.is_same(second) {
      return Some(true);
    }
    if first.members().len() != 1 || second.members().len() != 1 {
      if first.members().len() != second.members().len() {
        return Some(false);
      }
      let is_part = |ty: &Type| any(second.members().iter().map(|other| self.is_identical(ty, other)));
      return all(first.members().iter().map(is_part).collect::<Vec<_>>());
    }
    let is_object = |ty: &Type| matches!(ty.plain(), Type::Function(_) | Type::Library(_) | Type::Object(_));
    if !is_object(first) || !is_object(second) {
      let is_primitive = |ty: &Type| matches!(ty, Type::BigInt | Type::Literal(..) | Type::Number | Type::String);
      let is_different = is_object(first) != is_object(second)
        || first.base() != second.base()
        || is_primitive(first) && is_primitive(second);
      return is_different.then_some(false);
    }
    let libraries = [first, second].map(|ty| match self.collection_type(ty) {
      Some(library) => Some(library),
      None => match ty.plain() {
        Type::Library(library) => Some(library.clone()),
        _ => None,
      },
    });
    match libraries {
      [Some(first), Some(second)] if first.name == second.name => {
        let pairs = first.args.iter().zip(&second.args);
        let results = pairs.map(|(first, second)| self.is_identical(first.as_ref()?, second.as_ref()?));
        return all(results.collect::<Vec<_>>());
      }
      [None, None] => {}
      _ => return Some(false),
    }
    if let (Type::Object(first), Type::Object(second)) = (first.plain(), second.plain())
      && let [Some((name, args)), Some((other, others))] =
        [first, second].map(|scope| self.inference.generic_objects.get(scope).cloned())
      && name == other
    {
      // The arguments of the same declaration tell everything.
      let pairs = args.iter().zip(&others);
      let results = pairs.map(|(first, second)| self.is_identical(first.as_ref()?, second.as_ref()?));
      return all(results.collect::<Vec<_>>());
    }
    let pair = (first.clone(), second.clone());
    if self.inference.identical.contains(&pair) {
      // These two types contain themselves.
      return Some(true);
    }
    self.inference.spend()?;
    self.inference.identical.push(pair);
    let result = self.has_identical_structure(first, second);
    self.inference.identical.pop();
    result
  }

  fn has_identical_structure(&mut self, first: &Type, second: &Type) -> Option<bool> {
    self.nested(|symbols| {
      for kind in [SignatureKind::Call, SignatureKind::Construct] {
        let (first, second) = (
          symbols.signatures_of(first, kind)?,
          symbols.signatures_of(second, kind)?,
        );
        if first.len() != second.len() {
          return Some(false);
        }
        for (first, second) in first.into_iter().zip(second) {
          if !symbols.has_identical_signature(first, second)? {
            return Some(false);
          }
        }
      }
      match (first.plain(), second.plain()) {
        (Type::Object(first), Type::Object(second)) => symbols.has_identical_members(*first, *second),
        (Type::Object(scope), _) | (_, Type::Object(scope)) => {
          let keys = symbols.keys(*scope)?;
          Some(keys.names.is_empty() && keys.indexes.is_empty())
        }
        _ => Some(true),
      }
    })
  }

  /// Whether two signatures have the same parameters and the same result.
  pub(super) fn has_identical_signature(&mut self, mut first: usize, mut second: usize) -> Option<bool> {
    if first == second {
      return Some(true);
    }
    if !self.has_identical_parameters(first, second)? {
      return Some(false);
    }
    if let Some(params) = self.inference.functions[first].type_params {
      first = self.renamed_signature(first, params)?;
      second = self.renamed_signature(second, params)?;
    }
    let (from, to) = (self.return_type(first)?, self.return_type(second)?);
    self.is_identical(&from, &to)
  }

  /// The type of the parameter for an argument, or of an element of it after `...`.
  fn annotation_at(&mut self, signature: &Signature<'a>, index: usize) -> Option<&'a TsType> {
    let rest = signature.params.last().filter(|param| param.is_rest);
    let param = signature.params.get(index).or(rest)?;
    if param.is_rest {
      self.element_annotation(signature.block, param.annotation?)
    } else {
      param.annotation
    }
  }

  /// The same without a look at the results.
  pub(super) fn has_identical_parameters(&mut self, first: usize, second: usize) -> Option<bool> {
    let signatures = [first, second].map(|function| self.inference.functions[function].clone());
    match signatures.each_ref().map(|signature| signature.type_params) {
      [None, None] => {}
      _ if first == second => return Some(true),
      [Some(params), Some(_)] => {
        if !self.has_identical_type_params(first, second)? {
          return Some(false);
        }
        let first = self.renamed_signature(first, params)?;
        let second = self.renamed_signature(second, params)?;
        return self.has_identical_parameters(first, second);
      }
      _ => return Some(false),
    }
    // A function without a type for `this` accepts any object.
    if let [Some(from), Some(to)] = signatures.each_ref().map(|signature| self.receiver(signature))
      && !self.is_identical(&from?, &to?)?
    {
      return Some(false);
    }
    let [from, to] = signatures.each_ref().map(|signature| self.arguments(signature));
    let (from, to) = (from?, to?);
    if from.count() != to.count() || from.required() != to.required() || from.rest.is_some() != to.rest.is_some() {
      return Some(false);
    }
    let mut results = vec![];
    for index in 0..from.count() {
      let is_empty = matches!(from.at(index)?, Some(Type::Object(scope)) if self.is_empty_object(scope));
      if is_empty
        && let Some(annotation) = self.annotation_at(&signatures[1], index)
        && self.is_partial_mapping(signatures[1].block, annotation)
      {
        // For TypeScript, an empty object is the same type as any mapped type with a question mark, but only in this order.
        results.push(Some(true));
        continue;
      }
      // `NoInfer<T>` is the same type as `T`.
      let [from, to] = [from.at(index)??, to.at(index)??].map(|ty| self.without_barrier(ty));
      if let [Type::Branded(..), Type::Branded(..)] = [&from, &to] {
        // `T & {}` and `T & object` accept the same values here, but they are two types.
        let is_object = signatures.each_ref().map(|signature| {
          let param = self.annotation_at(signature, index);
          param.is_some_and(|ty| self.has_non_primitive_part(signature.block, ty))
        });
        if is_object[0] != is_object[1] {
          return Some(false);
        }
      }
      results.push(self.is_identical(&from, &to));
    }
    all(results)
  }

  /// Whether a part of an intersection is `object`.
  fn has_non_primitive_part(&mut self, block: usize, annotation: &'a TsType) -> bool {
    let parts = parts_of(annotation).iter();
    let mut types = parts.map(|part| self.type_of(block, part));
    types.any(|ty| ty == Some(Type::NonPrimitive))
  }

  /// Whether two generic signatures have the same type parameters, apart from the names.
  pub(super) fn has_identical_type_params(&mut self, first: usize, second: usize) -> Option<bool> {
    let signatures = [first, second].map(|function| self.inference.functions[function].clone());
    let [Some(params), Some(others)] = signatures.each_ref().map(|signature| signature.type_params) else {
      return Some(false);
    };
    if params.params.len() != others.params.len() {
      return Some(false);
    }
    let types = |params: &'a TsTypeParamDecl| {
      params
        .params
        .iter()
        .map(|param| Some(Type::Parameter(param.name.to_id())))
    };
    let types: Vec<_> = types(params).collect();
    let scopes = [
      self.apply(signatures[0].block, params, &types),
      self.apply(signatures[1].block, others, &types),
    ];
    let mut results = vec![];
    for (param, other) in params.params.iter().zip(&others.params) {
      let pair = [(scopes[0], &param.constraint), (scopes[1], &other.constraint)];
      let [first, second] = pair.map(|(scope, constraint)| match constraint {
        Some(constraint) => self.type_of(scope, constraint),
        None => Some(Type::Unknown),
      });
      results.push(self.is_identical(&first?, &second?));
    }
    all(results)
  }

  fn has_identical_members(&mut self, first: usize, second: usize) -> Option<bool> {
    let shapes = [first, second].map(|scope| self.inference.shapes.get(&scope));
    let [Some(from), Some(to)] = shapes else { return None };
    if from.is_list() != to.is_list() || from.is_list() && (from.kind != to.kind || from.is_readonly != to.is_readonly)
    {
      return Some(false);
    }
    let mut pairs = vec![];
    if from.is_list() {
      let (from, to) = (self.list_elements(first)?, self.list_elements(second)?);
      if from.len() != to.len() || from.iter().zip(&to).any(|(from, to)| from.kind != to.kind) {
        return Some(false);
      }
      pairs.extend(from.into_iter().zip(to).map(|(from, to)| (from.ty, to.ty)));
    } else {
      let (keys, others) = (self.keys(first)?, self.keys(second)?);
      let count = |keys: &super::annotations::Keys| keys.indexes.iter().count();
      let has_hidden = !keys.hidden.is_empty() || !others.hidden.is_empty();
      if keys.names != others.names || count(&keys) != count(&others) || has_hidden {
        return Some(false);
      }
      for name in &keys.names {
        if self.is_optional(first, name) != self.is_optional(second, name) {
          return Some(false);
        }
        let readonly = [first, second].map(|scope| self.is_readonly_member(&Type::Object(scope), name));
        if let [Some(from), Some(to)] = readonly
          && from != to
        {
          return Some(false);
        }
        pairs.push((self.property(first, name), self.property(second, name)));
      }
      for (key, _) in keys.indexes.iter() {
        let types = [first, second].map(|scope| match self.index_type(scope, &key) {
          Property::Known(ty) => Some(ty),
          _ => None,
        });
        let [from, to] = types;
        pairs.push((from, to));
      }
    }
    let results = pairs
      .iter()
      .map(|(from, to)| self.is_identical(from.as_ref()?, to.as_ref()?));
    all(results.collect::<Vec<_>>())
  }

  /// Whether two types come from the same generic declaration.
  fn is_same_declaration(&self, source: &Type, target: &Type) -> bool {
    let origins = [source, target].map(|ty| self.inference.other_origins.get(ty.plain()));
    if let [Some(source), Some(target)] = origins
      && source.name == target.name
    {
      return true;
    }
    match (source.plain(), target.plain()) {
      (Type::Library(source), Type::Library(target)) => source.name == target.name,
      (Type::Object(source), Type::Object(target)) => {
        let shapes = [source, target].map(|scope| self.inference.shapes.get(scope));
        let [Some(from), Some(to)] = shapes else { return false };
        if from.kind == to.kind && matches!(from.kind, Kind::Array | Kind::Map | Kind::Set) {
          return from.is_readonly == to.is_readonly;
        }
        let names = [source, target].map(|scope| self.inference.generic_objects.get(scope).map(|(name, _)| name));
        let origins = [from, to].map(|shape| shape.origin.as_ref().map(|origin| &origin.name));
        names[0].is_some() && names[0] == names[1] || origins[0].is_some() && origins[0] == origins[1]
      }
      _ => false,
    }
  }

  /// Match a string with the types between the texts of a template literal type.
  fn match_template(&mut self, source: &Type, target: &Template, found: &mut Candidates) -> Option<()> {
    let source = match source.plain() {
      Type::Literal(Literal::String(text), _) => Some((vec![text.clone()], vec![])),
      Type::Template(template) => Some((**template).clone()),
      // The text of any string is not known.
      _ => None,
    };
    let parts = match source {
      Some(source) => parts(&source, target)?,
      None => None,
    };
    let Some(parts) = parts else {
      if target.0.iter().all(|text| text.is_empty()) {
        for ty in &target.1 {
          self.match_types(Some(&Type::never()), ty, false, found);
        }
      }
      return Some(());
    };
    for ((texts, types), target) in parts.into_iter().zip(&target.1) {
      let is_empty = texts.iter().all(|text| text.is_empty());
      let ty = match types.as_slice() {
        [] => {
          let text = texts.into_iter().next()?;
          self.literal_for(&text, target, found).unwrap_or(Type::string(text))
        }
        [Type::String] if is_empty => Type::String,
        _ => Type::Template((texts, types).into()),
      };
      self.match_types(Some(&ty), target, false, found);
    }
    Some(())
  }

  /// The value of another type that a text stands for, if the type parameter asks for one, e.g. in
  /// `${infer V extends number}`.
  fn literal_for(&mut self, text: &Atom, target: &Type, found: &Candidates) -> Option<Type> {
    let Type::Parameter(name) = target else { return None };
    let constraint = *self.inference.constraints.get(name)?;
    let constraint = self.type_of(found.scope, constraint)?;
    let types = self.expand(&constraint);
    if types.iter().any(|ty| matches!(ty, Type::Any | Type::String)) {
      return None;
    }
    // `Infinity` is a name that a number can have, but no text for a number.
    let number = text.parse::<f64>().ok();
    let number = number.filter(|number| number.is_finite() && is_numeric(text));
    let digits = text.strip_prefix('-').unwrap_or(text);
    let is_digits = !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit());
    let is_bigint = is_digits && (digits == "0" && digits == &**text || !digits.starts_with('0'));
    let literal = |value| Type::fixed(value);
    let mut others = vec![];
    for ty in &types {
      match ty {
        Type::Literal(value, _) if value.text().as_ref() == Some(text) => {
          let is_plain = match value {
            Literal::BigInt(_) => is_bigint,
            Literal::Number(_) => number.is_some(),
            _ => true,
          };
          if value.is_string() {
            return Some(ty.clone());
          }
          others.extend(is_plain.then(|| ty.clone()));
        }
        Type::Number => others.extend(number.map(|value| literal(Literal::number(value)))),
        Type::BigInt if is_bigint => others.push(literal(Literal::BigInt(text.clone()))),
        _ => {}
      }
    }
    // A number comes before a bigint, and both before the other literals.
    let rank = |ty: &Type| match ty {
      Type::Literal(Literal::Number(_), _) => 0,
      Type::Literal(Literal::BigInt(_), _) => 1,
      _ => 2,
    };
    others.into_iter().min_by_key(rank)
  }

  /// Match a type with another interface of the library.
  fn match_library(
    &mut self,
    source: &Type,
    name: &str,
    targets: &[Option<Type>],
    found: &mut Candidates,
  ) -> Option<()> {
    if source.is_nullish() || matches!(source, Type::NonPrimitive | Type::Unknown) {
      return Some(());
    }
    let is_async = name.starts_with("Async");
    match name {
      "AsyncIterable" | "Iterable" => {
        let Some(iteration) = self.iterable(source, is_async) else {
          // A value without an iterator tells nothing, e.g. an object for `Iterable<T> | ArrayLike<T>`.
          let name = if is_async { "asyncIterator" } else { "iterator" };
          let object = self.object_of(source)?;
          let member = self.source_property(source, object, &UniqueSymbol::WellKnown(name.into()).name());
          return matches!(member, Property::Missing).then_some(());
        };
        let args = [iteration.yielded, iteration.returned, iteration.next];
        return self.match_arguments(&args, targets, found);
      }
      "ArrayLike" => {
        let element = match source.plain() {
          Type::Object(scope) if !self.lists_of(*scope).is_empty() => self.element(source),
          ty if ty.base() == Type::String => Some(Type::String),
          _ => return self.match_members_of_library(source, name, targets, found),
        };
        return self.match_arguments(&[element], targets, found);
      }
      _ => {}
    }
    // Some interfaces have all members of another one with the same arguments, or extend it.
    if let Type::Library(library) = source.plain() {
      let is_part = matches!(
        (&*library.name, name),
        ("Map", "ReadonlyMap") | ("Promise", "PromiseLike") | ("Set", "ReadonlySet")
      );
      if is_part {
        return self.match_arguments(&library.args.clone(), targets, found);
      }
    }
    let object = self.object_of(source)?;
    let mut bases = vec![];
    for scope in self.lineage(object) {
      if let Some(library) = self.inference.library_objects.get(&scope)
        && library.name == name
      {
        bases.push(library.args.clone());
      }
    }
    match bases.as_slice() {
      [args] => self.match_arguments(args, targets, found),
      // Without a common member, the value tells nothing, e.g. a string for `T | Promise<T>`.
      [] if !self.has_common_member(source, name, targets)? => Some(()),
      [] => self.match_members_of_library(source, name, targets, found),
      _ => None,
    }
  }

  /// Another object can still have the members that an interface of the library declares.
  fn match_members_of_library(
    &mut self,
    source: &Type,
    name: &str,
    args: &[Option<Type>],
    found: &mut Candidates,
  ) -> Option<()> {
    let library = self.library_interface(name, args)?;
    let target = self.library_object(&library)?;
    let object = self.object_of(source)?;
    if !found.visited.insert((object, target)) {
      return Some(());
    }
    self.match_objects(source, object, target, found)
  }

  /// Whether a value has one of the members that a type of the library declares, apart from the ones of all objects.
  fn has_common_member(&mut self, source: &Type, name: &str, args: &[Option<Type>]) -> Option<bool> {
    let library = self.library_interface(name, args)?;
    let object = self.library_object(&library)?;
    let own = self.object_of(source)?;
    for name in self.all_keys(object)?.names {
      if super::library::is_object_member(&name) || super::types::is_symbol_name(&name) {
        continue;
      }
      match self.source_property(source, own, &name) {
        Property::Known(_) => return Some(true),
        Property::Missing => {}
        Property::Unknown => return None,
      }
    }
    Some(false)
  }

  fn match_objects(&mut self, source: &Type, object: usize, target: usize, found: &mut Candidates) -> Option<()> {
    if self.is_intersection(target) {
      for part in self.parts(target) {
        self.match_types(Some(source), &Type::Object(part), false, found);
      }
      return Some(());
    }
    if self.inference.shapes.get(&target)?.is_list() {
      return match self.lists_of(object).as_slice() {
        [list] => self.match_lists(*list, target, found),
        [] if !self.inference.shapes.get(&object)?.is_open => Some(()),
        _ => None,
      };
    }
    let keys = self.all_keys(target)?;
    if !keys.lists.is_empty() {
      return None;
    }
    let mut is_missing = false;
    let mut properties = vec![];
    // TypeScript also looks at the members that not all code can use.
    let mut names = keys.names.clone();
    names.extend(keys.hidden.iter().cloned());
    for name in &names {
      match self.source_property(source, object, name) {
        Property::Known(ty) => properties.push((name, Some(ty))),
        Property::Missing => is_missing |= !self.is_optional(target, name),
        Property::Unknown => properties.push((name, None)),
      }
    }
    if is_missing && self.has_other_property(object, target)? {
      // TypeScript does not look at types that have nothing to do with each other.
      return Some(());
    }
    for (name, ty) in properties {
      let field = self.inference.shapes.get(&target)?.field(name).cloned();
      if let Some(Field::Signature(block, TsTypeElement::TsPropertySignature(prop))) = &field
        && let Some(annotation) = &prop.type_ann
      {
        self.match_declared(*block, &annotation.type_ann, prop.optional, ty.as_ref(), found);
        continue;
      }
      match self.property(target, name) {
        Some(target) => self.match_types(ty.as_ref(), &target, false, found),
        None => {
          let mut names = match field {
            Some(Field::Known(None)) | None => return None,
            Some(field) => self.parameters_of_field(field),
          };
          names.retain(|name| found.names.contains(name));
          names.iter().for_each(|name| found.add(name, None, false));
        }
      }
    }
    if keys.has_private_names {
      self.match_privates(object, target, found);
    }
    for kind in [SignatureKind::Call, SignatureKind::Construct] {
      let signatures = self.signatures_of(&Type::Object(target), kind)?;
      self.match_signatures(source, &signatures, kind, found)?;
    }
    if !keys.indexes.is_empty() {
      self.match_indexes(object, &keys.indexes, found)?;
    }
    Some(())
  }

  /// Match the members such as `#a` of two objects that belong to the same class.
  fn match_privates(&mut self, object: usize, target: usize, found: &mut Candidates) {
    let sources = self.lineage(object);
    for scope in self.lineage(target) {
      let Some(shape) = self.inference.shapes.get(&scope) else {
        continue;
      };
      let (class, names) = (shape.class, shape.privates.keys().cloned().collect::<Vec<_>>());
      let own = |scope: &usize| {
        let shape = self.inference.shapes.get(scope);
        shape.is_some_and(|shape| shape.class.is_some() && shape.class == class)
      };
      let Some(source) = sources.iter().copied().find(own) else {
        continue;
      };
      for name in names {
        let ty = self.private_member(&Type::Object(source), &name, class);
        if let Some(target) = self.private_member(&Type::Object(scope), &name, class) {
          self.match_types(ty.as_ref(), &target, false, found);
        }
      }
    }
  }

  /// A property that the source has, also as a member of a primitive value.
  fn source_property(&mut self, source: &Type, object: usize, name: &Atom) -> Property {
    match source.plain() {
      Type::Object(_) => match self.find_property(object, name) {
        // An index signature is no property.
        Property::Known(_) if matches!(self.declared_property(object, name), Property::Missing) => Property::Missing,
        property => property,
      },
      source => self.apparent_member(source, name),
    }
  }

  /// Whether an object needs a property that another one does not have.
  fn has_other_property(&mut self, object: usize, target: usize) -> Option<bool> {
    if !self.lists_of(object).is_empty() {
      return Some(true);
    }
    let names = self.all_keys(object)?.names;
    let has_other = names
      .iter()
      .any(|name| !self.is_optional(object, name) && matches!(self.explicit_property(target, name), Property::Missing));
    Some(has_other)
  }

  /// The properties and the index signatures of the source tell the type of an index signature.
  fn match_indexes(&mut self, object: usize, targets: &Indexes<'a>, found: &mut Candidates) -> Option<()> {
    let targets: Vec<_> = targets.iter().map(|(key, field)| (key, field.clone())).collect();
    for (key, field) in targets {
      let target = self.declaration(|symbols| symbols.field(field))?;
      let mut types = vec![];
      if self.lists_of(object).is_empty() {
        let keys = self.all_keys(object)?;
        for name in &keys.names {
          let name_type = keys.ty(name).unwrap_or_else(|| name_type(name));
          let is_applicable = match &key {
            Type::String => !matches!(name_type, Type::Unique(_)),
            Type::Number => is_numeric(name),
            key => self.is_covered(&name_type, key)?,
          };
          if is_applicable {
            let ty = self.property(object, name);
            let is_optional = self.is_optional(object, name);
            types.push(if is_optional {
              ty.map(|ty| ty.without(Type::is_undefined))
            } else {
              ty
            });
          }
        }
      }
      match self.index_type(object, &key) {
        Property::Known(ty) => types.push(Some(ty)),
        Property::Missing => {
          // `{ [k: string]: T }` also takes the values of the numbers.
          if key == Type::String
            && let Property::Known(ty) = self.index_type(object, &Type::Number)
          {
            types.push(Some(ty));
          }
        }
        Property::Unknown => types.push(None),
      }
      if !types.is_empty() {
        self.match_types(Type::union(types).as_ref(), &target, false, found);
      }
    }
    Some(())
  }

  /// The arguments of `Record` that an object has.
  fn record_arguments(&mut self, ty: &Type) -> (Option<Type>, Option<Type>) {
    let Type::Object(scope) = ty.plain() else {
      return (None, None);
    };
    let Some(keys) = self.keys(*scope) else {
      return (None, None);
    };
    let mut types = vec![];
    for name in &keys.names {
      types.push(self.property(*scope, name));
    }
    for (_, field) in keys.indexes.iter() {
      let field = field.clone();
      types.push(self.declaration(|symbols| symbols.field(field)));
    }
    (self.keys_type(ty), Type::union(types))
  }

  /// Match the elements of two lists from both ends. The ones between them belong to a rest element.
  fn match_lists(&mut self, source: usize, target: usize, found: &mut Candidates) -> Option<()> {
    let is_tuple = |symbols: &Self, scope: usize| {
      let shape = symbols.inference.shapes.get(&scope);
      shape.is_some_and(|shape| shape.kind == Kind::Tuple)
    };
    let (is_source_tuple, is_target_tuple) = (is_tuple(self, source), is_tuple(self, target));
    let targets = self.list_elements(target)?;
    let is_open = |element: &Element| element.ty.iter().any(has_spread);
    if !is_target_tuple && !targets.iter().any(is_open) {
      let is_readonly = |scope| self.inference.shapes.get(&scope).is_some_and(|shape| shape.is_readonly);
      // The code can change a literal if this place has such an array.
      let is_literal = self.inference.shapes.get(&source).is_some_and(|shape| shape.is_literal);
      if is_source_tuple && !is_literal && is_readonly(source) && !is_readonly(target) {
        // A tuple such as `readonly [1]` has a first element, but not the methods that change the array.
        let elements = self.list_elements(source)?;
        if elements.iter().any(|element| element.kind == ElementKind::Required) {
          return Some(());
        }
      }
      let (from, to) = (
        self.element(&Type::Object(source)),
        self.element(&Type::Object(target))?,
      );
      self.match_types(from.as_ref(), &to, false, found);
      return Some(());
    }
    let sources = self.list_elements(source)?;
    if is_target_tuple && !targets.iter().any(is_open) {
      let required = |elements: &[Element]| {
        let is_required = |element: &&Element| element.kind == ElementKind::Required;
        elements.iter().filter(is_required).count()
      };
      let is_related = if is_source_tuple {
        // The lists have to be able to have the same length.
        let is_longer = !targets.iter().any(is_rest) && (sources.iter().any(is_rest) || sources.len() > targets.len());
        required(&targets) <= required(&sources) && !is_longer
      } else {
        // An array has methods that change it, and a tuple such as `readonly [T]` has a first element.
        let is_readonly = |scope| self.inference.shapes.get(&scope).is_some_and(|shape| shape.is_readonly);
        required(&targets) == 0 || is_readonly(source) || !is_readonly(target)
      };
      if !is_related {
        return Some(());
      }
    }
    let is_alike = |(source, target): (&Element, &Element)| {
      is_rest(source) == is_rest(target) && is_spread(source) == is_spread(target)
    };
    if is_source_tuple && sources.len() == targets.len() && sources.iter().zip(&targets).all(is_alike) {
      for (source, target) in sources.iter().zip(&targets) {
        self.match_types(source.ty.as_ref(), target.ty.as_ref()?, false, found);
      }
      return Some(());
    }
    let start = if is_source_tuple {
      fixed_start(&sources).min(fixed_start(&targets))
    } else {
      0
    };
    let end = if is_source_tuple && targets.iter().any(is_rest) {
      // An element does not belong to both ends.
      fixed_end(&sources)
        .min(fixed_end(&targets))
        .min(sources.len() - start)
        .min(targets.len() - start)
    } else {
      0
    };
    for (source, target) in sources.iter().zip(&targets).take(start) {
      self.match_types(source.ty.as_ref(), target.ty.as_ref()?, false, found);
    }
    let middle = &targets[start..targets.len() - end];
    let between = &sources[start..sources.len() - end];
    if let [rest] = between
      && is_rest(rest)
    {
      // Each element in the middle can have the type of the rest element.
      for target in middle {
        match &target.ty {
          Some(Type::Spread(name)) => {
            let list = self.shape(Shape::array(rest.ty.clone()));
            found.add(name, Some(list), false);
          }
          _ => self.match_types(rest.ty.as_ref(), target.ty.as_ref()?, false, found),
        }
      }
    } else if let [target] = middle
      && is_rest(target)
    {
      if let Some(Type::Spread(name)) = &target.ty {
        let parts = between.iter().cloned().map(Part::Element).collect();
        let list = self.tuple(parts, false);
        let priority = found.priority;
        if targets.last().is_some_and(|last| last.kind == ElementKind::Optional) {
          found.priority |= SPECULATIVE;
        }
        if !list.as_ref().is_some_and(|list| self.has_skipped_function(list)) {
          found.add(name, list, false);
        }
        found.priority = priority;
      } else if !between.is_empty() && !target.ty.iter().any(has_spread) {
        let element = Type::union(between.iter().map(|element| element.ty.clone()));
        self.match_types(element.as_ref(), target.ty.as_ref()?, false, found);
      }
    }
    for index in 1..=end {
      let (source, target) = (&sources[sources.len() - index], &targets[targets.len() - index]);
      self.match_types(source.ty.as_ref(), target.ty.as_ref()?, false, found);
    }
    Some(())
  }

  /// Match signatures from the last one on. The first one of the source counts for the ones that it does not have.
  fn match_signatures(
    &mut self,
    source: &Type,
    targets: &[usize],
    kind: SignatureKind,
    found: &mut Candidates,
  ) -> Option<()> {
    if targets.is_empty() {
      return Some(());
    }
    let sources = self.signatures_of(source, kind)?;
    if sources.is_empty() {
      return Some(());
    }
    if sources.len() > MAX_TYPES || targets.len() > MAX_TYPES {
      return None;
    }
    for (index, target) in targets.iter().enumerate() {
      let source = sources[(sources.len() + index).saturating_sub(targets.len())];
      self.match_signature(source, *target, found)?;
    }
    Some(())
  }

  fn match_signature(&mut self, source: usize, target: usize, found: &mut Candidates) -> Option<()> {
    let source = match found.instantiated.get(&source) {
      Some(applied) => (*applied)?,
      None => self.base_signature(source)?,
    };
    let (from, to) = (
      self.inference.functions[source].clone(),
      self.inference.functions[target].clone(),
    );
    if to.type_params.is_some() {
      return None;
    }
    let is_method = found.is_method;
    found.is_method |= to.is_method;
    found.is_argument = !found.is_argument;
    let is_matched = self.match_parameters(source, &from, &to, found);
    found.is_argument = !found.is_argument;
    found.is_method = is_method;
    is_matched?;
    if let Some(expected) = self.declared_predicate(&to) {
      let Some(annotation) = expected.ty else {
        return Some(());
      };
      if let Some(predicate) = self.declared_predicate(&from)
        && predicate.param == expected.param
        && predicate.is_assertion == expected.is_assertion
        && let Some(ty) = predicate.ty
      {
        let ty = self.type_of(predicate.block, ty);
        let target = self.type_of(expected.block, annotation)?;
        self.match_types(ty.as_ref(), &target, false, found);
      }
      // TypeScript can also infer a test from the body of a function.
      if from.annotation.is_none()
        && from.body.is_some()
        && let Some(index) = expected.param
        && let (tested, Some(ty)) = self.tested_parameter(source, index)?
        && tested == index
      {
        let target = self.type_of(expected.block, annotation)?;
        self.match_types(Some(&ty), &target, false, found);
      }
      return Some(());
    }
    let ty = self.return_type(source);
    match to.annotation {
      Some(annotation) => self.match_annotation(to.block, annotation, ty.as_ref(), false, found),
      None => {
        let result = self.return_type(target)?;
        self.match_types(ty.as_ref(), &result, false, found);
      }
    }
    Some(())
  }

  fn match_parameters(
    &mut self,
    source: usize,
    from: &Signature<'a>,
    to: &Signature<'a>,
    found: &mut Candidates,
  ) -> Option<()> {
    if let Some(target) = self.receiver(to)
      && let Some(source) = self.receiver(from)
    {
      self.match_types(source.as_ref(), &target?, false, found);
    }
    let annotations: Vec<_> = to.params.iter().filter_map(|param| param.annotation).collect();
    let mut uses_names = false;
    for annotation in annotations {
      uses_names |= !self.names_in(to.block, annotation, found).is_empty();
    }
    if !uses_names {
      return Some(());
    }
    // The place of a function gives such a parameter its type.
    let is_open = |param: &Parameter| param.annotation.is_none() && param.inferred.is_none();
    if found.is_call && from.body.is_some() && from.params.iter().any(is_open) {
      let params = from.params.iter().zip(&to.params);
      for (own, param) in params.take_while(|(own, param)| !own.is_rest && !param.is_rest) {
        if !is_open(own) {
          let ty = self.parameter_type(from, own);
          let ty = if own.is_optional { Type::optional(ty) } else { ty };
          self.match_declared(to.block, param.annotation?, param.is_optional, ty.as_ref(), found);
        }
      }
      // A type parameter for all of them gets the list of the parameters, which have the types of its constraint.
      if let Some(rest) = to.params.last().filter(|param| param.is_rest)
        && let Some(target @ Type::Parameter(_)) = self.type_of(to.block, rest.annotation?)
      {
        let ty = self.rest_of_parameters(source, to.params.len() - 1);
        self.match_types(ty.as_ref(), &target, false, found);
      }
      return Some(());
    }
    let arguments = self.arguments(from)?;
    let (rest, params) = match to.params.as_slice() {
      [params @ .., rest] if rest.is_rest => (Some(rest), params),
      params => (None, params),
    };
    let count = if arguments.rest.is_some() {
      params.len()
    } else {
      arguments.count().min(params.len())
    };
    for (index, param) in params.iter().enumerate().take(count) {
      let Some(ty) = arguments.at(index) else { break };
      self.match_declared(to.block, param.annotation?, param.is_optional, ty.as_ref(), found);
    }
    if let Some(rest) = rest {
      let ty = self.rest_of_parameters(source, count);
      self.match_annotation(to.block, rest.annotation?, ty.as_ref(), false, found);
    }
    Some(())
  }
}

pub(super) fn is_nullish(ty: &TsType) -> bool {
  matches!(ty, TsType::TsKeywordType(keyword)
    if matches!(keyword.kind, TsKeywordTypeKind::TsNullKeyword | TsKeywordTypeKind::TsUndefinedKeyword))
}
