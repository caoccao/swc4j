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
//! The signatures of a value with one of several types. TypeScript makes each of them of one function per type: an argument
//! belongs to all of these functions, and the result is the one of any of them.

use std::collections::HashMap;

use swc_common::EqIgnoreSpan;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith};

use super::annotations::{is_intersection, type_name, without_parens};
use super::calls::uses_any;
use super::declarations::{Names, Parameter, Relation, Shape, Signature};
use super::overloads::{CallSite, Selection, skip_assertions};
use super::signatures::SignatureKind;
use super::types::{Literal, MAX_TYPES, Type};
use super::written_types::{array_of, intersection_of, keyword, member_of, union_of};
use crate::symbols::Symbols;

/// The unions of intersections in the parameters of a combined signature that are worth the work.
const MAX_ALTERNATIVES: usize = 25;

/// The parameters of functions with types that the inference can read like the ones of a program.
struct WrittenParameters {
  list: Vec<TsType>,
  /// The number of arguments that a call needs.
  required: usize,
  rest: Option<WrittenRest>,
}

/// The type of all further arguments.
#[derive(Clone)]
enum WrittenRest {
  Element(TsType),
  /// A list that a type parameter stands for, from this position on.
  List(TsType, usize),
}

impl WrittenRest {
  fn at(&self, index: usize) -> TsType {
    match self {
      Self::Element(ty) => ty.clone(),
      Self::List(ty, start) => member_of(ty.clone(), Some(index - start)),
    }
  }

  fn element(self) -> TsType {
    match self {
      Self::Element(ty) => ty,
      Self::List(ty, _) => member_of(ty, None),
    }
  }
}

impl WrittenParameters {
  fn at(&self, index: usize) -> Option<TsType> {
    let rest = || self.rest.as_ref().map(|rest| rest.at(index));
    self.list.get(index).cloned().or_else(rest)
  }

  fn count(&self) -> usize {
    self.list.len() + usize::from(self.rest.is_some())
  }

  /// The parameters of both groups together, with the same quirk as in TypeScript: next to a list of parameters, the last
  /// position belongs to the list.
  fn combined(&self, other: &Self) -> Self {
    let (longest, shorter) = if self.count() >= other.count() {
      (self, other)
    } else {
      (other, self)
    };
    let both = |index: usize| {
      let types = [longest, shorter]
        .into_iter()
        .filter_map(|parameters| parameters.at(index));
      let mut types: Vec<_> = types.collect();
      if types.len() == 1 {
        types.remove(0)
      } else {
        intersection_of(types)
      }
    };
    let mut list: Vec<_> = (0..longest.count()).map(both).collect();
    let rest = match (&longest.rest, &shorter.rest) {
      (Some(_), _) => list.pop().map(WrittenRest::Element),
      (None, Some(rest)) => Some(WrittenRest::Element(rest.at(longest.count()))),
      (None, None) => None,
    };
    Self {
      list,
      required: self.required.max(other.required),
      rest,
    }
  }
}

/// The parts of the intersections in a type, one after the other for each member of its unions. There is no result if these are
/// too many.
fn alternatives(ty: &TsType) -> Option<Vec<Vec<TsType>>> {
  let all = match without_parens(ty) {
    TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty)) => {
      let mut all: Vec<Vec<TsType>> = vec![vec![]];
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
      all
    }
    TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(ty)) => {
      let types = ty.types.iter().map(|ty| alternatives(ty));
      types.collect::<Option<Vec<_>>>()?.concat()
    }
    ty => vec![vec![ty.clone()]],
  };
  (all.len() <= MAX_ALTERNATIVES).then_some(all)
}

/// The type of an element such as `T?` or `a?: T`.
fn optional_element<'t>(element: &'t TsTupleElement, ty: &'t TsType) -> Option<&'t TsType> {
  match (ty, &element.label) {
    (TsType::TsOptionalType(optional), _) => Some(&optional.type_ann),
    (ty, Some(Pat::Ident(label))) if label.optional => Some(ty),
    _ => None,
  }
}

/// Several types together, or the only one.
fn joined(mut types: Vec<TsType>, join: fn(Vec<TsType>) -> TsType) -> TsType {
  if types.len() == 1 { types.remove(0) } else { join(types) }
}

/// Puts other names into a type.
struct Renamer(HashMap<Id, Ident>);

impl Renamer {
  fn renamed(&mut self, ty: &TsType) -> TsType {
    let mut ty = ty.clone();
    ty.visit_mut_with(self);
    ty
  }
}

impl VisitMut for Renamer {
  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if let Some(other) = self.0.get(&id.to_id()) {
      *id = other.clone();
    }
  }
}

/// The names in a type.
#[derive(Default)]
struct UsedNames {
  has_this: bool,
  names: Vec<Id>,
}

impl Visit for UsedNames {
  fn visit_ident(&mut self, id: &Ident) {
    // The parameter `this` is no type.
    if id.sym != "this" {
      self.names.push(id.to_id());
    }
  }

  fn visit_ts_this_type(&mut self, _: &TsThisType) {
    self.has_this = true;
  }
}

impl<'a> Symbols<'a> {
  /// The signatures that TypeScript finds for a value with one of several types.
  pub(super) fn union_signatures(&mut self, types: &[Type]) -> Option<Vec<usize>> {
    let mut lists = vec![];
    for ty in types {
      let functions = self.signatures_of(ty, SignatureKind::Call)?;
      if functions.len() > MAX_TYPES {
        return None;
      }
      lists.push(functions);
    }
    if lists.iter().any(Vec::is_empty) {
      return Some(vec![]);
    }
    let signatures = self.signatures_of_lists(&lists);
    if signatures.is_none() && lists.iter().all(|list| list.len() == 1) {
      // However they belong together, the result is the one of all functions.
      return Some(vec![self.combined_function(&lists.concat())?]);
    }
    signatures
  }

  fn signatures_of_lists(&mut self, lists: &[Vec<usize>]) -> Option<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![];
    for (index, list) in lists.iter().enumerate() {
      for function in list {
        let Some(group) = self.matching_signatures(lists, *function, index)? else {
          continue;
        };
        let mut is_known = false;
        for group in &groups {
          is_known = is_known || self.has_identical_parameters(*function, group[0])?;
        }
        if !is_known {
          groups.push(group);
        }
      }
    }
    if !groups.is_empty() {
      return Some(groups.into_iter().map(|group| self.matched_function(group)).collect());
    }
    // Without a common signature, only one of the types can have several of them.
    let mut overloaded = lists.iter().filter(|list| list.len() > 1);
    let main = match (overloaded.next(), overloaded.next()) {
      (_, Some(_)) => return Some(vec![]),
      (main, None) => main.unwrap_or(&lists[0]),
    };
    let others = lists.iter().filter(|list| !std::ptr::eq(*list, main));
    let others: Vec<_> = others.map(|list| list[0]).collect();
    let mut combined = vec![];
    for function in main {
      let group = [&[*function], others.as_slice()].concat();
      let is_generic = |function: &usize| self.inference.functions[*function].type_params.is_some();
      let generic: Vec<_> = group.iter().copied().filter(is_generic).collect();
      for other in generic.iter().skip(1) {
        if !self.has_identical_type_params(generic[0], *other)? {
          return Some(vec![]);
        }
      }
      combined.push(self.combined_function(&group)?);
    }
    Some(combined)
  }

  /// A signature and the ones that go with it in the other lists. The inner option is none if one of the lists has none.
  fn matching_signatures(&mut self, lists: &[Vec<usize>], function: usize, index: usize) -> Option<Option<Vec<usize>>> {
    if self.inference.functions[function].type_params.is_some() {
      // A generic signature only goes with the same ones, and its result is the one of all of them.
      if index > 0 {
        return Some(None);
      }
      for others in &lists[1..] {
        let mut is_matched = false;
        for other in others {
          is_matched = is_matched || self.has_identical_signature(function, *other)?;
        }
        if !is_matched {
          return Some(None);
        }
      }
      return Some(Some(vec![function]));
    }
    let mut group = vec![function];
    for (position, others) in lists.iter().enumerate() {
      if position != index {
        match self.matching_signature(function, others)? {
          Some(other) if group.contains(&other) => {}
          Some(other) => group.push(other),
          None => return Some(None),
        }
      }
    }
    Some(Some(group))
  }

  /// The signature that has the same parameters as another one, or else one that also accepts all of its arguments.
  fn matching_signature(&mut self, function: usize, others: &[usize]) -> Option<Option<usize>> {
    let is_generic = |symbols: &Self, other: usize| symbols.inference.functions[other].type_params.is_some();
    let others: Vec<_> = others
      .iter()
      .copied()
      .filter(|other| !is_generic(self, *other))
      .collect();
    for other in &others {
      if self.has_identical_parameters(function, *other)? {
        return Some(Some(*other));
      }
    }
    let known = self.inference.functions[function].clone();
    let params = self.arguments(&known)?;
    for other in others {
      let signature = self.inference.functions[other].clone();
      let accepted = self.arguments(&signature)?;
      let mut is_matched = accepted.required() <= params.required();
      if is_matched && let (Some(own), Some(receiver)) = (self.receiver(&known), self.receiver(&signature)) {
        is_matched = self.is_related(Relation::Subtype, &receiver?, &own?)?;
      }
      for index in 0..params.count() {
        if !is_matched {
          break;
        }
        is_matched = match (params.at(index), accepted.at(index)) {
          (Some(ty), Some(accepted)) => self.is_related(Relation::Subtype, &ty?, &accepted?)?,
          // TypeScript reads a missing parameter as `any`.
          _ => true,
        };
      }
      if is_matched {
        return Some(Some(other));
      }
    }
    Some(None)
  }

  /// The signature of functions with the parameters of the first one.
  fn matched_function(&mut self, group: Vec<usize>) -> usize {
    if let [function] = group.as_slice() {
      return *function;
    }
    if let Some(Some(known)) = self.inference.combined_functions.get(&group) {
      return *known;
    }
    let mut signature = Signature {
      is_matched: true,
      parts: group.clone(),
      ..self.inference.functions[group[0]].clone()
    };
    // The object of a call has to be the one of all functions.
    let mut receivers = vec![];
    for function in &group {
      let known = self.inference.functions[*function].clone();
      receivers.extend(self.receiver(&known));
    }
    if !receivers.is_empty() {
      let block = self.type_scope(signature.block);
      let ty = self.intersection(receivers);
      let ty = self.named(block, ty);
      signature.block = block;
      signature.receiver = Some(self.keep_written(ty));
    }
    let function = self.inference.add_signature(signature);
    self.inference.combined_functions.insert(group, Some(function));
    function
  }

  /// The signature that needs an argument for all of these functions. All generic functions have the same type parameters.
  fn combined_function(&mut self, group: &[usize]) -> Option<usize> {
    if let Some(known) = self.inference.combined_functions.get(group) {
      return *known;
    }
    let signature = self.combined_functions(group);
    let function = signature.map(|signature| self.inference.add_signature(signature));
    self.inference.combined_functions.insert(group.to_vec(), function);
    function
  }

  fn combined_functions(&mut self, group: &[usize]) -> Option<Signature<'a>> {
    self.inference.spend()?;
    let signatures: Vec<_> = group
      .iter()
      .map(|function| self.inference.functions[*function].clone())
      .collect();
    let base = signatures.iter().find(|signature| signature.type_params.is_some());
    let base = base.unwrap_or(&signatures[0]);
    let block = self.type_scope(base.block);
    let names = base.type_params.iter().flat_map(|params| &params.params);
    let names: Vec<_> = names.map(|param| param.name.to_id()).collect();
    // The type parameters that only stand for objects.
    let mut objects = vec![];
    if let Some(params) = base.type_params {
      let scope = self.parameter_scope(base.block, params);
      for param in &params.params {
        let constraint = param.constraint.as_deref().and_then(|ty| self.type_of(scope, ty));
        if constraint.is_some_and(|ty| self.has_only_objects(&ty)) {
          objects.push(param.name.to_id());
        }
      }
    }
    let mut has_type_params = false;
    let mut combined: Option<WrittenParameters> = None;
    let mut receivers = vec![];
    for signature in &signatures {
      let parameters = self.written_parameters(signature, base, block)?;
      if let Some(receiver) = signature.receiver {
        let is_foreign = receivers.is_empty() && has_type_params && signature.type_params.is_some();
        receivers.push(match signature.type_params {
          // TypeScript forgets here that the type parameters of the function are the ones of the others.
          Some(params) if is_foreign => {
            let names = params.params.iter().map(|param| {
              let id = param.name.to_id();
              let ty = Some(Type::Parameter(id.clone()));
              (id, self.name_of_type(block, ty))
            });
            Renamer(names.collect()).renamed(receiver?)
          }
          Some(_) => self.renamer(signature, base, block)?.renamed(receiver?),
          None => {
            let ty = self.receiver(signature)?;
            self.named(block, ty)
          }
        });
      }
      has_type_params |= signature.type_params.is_some();
      let Some(known) = combined else {
        combined = Some(parameters);
        continue;
      };
      // TypeScript combines two functions at a time, so that the types of the first ones already exclude each other.
      let mut parameters = known.combined(&parameters);
      for ty in &mut parameters.list {
        *ty = self.distributed(block, ty, &names, &objects)?;
      }
      if let Some(WrittenRest::Element(ty)) = &mut parameters.rest {
        *ty = self.distributed(block, ty, &names, &objects)?;
      }
      combined = Some(parameters);
    }
    let combined = combined?;
    let mut params = vec![];
    for ty in &combined.list {
      let ty = self.distributed(block, ty, &names, &objects)?;
      let annotation = self.keep_written(ty)?;
      params.push(Parameter::with_annotation(annotation, false, false));
    }
    if let Some(ty) = combined.rest {
      let ty = self.distributed(block, &ty.element(), &names, &objects)?;
      let annotation = self.keep_written(array_of(ty))?;
      params.push(Parameter::with_annotation(annotation, false, true));
    }
    let receiver = match receivers.len() {
      0 => None,
      1 => Some(self.keep_written(receivers.remove(0))),
      _ => Some(self.keep_written(intersection_of(receivers))),
    };
    Some(Signature {
      annotation: base.annotation,
      block,
      declaration: signatures[0].declaration.clone(),
      params,
      parts: group.to_vec(),
      receiver,
      required: Some(combined.required),
      type_params: base.type_params,
      ..Default::default()
    })
  }

  /// The parts of a union without `undefined`, if it has that.
  fn without_undefined(&mut self, block: usize, ty: &TsType, names: &[Id]) -> Option<TsType> {
    let undefined = Type::fixed(Literal::Undefined);
    let is_undefined = |ty: &Type| ty.is_same(&undefined);
    if !uses_any(ty, names) {
      let written = self.keep_written(ty.clone())?;
      let ty = self.type_of(block, written)?;
      let has_undefined = ty.members().len() > 1 && ty.members().iter().any(is_undefined);
      return has_undefined.then(|| self.named(block, Some(ty.without(is_undefined))));
    }
    let TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) = without_parens(ty) else {
      return None;
    };
    let mut types = vec![];
    for ty in &union.types {
      let known = match uses_any(ty, names) {
        true => None,
        false => {
          let written = self.keep_written((**ty).clone())?;
          self.type_of(block, written)
        }
      };
      if !known.is_some_and(|ty| is_undefined(&ty)) {
        types.push((**ty).clone());
      }
    }
    (types.len() < union.types.len() && !types.is_empty()).then(|| joined(types, union_of))
  }

  /// The same type with the intersections inside of the unions, as TypeScript has them, and without the ones that have no value.
  fn distributed(&mut self, block: usize, ty: &TsType, names: &[Id], objects: &[Id]) -> Option<TsType> {
    if let TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty)) = without_parens(ty) {
      // `(A | undefined) & (B | undefined)` is `A & B | undefined`.
      let parts = ty.types.iter().map(|ty| self.without_undefined(block, ty, names));
      if let Some(parts) = parts.collect::<Option<Vec<_>>>() {
        let rest = self.distributed(block, &intersection_of(parts), names, objects)?;
        return Some(union_of(vec![rest, keyword(TsKeywordTypeKind::TsUndefinedKeyword)]));
      }
    }
    let mut types: Vec<TsType> = vec![];
    for parts in alternatives(ty)? {
      let mut known = vec![];
      let mut generic: Vec<TsType> = vec![];
      for part in parts {
        if !uses_any(&part, names) {
          let part = self.keep_written(part)?;
          known.push(self.type_of(block, part));
        } else if !generic.iter().any(|other| other.eq_ignore_span(&part)) {
          generic.push(part);
        }
      }
      if known.is_empty() {
        types.push(joined(generic, intersection_of));
        continue;
      }
      let known = self.intersection(known);
      match &known {
        Some(ty) if ty.is_never() => continue,
        Some(Type::Unknown) if !generic.is_empty() => {}
        // `T & object` is `T` if the constraint of `T` says so.
        Some(Type::NonPrimitive)
          if let [part] = generic.as_slice()
            && let Some(name) = type_name(part)
            && objects.contains(&name) => {}
        Some(ty) if ty.is_any() => generic = vec![keyword(TsKeywordTypeKind::TsAnyKeyword)],
        _ => generic.push(self.named(block, known)),
      }
      let ty = joined(generic, intersection_of);
      if !types.iter().any(|other| other.eq_ignore_span(&ty)) {
        types.push(ty);
      }
    }
    Some(if types.is_empty() {
      keyword(TsKeywordTypeKind::TsNeverKeyword)
    } else {
      joined(types, union_of)
    })
  }

  /// The names that the types of a generic function have in the scope of a combined signature, which has the type parameters of
  /// `base`.
  fn renamer(&mut self, signature: &Signature<'a>, base: &Signature<'a>, block: usize) -> Option<Renamer> {
    let own = signature.type_params?.params.iter();
    let names = own.zip(&base.type_params?.params);
    let names = names.map(|(own, other)| (own.name.to_id(), other.name.clone()));
    let mut names: HashMap<_, _> = names.collect();
    if signature.block != base.block {
      // The other names can stand for types that only the scope of the function knows.
      let mut used = UsedNames::default();
      let annotations = signature.params.iter().filter_map(|param| param.annotation);
      annotations
        .chain(signature.receiver.flatten())
        .for_each(|annotation| annotation.visit_with(&mut used));
      if used.has_this {
        return None;
      }
      for name in used.names {
        if !names.contains_key(&name)
          && let Some(ty) = self.type_argument(signature.block, &name)
        {
          let id = self.name_of_type(block, ty);
          names.insert(name, id);
        }
      }
    }
    Some(Renamer(names))
  }

  /// The types of the parameters of a function in the scope of a combined signature, with the type parameters of `base`.
  fn written_parameters(
    &mut self,
    signature: &Signature<'a>,
    base: &Signature<'a>,
    block: usize,
  ) -> Option<WrittenParameters> {
    let Some(mut renamer) = self.renamer(signature, base, block) else {
      let arguments = self.arguments(signature)?;
      if arguments.has_end {
        return None;
      }
      let count = arguments.count() - usize::from(arguments.rest.is_some());
      let list = (0..count).map(|index| self.named(block, arguments.at(index).flatten()));
      // TypeScript does not count the elements of a rest parameter here, also if they are no optional ones.
      let mut declared = signature.params.iter();
      let last = declared.rposition(|param| !param.is_optional && !param.is_rest);
      return Some(WrittenParameters {
        list: list.collect(),
        required: last.map_or(0, |index| index + 1),
        rest: arguments
          .rest
          .clone()
          .map(|ty| WrittenRest::Element(self.named(block, ty))),
      });
    };
    let mut list = vec![];
    let mut rest = None;
    let mut required = 0;
    let own = signature
      .type_params
      .map(|params| self.parameter_scope(signature.block, params));
    for param in &signature.params {
      let mut ty = renamer.renamed(param.annotation?);
      if !param.is_rest
        && is_intersection(param.annotation?)
        && let Some(own) = own
        && self.open_type(own, param.annotation?).is_some_and(|ty| ty.is_never())
      {
        // Such a type has no value, whatever the other functions have at its position.
        ty = keyword(TsKeywordTypeKind::TsNeverKeyword);
      }
      if !param.is_rest {
        required = if param.is_optional { required } else { list.len() + 1 };
        list.push(if param.is_optional {
          union_of(vec![ty, keyword(TsKeywordTypeKind::TsUndefinedKeyword)])
        } else {
          ty
        });
        continue;
      }
      rest = Some(match without_parens(&ty) {
        TsType::TsArrayType(array) => WrittenRest::Element((*array.elem_type).clone()),
        TsType::TsTupleType(tuple) => {
          // The elements after the first list belong together.
          let mut types = vec![];
          for element in &tuple.elem_types {
            match &*element.ty {
              TsType::TsRestType(rest) => types.push(member_of((*rest.type_ann).clone(), None)),
              ty if let Some(ty) = optional_element(element, ty) => {
                let ty = union_of(vec![ty.clone(), keyword(TsKeywordTypeKind::TsUndefinedKeyword)]);
                if types.is_empty() {
                  list.push(ty)
                } else {
                  types.push(ty)
                }
              }
              // TypeScript does not count the elements of a rest parameter here, also if they are no optional ones.
              ty if types.is_empty() => list.push(ty.clone()),
              ty => types.push(ty.clone()),
            }
          }
          WrittenRest::Element(match types.len() {
            0 => continue,
            1 => types.remove(0),
            _ => union_of(types),
          })
        }
        ty => WrittenRest::List(ty.clone(), list.len()),
      });
    }
    Some(WrittenParameters { list, required, rest })
  }

  /// The type arguments of a combined signature for one of its functions.
  fn arguments_of_part(&mut self, combined: &Signature<'a>, function: usize, scope: usize) -> Option<Selection> {
    let part = &self.inference.functions[function];
    let (block, type_params) = (part.block, part.type_params);
    let scope = match (type_params, combined.type_params) {
      (Some(own), Some(params)) => {
        let args = params.params.iter();
        let args: Vec<_> = args
          .map(|param| self.type_argument(scope, &param.name.to_id()).flatten())
          .collect();
        self.apply(block, own, &args)
      }
      _ => block,
    };
    Some(Selection { function, scope })
  }

  /// The result of any of the functions that make a signature.
  pub(super) fn result_of_parts(&mut self, site: &CallSite<'a>, selection: Selection) -> Option<Type> {
    let combined = self.inference.functions[selection.function].clone();
    let mut results = vec![];
    for function in &combined.parts {
      let part = self.arguments_of_part(&combined, *function, selection.scope)?;
      results.push(self.selected_result(site, part));
    }
    self.union_of_results(results)
  }

  /// The method of `(string | number)[]` that a program calls for a value of the type `string[] | number[]`. TypeScript only
  /// looks at it if the methods of the arrays have no signature in common.
  pub(super) fn shared_array_method(&mut self, block: usize, callee: &'a Expr) -> Option<Type> {
    let member = match skip_assertions(callee) {
      Expr::Member(member) => member,
      Expr::OptChain(chain) => chain.base.as_member()?,
      _ => return None,
    };
    let name = match &member.prop {
      MemberProp::Ident(name) => name.sym.clone(),
      MemberProp::Computed(key) => match self.names(block, &key.expr) {
        Names::Known(name) => name,
        _ => return None,
      },
      MemberProp::PrivateName(_) => return None,
    };
    let ty = self.expression_type(block, &member.obj)?.without_nullish();
    let mut elements = vec![];
    let mut is_readonly = false;
    for ty in ty.members() {
      let Type::Object(scope) = ty.plain() else { return None };
      if !self.inference.shapes.get(scope)?.is_list() {
        return None;
      }
      is_readonly |= !self.is_mutable_list(ty);
      elements.push(self.element(ty));
    }
    let shape = Shape {
      is_readonly,
      ..Shape::array(Type::union(elements))
    };
    let list = self.shape(shape);
    self.member(&list, &name)
  }
}
