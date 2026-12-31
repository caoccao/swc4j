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

//! Infers the type arguments of a call from its arguments.
//!
//! TypeScript reads the arguments twice. The first time, it skips generic functions and the functions whose parameters get
//! their types from the call. The second time, it only reads these, one after the other. Such a function needs the types of
//! its parameters, which fixes the type parameters in them. No later argument can change these anymore, not even the result
//! of the function itself.

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::annotations::{checked_types, is_constraint, is_intersection, key_operand, without_parens};
use super::calls::{used_names, uses_any};
use super::candidates::{Candidate, Candidates};
use super::declarations::{
  CommonType, FunctionBody, Kind, Names, OpenParameter, Relation, Signature, pattern_annotation,
};
use super::lists::{Element, ElementKind, Part};
use super::overloads::{Argument, CallReceiver, CallSite, Skipped, is_context_sensitive, is_sensitive_function};
use super::relations::any;
use super::replay::{ReplayArgument, ReplayCall, ReplayPlace, without_const_assertion};
use super::signatures::SignatureKind;
use super::substitution::{WaitingType, WaitingValue};
use super::types::{Literal, MAX_TYPES, Type};
use crate::symbols::Symbols;

/// What a call knows about a type parameter before it reads the arguments.
struct TypeParameter {
  /// The outer option is none without a constraint, and the inner one if it is not known.
  constraint: Option<Option<Type>>,
  /// The type parameter that is the constraint.
  constraint_name: Option<Id>,
  /// Whether the constraint keeps literal types, if it is known.
  has_primitive: Option<bool>,
  is_const: bool,
  /// Whether the constraint names type parameters of the same call.
  is_dependent: bool,
  /// Whether it stands for keys, e.g. `K extends keyof T`, which keep their literal types.
  is_key: bool,
  /// Whether the result can be the type parameter itself, which keeps the literal types of the arguments.
  is_result: bool,
  name: Id,
}

/// The arguments of a call that belong to a parameter.
#[derive(Clone, Copy)]
struct ArgumentPlace<'a> {
  /// The type of the parameter, or of an element of it after `...`.
  annotation: &'a TsType,
  index: usize,
  /// Whether these are all arguments from the index on, for a parameter whose type is not an array.
  is_list: bool,
  param: usize,
}

/// A function in an object or an array literal.
#[derive(Clone, Copy)]
enum LiteralFunction<'a> {
  Expr(&'a Expr),
  Method(&'a Function),
}

/// What a call knows while it reads its arguments.
struct CallInference<'s, 'a> {
  /// The scope in which the type parameters stand for what the place of the result asks for.
  expected_scope: usize,
  found: Candidates,
  names: Vec<Id>,
  /// The scope in which they stand for themselves.
  own_scope: usize,
  params: Vec<TypeParameter>,
  /// What the place of the result says about them.
  results: Candidates,
  signature: &'s Signature<'a>,
  site: &'s CallSite<'a>,
  /// The functions in the current literal that already have a context, and the types of their places.
  sites: Vec<(LiteralFunction<'a>, Type)>,
  /// The scope in which they stand for something with their constraints.
  stand_ins: usize,
  type_params: &'a TsTypeParamDecl,
  /// The type parameters for which the place of the result asks for something that is not known.
  unclear: Vec<Id>,
}

impl<'a> CallInference<'_, 'a> {
  fn arg(&self, index: usize) -> Option<Argument<'a>> {
    self.site.args.get(index).cloned()
  }
}

impl<'a> Symbols<'a> {
  pub(super) fn is_open_parameter(&self, name: &Id) -> bool {
    self.inference.open_params.iter().any(|open| open.name == *name)
  }

  /// The types that the place for the result asks of the type parameters if no argument tells them.
  fn expected_results(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    parameters: usize,
    names: &[Id],
  ) -> Option<Candidates> {
    if let Some(args) = &site.open_args {
      let mut found = Candidates::new(names.to_vec(), true);
      for (name, ty) in names.iter().zip(args) {
        found.add_known(name, ty.clone());
      }
      found.remove_never();
      return Some(found);
    }
    let result = site.result.as_ref()?;
    let open = self.parameters_of(result);
    if !open.iter().any(|name| self.is_open_parameter(name)) {
      return None;
    }
    let mut found = Candidates::new(names.to_vec(), true);
    if let Some(annotation) = signature.annotation
      && !annotation.is_ts_type_predicate()
      && let Some(result) = self.without_open_parameters(result)
      && !matches!(result, Type::Any | Type::Unknown)
    {
      self.infer(parameters, annotation, Some(&result), true, &mut found);
      found.remove_never();
    }
    Some(found)
  }

  /// The type that the place for the result asks of a type parameter, e.g. `"a" | "b"` in `const s: Set<"a" | "b"> = new Set()`.
  fn expected_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    parameters: usize,
    names: &[Id],
  ) -> Candidates {
    let mut found = Candidates::new(names.to_vec(), true);
    if let Some(args) = &site.result_args {
      for (name, ty) in names.iter().zip(args) {
        found.add_known(name, ty.clone());
      }
    }
    if let Some(annotation) = signature.annotation
      && !annotation.is_ts_type_predicate()
      && let Some(result) = &site.result
      && let Some(result) = self.with_context_arguments(result)
      && !matches!(result, Type::Any | Type::Unknown)
    {
      self.infer(parameters, annotation, Some(&result), true, &mut found);
    }
    found
  }

  /// The type arguments that follow from the arguments of a call.
  pub(super) fn infer_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
  ) -> Vec<Option<Type>> {
    self.resolving(site, |symbols| symbols.inferred_arguments(site, signature, type_params))
  }

  fn inferred_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
  ) -> Vec<Option<Type>> {
    let scope = signature.block;
    let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
    let parameters = self.parameter_scope(scope, type_params);
    for param in &type_params.params {
      let constraint = param.constraint.as_deref();
      // It can name the other type parameters, e.g. `U` in `T extends U[]`.
      let is_dependent = constraint.is_some_and(|constraint| !used_names(constraint, &names).is_empty());
      let block = if is_dependent { parameters } else { scope };
      self
        .inference
        .call_constraints
        .insert(param.name.to_id(), (block, constraint));
    }
    let mut params = vec![];
    for (param, name) in type_params.params.iter().zip(&names) {
      let (block, constraint) = self.inference.call_constraints[name];
      let is_dependent = block != scope;
      let constraint = constraint.map(|ty| self.constraint_for(signature, block, ty));
      if param.is_const {
        self.inference.const_params.insert(name.clone());
      }
      let has_primitive = match param.constraint.as_deref() {
        Some(annotation) => self.has_primitive(block, annotation, constraint.as_ref().and_then(Option::as_ref), &names),
        None => Some(false),
      };
      let constraint_name = match param.constraint.as_deref().map(without_parens) {
        Some(TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(name),
          type_params: None,
          ..
        })) => Some(name.to_id()).filter(|name| names.contains(name)),
        _ => None,
      };
      params.push(TypeParameter {
        constraint,
        constraint_name,
        has_primitive,
        is_const: param.is_const,
        is_dependent,
        is_key: param.constraint.as_deref().is_some_and(is_key_type),
        is_result: !site.is_instance && self.is_whole_result(parameters, signature, name),
        name: name.clone(),
      });
    }
    // The place for the result decides if no argument does, and it keeps the literal types that it names.
    let mut results = self.expected_arguments(site, signature, parameters, &names);
    let mut expected = vec![];
    let mut has_result = false;
    let mut unclear = vec![];
    for param in &params {
      let candidates = results.candidates(&param.name);
      let ty = Type::union(candidates.iter().map(|candidate| candidate.ty.clone()));
      let is_known = !candidates.is_empty() && !param.is_const;
      has_result |= is_known;
      let ty = match (ty, &param.constraint) {
        (Some(ty), Some(Some(constraint))) if is_known && !param.is_dependent => {
          self.limited_argument(ty, None, constraint.clone())
        }
        // The literals of another argument do not keep the ones of this call.
        (Some(ty), _) if param.is_result => Some(ty.widen()),
        (ty, _) => ty,
      };
      let is_result = site.is_unclear
        && signature
          .annotation
          .is_some_and(|ty| uses_any(ty, std::slice::from_ref(&param.name)));
      if is_known && ty.is_none() || is_result {
        unclear.push(param.name.clone());
      }
      expected.push(match ty {
        Some(ty) if is_known => Some(ty),
        _ => Some(Type::Parameter(param.name.clone())),
      });
    }
    let expected_scope = if has_result {
      self.apply(scope, type_params, &expected)
    } else {
      parameters
    };
    if let Some(known) = self.expected_results(site, signature, parameters, &names) {
      results = known;
    }
    let outer = self.inference.open_params.len();
    let places = names.iter().zip(expected).map(|(name, place)| OpenParameter {
      call: outer,
      context: None,
      known: None,
      name: name.clone(),
      place: Some(place).filter(|ty| ty.as_ref().is_none_or(|ty| ty.as_parameter() != Some(name))),
    });
    self.inference.open_params.extend(places);
    let mut found = Candidates::new(names.clone(), true);
    let written = self.written_results(signature, parameters);
    found.returns_function = written.into_iter().any(|ty| {
      let Some(ty) = ty else { return true };
      let signatures = |ty: &Type| match ty.plain() {
        Type::Function(_) | Type::Library(_) | Type::Object(_) | Type::Waiting(_) => {
          let signatures = [SignatureKind::Call, SignatureKind::Construct].map(|kind| self.signatures_of(ty, kind));
          signatures
            .iter()
            .any(|signatures| signatures.as_ref().is_none_or(|signatures| !signatures.is_empty()))
        }
        _ => false,
      };
      ty.members().iter().any(signatures)
    });
    let stand_ins: Vec<_> = params
      .iter()
      .map(|param| match &param.constraint {
        _ if param.is_const => Some(Type::Parameter(param.name.clone())),
        _ if param.is_key => Some(Type::string("")),
        Some(constraint) => stand_in(constraint.as_ref()?),
        None => Some(Type::Unknown),
      })
      .collect();
    let stand_ins = self.apply(scope, type_params, &stand_ins);
    let [expected_scope, own_scope, stand_ins] =
      [expected_scope, parameters, stand_ins].map(|scope| self.parameter_block(signature, scope));
    let mut call = CallInference {
      expected_scope,
      found,
      names,
      own_scope,
      params,
      results,
      signature,
      site,
      sites: vec![],
      stand_ins,
      type_params,
      unclear,
    };
    let replayed = self.replayed_arguments(&call);
    if replayed.len() < call.names.len() {
      self.infer_from_arguments(&mut call);
    }
    self.inference.open_params.truncate(outer);
    let is_replayed = |index: usize| replayed.iter().find(|(other, _)| *other == index);
    if (0..call.names.len()).all(|index| is_replayed(index).is_some()) {
      return replayed.into_iter().map(|(_, ty)| ty).collect();
    }
    let mut args = self.current_arguments(&call, &[]);
    for (index, ty) in replayed {
      args[index] = ty;
    }
    args
  }

  /// The type arguments that each depend on a single list, by the indexes of their type parameters.
  fn replayed_arguments(&mut self, call: &CallInference<'_, 'a>) -> Vec<(usize, Option<Type>)> {
    let site = call.site;
    let is_plain = !site.is_overload && !site.is_unclear && site.skipped == Skipped::None;
    if !is_plain || site.result.is_some() || site.result_args.is_some() || site.open_args.is_some() {
      return vec![];
    }
    if let Some(Some(receiver)) = call.signature.receiver
      && uses_any(receiver, &call.names)
    {
      return vec![];
    }
    let places = self.argument_places(call);
    let used: Vec<_> = places
      .iter()
      .map(|place| {
        let mut names = used_names(place.annotation, &call.names);
        // The keys belong to the object of the same mapped type.
        names.sort_by_key(|name| call.names.iter().position(|other| other == name));
        names.dedup();
        names
      })
      .collect();
    let mut args = vec![];
    let mut is_done = vec![false; places.len()];
    for position in 0..places.len() {
      if is_done[position] {
        continue;
      }
      let names = &used[position];
      let is_linked = |others: &Vec<Id>| names.iter().any(|name| others.contains(name));
      let linked: Vec<_> = (0..places.len()).filter(|other| is_linked(&used[*other])).collect();
      let mut group = vec![];
      for other in linked {
        is_done[other] = true;
        group.push(places[other]);
        if used[other] != *names {
          // They tell more about one of the type parameters.
          group.clear();
          break;
        }
      }
      args.extend(self.replayed_group(call, &group, names).into_iter().flatten());
    }
    args.sort_by_key(|(index, _)| *index);
    args
  }

  /// The type arguments that follow from these places, which have the same type parameters.
  fn replayed_group(
    &mut self,
    call: &CallInference<'_, 'a>,
    group: &[ArgumentPlace<'a>],
    names: &[Id],
  ) -> Option<Vec<(usize, Option<Type>)>> {
    let indexes = names
      .iter()
      .map(|name| call.names.iter().position(|other| other == name));
    let indexes: Vec<_> = indexes.collect::<Option<_>>()?;
    // The constraint of another type parameter also compares the type arguments, unless it only has the keys.
    let is_compared = |param: &TsTypeParam| match param.constraint.as_deref() {
      Some(constraint) => uses_any(constraint, names) && key_operand(constraint).is_none(),
      None => false,
    };
    let mut others = call.type_params.params.iter().enumerate();
    if others.any(|(index, param)| !indexes.contains(&index) && is_compared(param)) {
      return None;
    }
    let mut arguments = vec![];
    for place in group {
      let Some(Argument::Expr(expr)) = call.arg(place.index) else {
        return None;
      };
      if place.is_list || call.signature.params[place.param].is_optional {
        return None;
      }
      arguments.push(ReplayArgument {
        expr,
        places: self.replay_places(call, place, names, &indexes)?,
      });
    }
    // The other rules know the types of values without any parts.
    if !arguments
      .iter()
      .any(|argument| self.has_list(call.site.block, argument.expr))
    {
      return None;
    }
    let params: Vec<_> = indexes.iter().map(|index| &call.type_params.params[*index]).collect();
    let ty = self.replay_call(&ReplayCall {
      arguments,
      block: call.site.block,
      is_result: call.params[*indexes.first()?].is_result,
      params: params.clone(),
      scope: call.own_scope,
    })?;
    let mut args = vec![(indexes[0], Some(ty.clone()))];
    if let ([_, index], [_, param]) = (indexes.as_slice(), params.as_slice()) {
      let mut types = vec![None; call.names.len()];
      types[indexes[0]] = Some(ty);
      let scope = self.apply(call.signature.block, call.type_params, &types);
      args.push((*index, self.type_of(scope, param.constraint.as_deref()?)));
    }
    Some(args)
  }

  /// The number of parameters that a combined signature has, and whether it has a rest parameter.
  fn combined_length(&self, functions: &[usize]) -> (usize, bool) {
    let lengths = functions.iter().map(|function| {
      let params = &self.inference.functions[*function].params;
      (params.len(), params.last().is_some_and(|param| param.is_rest))
    });
    let combined = lengths.reduce(|left, right| {
      let longest = if left.0 >= right.0 { left } else { right };
      let has_rest = left.1 || right.1;
      (longest.0 + usize::from(has_rest && !longest.1), has_rest)
    });
    combined.unwrap_or_default()
  }

  /// The functions with a parameter for an argument, and its position. TypeScript combines two signatures at a time. The last
  /// parameter of the longer one takes all other arguments if it is a rest parameter, also with the type that the other
  /// signature has at this position.
  fn combined_positions(&self, functions: &[usize], index: usize) -> Vec<(usize, usize)> {
    let Some((last, others)) = functions.split_last() else {
      return vec![];
    };
    if others.is_empty() {
      return vec![(*last, index)];
    }
    let (left, right) = (self.combined_length(others), self.combined_length(&[*last]));
    let longest = if left.0 >= right.0 { left } else { right };
    let has_rest = left.1 || right.1;
    if has_rest && !longest.1 && index >= longest.0 {
      // Only the shorter one has a parameter for it.
      return if left.0 >= right.0 {
        vec![(*last, longest.0)]
      } else {
        self.combined_positions(others, longest.0)
      };
    }
    let index = if longest.1 { index.min(longest.0 - 1) } else { index };
    let mut positions = self.combined_positions(others, index);
    positions.push((*last, index));
    positions
  }

  /// The places of an argument in the functions that a call belongs to.
  fn replay_places(
    &mut self,
    call: &CallInference<'_, 'a>,
    place: &ArgumentPlace<'a>,
    names: &[Id],
    indexes: &[usize],
  ) -> Option<Vec<ReplayPlace<'a>>> {
    let mut places = vec![];
    if call.signature.parts.is_empty() || call.signature.is_matched {
      places.push(ReplayPlace {
        annotation: place.annotation,
        names: names.to_vec(),
        scope: call.own_scope,
      });
      return Some(places);
    }
    for (function, index) in self.combined_positions(&call.signature.parts, place.index) {
      let signature = self.inference.functions[function].clone();
      let rest = signature.params.last().filter(|param| param.is_rest);
      let Some(param) = signature.params.get(index).or(rest) else {
        // This function says nothing about the argument.
        continue;
      };
      if param.is_optional {
        return None;
      }
      let (names, scope) = match signature.type_params {
        Some(params) => {
          let names = indexes
            .iter()
            .map(|index| Some(params.params.get(*index)?.name.to_id()));
          let names = names.collect::<Option<_>>()?;
          (names, self.parameter_scope(signature.block, params))
        }
        None => (vec![], signature.block),
      };
      let scope = self.parameter_block(&signature, scope);
      let annotation = if param.is_rest {
        self.element_annotation(scope, param.annotation?)?
      } else {
        param.annotation?
      };
      places.push(ReplayPlace {
        annotation,
        names,
        scope,
      });
    }
    Some(places)
  }

  /// The type arguments that the arguments so far tell. The given names are fixed now.
  fn current_arguments(&mut self, call: &CallInference<'_, 'a>, fixed: &[Id]) -> Vec<Option<Type>> {
    let mut known = vec![None; call.params.len()];
    (0..call.params.len())
      .map(|index| self.current_argument(call, index, fixed, &mut known))
      .collect()
  }

  fn current_argument(
    &mut self,
    call: &CallInference<'_, 'a>,
    index: usize,
    fixed: &[Id],
    known: &mut Vec<Option<Option<Type>>>,
  ) -> Option<Type> {
    if let Some(ty) = &known[index] {
      return ty.clone();
    }
    let (param, decl) = (&call.params[index], &call.type_params.params[index]);
    if let Some(ty) = call.found.fixed(&param.name) {
      known[index] = Some(ty.clone());
      return ty;
    }
    // The constraint can use the type parameter itself.
    known[index] = Some(None);
    let is_fixed = fixed.contains(&param.name);
    let mut candidates = call.found.best(&param.name);
    // The place for the result decides if no argument does.
    let is_result = candidates.is_empty();
    if is_result {
      candidates = call.results.best(&param.name);
    }
    let ty = if !candidates.is_empty() {
      let mut limited = vec![];
      for other in call
        .params
        .iter()
        .filter(|other| other.constraint_name.as_ref() == Some(&param.name))
      {
        limited.extend(call.found.best(&other.name));
      }
      self.inferred_type(param, candidates, limited, is_fixed)
    } else if let Some(default) = decl.default.as_deref() {
      // The default can use the arguments before it.
      let args: Vec<_> = (0..index)
        .map(|index| self.current_argument(call, index, fixed, known))
        .collect();
      let scope = self.apply(call.signature.block, call.type_params, &args);
      self.type_of(scope, default).map(|ty| (ty, None))
    } else {
      known[index] = Some(Some(Type::Unknown));
      let ty = match &param.constraint {
        Some(_) => self.applied_constraint(call, index, fixed, known),
        None => Some(Type::Unknown),
      };
      known[index] = Some(ty.clone());
      return ty;
    };
    let ty = match ty {
      Some((ty, fallback)) if decl.constraint.is_some() => {
        known[index] = Some(Some(ty.clone()));
        let constraint = self.applied_constraint(call, index, fixed, known);
        constraint.and_then(|constraint| self.limited_argument(ty, fallback, constraint))
      }
      ty => ty.map(|(ty, _)| ty),
    };
    known[index] = Some(ty.clone());
    ty
  }

  /// The constraint of a type parameter with the other type arguments.
  fn applied_constraint(
    &mut self,
    call: &CallInference<'_, 'a>,
    index: usize,
    fixed: &[Id],
    known: &mut Vec<Option<Option<Type>>>,
  ) -> Option<Type> {
    let constraint = call.type_params.params[index].constraint.as_deref()?;
    let used = used_names(constraint, &call.names);
    if used.is_empty() {
      return self.constraint_for(call.signature, call.signature.block, constraint);
    }
    let mut args = vec![None; call.names.len()];
    for (index, name) in call.names.iter().enumerate() {
      if used.contains(name) {
        args[index] = Some(self.current_argument(call, index, fixed, known)?);
      }
    }
    let scope = self.apply(call.signature.block, call.type_params, &args);
    self.constraint_for(call.signature, scope, constraint)
  }

  /// The type of a constraint, in which `this` stands for the object of the method.
  fn constraint_for(&mut self, signature: &Signature<'a>, scope: usize, constraint: &'a TsType) -> Option<Type> {
    let ty = self.type_of(scope, constraint)?;
    match &signature.object {
      Some(object) if self.mentions_receiver_type(&ty)? => self.with_receiver(&ty, object),
      _ => Some(ty),
    }
  }

  /// TypeScript takes the constraint if the inferred type does not belong to it.
  fn limited_argument(&mut self, ty: Type, fallback: Option<Type>, constraint: Type) -> Option<Type> {
    // In its own code, a generic function can get a value of its type parameter.
    if let Type::Parameter(id) = &ty
      && let Some(limit) = self.constraint_or_unknown(id)
      && self.is_assignable(&limit, &constraint)?
    {
      return Some(ty);
    }
    if ty.is_any() || self.is_assignable(&ty, &constraint)? {
      return Some(ty);
    }
    match fallback {
      Some(fallback) if self.is_assignable(&fallback, &constraint)? => Some(fallback),
      _ => Some(constraint),
    }
  }

  /// Read the arguments with the types of the parameters, and match them.
  fn infer_from_arguments(&mut self, call: &mut CallInference<'_, 'a>) {
    self.infer_receiver(call);
    let site = call.site;
    let asked = match site.skipped {
      Skipped::From(index) => Some(index),
      _ => None,
    };
    let mut later = vec![];
    for place in self.argument_places(call) {
      if place.is_list {
        let mut is_later = false;
        for index in place.index..site.args.len() {
          is_later |= asked == Some(index) || self.is_read_later(call, &ArgumentPlace { index, ..place });
        }
        if is_later {
          self.infer_from_known_arguments(call, &place);
          later.push(place);
        } else {
          self.infer_from_argument(call, &place);
        }
        continue;
      }
      let is_asked = asked == Some(place.index);
      let expr = match call.arg(place.index) {
        Some(Argument::Expr(expr)) => Some(expr),
        _ => None,
      };
      if let Some(expr) = expr
        && (is_asked || is_context_sensitive(expr) && !site.is_ordered)
      {
        // The type of a whole function does not need its result.
        let is_value =
          is_asked && is_function(expr) && !is_context_sensitive(expr) && !self.whole_names(call, &place).is_empty();
        if is_value {
          self.infer_from_argument(call, &place);
          if !self.is_free_parameter(place.annotation) {
            // TypeScript has not read the next arguments yet.
            return;
          }
        } else {
          let target = self.place_type(call.own_scope, place.annotation, false);
          self.infer_from_parts(call, expr, target.as_ref());
          later.push(place);
        }
        continue;
      }
      if self.is_generic_argument(call, &place) {
        if let Some(expr) = expr {
          let target = self.place_type(call.own_scope, place.annotation, false);
          self.infer_from_parts(call, expr, target.as_ref());
        }
        later.push(place);
        continue;
      }
      if let Some(expr) = expr.filter(|expr| is_context_sensitive(expr)) {
        let target = self.place_type(call.own_scope, place.annotation, false);
        self.read_functions(call, expr, target.as_ref());
        call.sites.clear();
      }
      self.infer_from_argument(call, &place);
    }
    if site.skipped == Skipped::All {
      return;
    }
    for place in later {
      let annotation = self.place_type(call.own_scope, place.annotation, false);
      let last = if place.is_list {
        site.args.len()
      } else {
        place.index + 1
      };
      for index in place.index..last {
        let Some(Argument::Expr(expr)) = call.arg(index) else {
          continue;
        };
        let target = match &annotation {
          Some(ty) if place.is_list => self.expected_of_list(ty, index - place.index, last - place.index),
          ty => ty.clone(),
        };
        if self.read_functions(call, expr, target.as_ref()) || asked == Some(index) {
          return;
        }
        call.sites.clear();
      }
      self.infer_from_argument(call, &place);
    }
  }

  fn infer_receiver(&mut self, call: &mut CallInference<'_, 'a>) {
    if let Some(Some(annotation)) = call.signature.receiver
      && uses_any(annotation, &call.names)
    {
      let receiver = match self.call_receiver(call.site) {
        CallReceiver::Object(ty) | CallReceiver::Unchecked(ty) => ty,
        CallReceiver::Void => Some(Type::fixed(Literal::Void)),
      };
      let names = call.names.clone();
      let top = names
        .iter()
        .filter(|name| self.is_whole(call.own_scope, annotation, name));
      call.found.top = Some(top.cloned().collect());
      // TypeScript reads the object before the call. It says nothing about the type parameters of a generic function.
      call.found.is_call = false;
      self.infer(call.own_scope, annotation, receiver.as_ref(), true, &mut call.found);
      call.found.is_call = true;
    }
  }

  /// The arguments whose parameters have a type parameter in their types.
  fn argument_places(&mut self, call: &CallInference<'_, 'a>) -> Vec<ArgumentPlace<'a>> {
    let mut places = vec![];
    let count = call.site.args.len();
    // The parameters of another function are a tuple for the rest parameter.
    let is_call = call.site.callee.is_some();
    for (param, declared) in call.signature.params.iter().enumerate() {
      let Some(annotation) = declared.annotation else {
        continue;
      };
      if self.names_in(call.own_scope, annotation, &call.found).is_empty() || param > count {
        continue;
      }
      let place = ArgumentPlace {
        annotation,
        index: param,
        is_list: declared.is_rest,
        param,
      };
      if !declared.is_rest {
        if param < count {
          places.push(place);
        }
        continue;
      }
      let element = if is_call {
        self.element_annotation(call.own_scope, annotation)
      } else {
        None
      };
      match element {
        Some(annotation) => places.extend((param..count).map(|index| ArgumentPlace {
          annotation,
          index,
          is_list: false,
          param,
        })),
        None => places.push(place),
      }
    }
    places
  }

  /// The type parameters that the type of a parameter can be itself.
  fn whole_names(&mut self, call: &CallInference<'_, 'a>, place: &ArgumentPlace<'a>) -> Vec<Id> {
    let names = call.names.iter();
    let names = names.filter(|name| self.is_whole(call.own_scope, place.annotation, name));
    names.cloned().collect()
  }

  /// Whether the first time skips an argument.
  fn is_read_later(&mut self, call: &CallInference<'_, 'a>, place: &ArgumentPlace<'a>) -> bool {
    let is_sensitive = matches!(call.arg(place.index), Some(Argument::Expr(expr)) if is_context_sensitive(expr));
    is_sensitive && !call.site.is_ordered || self.is_generic_argument(call, place)
  }

  fn is_generic_argument(&mut self, call: &CallInference<'_, 'a>, place: &ArgumentPlace<'a>) -> bool {
    let Some(Argument::Expr(expr)) = call.arg(place.index) else {
      return false;
    };
    if is_intersection(place.annotation) {
      // TypeScript only adapts a generic function to a place with a single signature.
      return false;
    }
    let target = self.place_type(call.own_scope, place.annotation, false);
    let target = match target {
      Some(ty) if place.is_list => {
        let first = place.param;
        self.expected_of_list(&ty, place.index - first, call.site.args.len() - first)
      }
      target => target,
    };
    let target = target.map(|ty| self.without_barrier(ty));
    target.is_some_and(|target| self.has_generic_function(call, expr, &target))
  }

  /// The same for a function in a literal.
  fn has_generic_function(&mut self, call: &CallInference<'_, 'a>, expr: &'a Expr, target: &Type) -> bool {
    match expr {
      Expr::Array(array) => array.elems.iter().enumerate().any(|(index, element)| {
        let Some(ExprOrSpread { spread: None, expr }) = element else {
          return false;
        };
        let target = self.part_of_target(call, target, true, |symbols, ty| {
          symbols.expected_element(ty, Some(index))
        });
        target.is_some_and(|target| self.has_generic_function(call, expr, &target))
      }),
      Expr::Object(object) => object.props.iter().any(|prop| {
        let PropOrSpread::Prop(prop) = prop else { return false };
        let Prop::KeyValue(pair) = &**prop else { return false };
        if matches!(&*pair.value, Expr::Lit(_)) {
          return false;
        }
        let Names::Known(name) = self.object_key(call.site.block, &pair.key) else {
          return false;
        };
        let target = self.part_of_target(call, target, true, |symbols, ty| symbols.expected_member(ty, &name));
        target.is_some_and(|target| self.has_generic_function(call, &pair.value, &target))
      }),
      Expr::Paren(e) => self.has_generic_function(call, &e.expr, target),
      expr => self.generic_function(call, expr, target).is_some(),
    }
  }

  /// The first time, the callbacks in a list tell nothing about the type parameters, but the other arguments do.
  fn infer_from_known_arguments(&mut self, call: &mut CallInference<'_, 'a>, place: &ArgumentPlace<'a>) {
    let target = self.place_type(call.own_scope, place.annotation, false);
    let mut args = call.site.args.to_vec();
    let length = args.len() - place.index;
    for (index, arg) in args.iter_mut().enumerate().skip(place.index) {
      let Argument::Expr(expr) = *arg else { continue };
      let is_asked = has_function(expr, call.site.open_function);
      if is_asked || self.is_read_later(call, &ArgumentPlace { index, ..*place }) {
        *arg = Argument::Element(Some(self.skipped_function()));
        let target = target
          .as_ref()
          .and_then(|ty| self.expected_of_list(ty, index - place.index, length));
        self.infer_from_parts(call, expr, target.as_ref());
      }
    }
    self.ask_places_of_call(call, place, false);
    call.found.top = Some(vec![]);
    let name = call.names[0].clone();
    let ty = self.rest_argument(
      call.site.block,
      &args[place.index..],
      call.expected_scope,
      place.annotation,
      &name,
    );
    self.infer(call.own_scope, place.annotation, ty.as_ref(), false, &mut call.found);
  }

  /// The type of the callbacks that TypeScript skips the first time.
  fn skipped_function(&mut self) -> Type {
    let function = match self.inference.skipped_function {
      Some(function) => function,
      None => {
        let function = self.inference.add_signature(Signature::default());
        *self.inference.skipped_function.insert(function)
      }
    };
    Type::Function(function)
  }

  /// Whether a type has such a callback. TypeScript does not infer anything from it.
  pub(super) fn has_skipped_function(&mut self, ty: &Type) -> bool {
    match ty {
      Type::Function(function) => self.inference.skipped_function == Some(*function),
      Type::Object(scope)
        if self.inference.skipped_function.is_some()
          && self
            .inference
            .shapes
            .get(scope)
            .is_some_and(|shape| shape.kind == Kind::Tuple) =>
      {
        let elements = self.list_elements(*scope).unwrap_or_default();
        elements
          .iter()
          .any(|element| element.ty.as_ref().is_some_and(|ty| self.has_skipped_function(ty)))
      }
      _ => false,
    }
  }

  fn infer_from_argument(&mut self, call: &mut CallInference<'_, 'a>, place: &ArgumentPlace<'a>) {
    let ArgumentPlace {
      annotation,
      index,
      param,
      ..
    } = *place;
    let block = call.site.block;
    if matches!(call.arg(index), Some(Argument::Expr(expr)) if !place.is_list && has_call(expr)) {
      self.update_open_parameters(call);
    }
    self.ask_places_of_call(call, place, true);
    call.found.top = Some(self.whole_names(call, place));
    if place.is_list {
      let args = call.site.args.clone();
      let Some(rest) = args.get(index..) else { return };
      // A type parameter stands for a tuple of all remaining arguments.
      let list = self.type_of(call.own_scope, annotation);
      let name = match list {
        Some(Type::Parameter(name)) if call.names.contains(&name) => Some(name),
        _ => None,
      };
      let is_whole = name.is_some();
      let name = name.unwrap_or_else(|| call.names[0].clone());
      let ty = self.rest_argument(block, rest, call.expected_scope, annotation, &name);
      return self.infer(call.own_scope, annotation, ty.as_ref(), is_whole, &mut call.found);
    }
    let Some(arg) = call.arg(index) else { return };
    let is_rest = call.signature.params[param].is_rest;
    let mut ty = match arg {
      Argument::Element(ty) => ty,
      Argument::Expr(expr) => {
        let expected = self.expected_argument(call, annotation, expr);
        let ty = self.argument_value(block, expr, Some(expected.clone()));
        if let (Some(value), Some(expected)) = (&ty, &expected)
          && !is_rest
          && self.is_literal_of(value, expected)
        {
          // The place keeps the type of the literal.
          ty.map(Type::fix)
        } else {
          ty
        }
      }
      Argument::List(list) => list
        .and_then(|list| self.iteration(&list, false))
        .and_then(|iteration| iteration.yielded),
    };
    if is_rest {
      return self.infer(call.own_scope, annotation, ty.as_ref(), false, &mut call.found);
    }
    let mut whole = None;
    // The combined signature of a union has no `undefined` in the types of its optional parameters.
    if call.signature.params[param].is_optional && call.signature.parts.is_empty() {
      // The type of the parameter is a union with `undefined`.
      whole = ty.clone();
      ty = ty.map(|ty| ty.without(Type::is_undefined).unchecked());
    }
    let target = self.place_type(call.own_scope, annotation, false);
    let mut is_limited = |ty: &Type| match ty {
      Type::Branded(ty, _) => {
        let id = ty.as_parameter();
        id.is_some_and(|id| self.constraint_or_unknown(id) == Some(Type::Unknown))
      }
      _ => false,
    };
    if target.map_or_else(
      || is_intersection(annotation),
      |ty| ty.members().iter().any(&mut is_limited),
    ) {
      // Next to other types, a type parameter takes the type of a literal as it is, but not a union of them.
      ty = ty.map(|ty| if ty.is_unit() { ty.fix() } else { ty });
    }
    match (&whole, &ty) {
      (Some(whole), Some(ty)) => self.infer_optional(call.own_scope, annotation, whole, ty, &mut call.found),
      _ => self.infer(call.own_scope, annotation, ty.as_ref(), true, &mut call.found),
    }
  }

  /// The type of the place for an argument while its call still looks for the type arguments.
  fn expected_argument(
    &mut self,
    call: &CallInference<'_, 'a>,
    annotation: &'a TsType,
    expr: &'a Expr,
  ) -> Option<Type> {
    // The part with the members of a type parameter tells everything about the literals.
    let annotation = match self.mapped_part(call, annotation) {
      Some(Some(part)) => part,
      Some(None) => {
        // Next to other objects, it tells nothing.
        let others = parts_of(annotation).iter().filter(|ty| {
          let mapping = self.mapping_of(call.own_scope, ty, &call.names);
          mapping.is_none()
        });
        let others: Vec<_> = others.collect();
        let types = others.into_iter().map(|ty| {
          let known = self.type_of(call.expected_scope, ty);
          known.or_else(|| self.type_of(call.stand_ins, ty))
        });
        let types: Vec<_> = types.collect();
        return self.intersection(types);
      }
      None => annotation,
    };
    // Some types need to know more than the name of a type parameter.
    let expected = self.type_of(call.expected_scope, annotation);
    let expected = expected.or_else(|| self.type_of(call.stand_ins, annotation));
    // Nothing else stands for a type parameter such as `const T`.
    let has_const = call.params.iter().any(|param| param.is_const);
    let expected = expected.or_else(|| self.place_type(call.own_scope, annotation, true).filter(|_| has_const));
    let expected = expected.filter(|_| !uses_any(annotation, &call.unclear));
    // The place of a call in an argument knows no elements of such a type.
    let is_call = matches!(expr.unwrap_parens(), Expr::Call(_) | Expr::New(_) | Expr::OptChain(_));
    let expected = match self.mapping_of(call.own_scope, annotation, &call.names) {
      Some(mapping) if !is_call => self.mapped_context(&mapping, expected),
      Some(_) => expected,
      None => {
        let scopes = [call.expected_scope, call.stand_ins];
        let ty = self.open_annotation(call.own_scope, annotation, &call.names, &scopes, is_call);
        ty.or(expected)
      }
    };
    expected.map(|ty| self.without_barrier(ty))
  }

  /// The part of an intersection or a union that copies the members of a type parameter. Next to other objects, it only
  /// counts for a type parameter such as `const T`. Otherwise, the inner result is none.
  #[allow(clippy::option_option)]
  fn mapped_part(&mut self, call: &CallInference<'_, 'a>, annotation: &'a TsType) -> Option<Option<&'a TsType>> {
    if let TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(ty)) = without_parens(annotation) {
      let mut parts = ty.types.iter().filter_map(|ty| self.mapped_part(call, ty)?);
      return parts.next().map(Some);
    }
    let types = parts_of(annotation);
    let mut parts = types.iter().filter_map(|ty| {
      let mapping = self.mapping_of(call.own_scope, ty, &call.names)?;
      (!mapping.is_blocked).then_some((&**ty, mapping.parameter))
    });
    let (part, parameter) = parts.next()?;
    let is_const = |param: &TypeParameter| param.is_const && param.name == parameter;
    if call.params.iter().any(is_const) {
      return Some(Some(part));
    }
    let is_open = |symbols: &mut Self, ty: &'a TsType| {
      let known = symbols
        .type_of(call.own_scope, ty)
        .map(|ty| symbols.without_barrier(ty));
      match known {
        Some(Type::NonPrimitive | Type::Parameter(_) | Type::Unknown) => true,
        // `Partial<T> & {}` is `Partial<T>`, but an interface without members stays.
        Some(Type::Object(scope)) => {
          let shape = symbols.inference.shapes.get(&scope);
          symbols.is_empty_object(scope) && shape.is_some_and(|shape| !shape.is_instance && !shape.is_interface)
        }
        _ => false,
      }
    };
    let mut others = types.iter().filter(|ty| !std::ptr::eq(&***ty, part));
    Some(others.all(|ty| is_open(self, ty)).then_some(part))
  }

  /// Ask the places of the functions in an argument, or in all arguments of a list, what they say about the results. The
  /// first time, TypeScript skips the functions that need the types of their parameters.
  fn ask_places_of_call(&mut self, call: &CallInference<'_, 'a>, place: &ArgumentPlace<'a>, is_complete: bool) {
    if !place.is_list {
      return self.ask_place_of_call(call, place, None, is_complete);
    }
    let count = call.site.args.len();
    if !(place.index..count).any(|index| matches!(call.arg(index), Some(Argument::Expr(expr)) if has_result(expr))) {
      return;
    }
    let Some(list) = self.place_type(call.own_scope, place.annotation, false) else {
      return;
    };
    for index in place.index..count {
      let target = self.expected_of_list(&list, index - place.index, count - place.index);
      self.ask_place_of_call(call, &ArgumentPlace { index, ..*place }, Some(target), is_complete);
    }
  }

  /// `element` is the type of the place if it is an element of a list.
  fn ask_place_of_call(
    &mut self,
    call: &CallInference<'_, 'a>,
    place: &ArgumentPlace<'a>,
    element: Option<Option<Type>>,
    is_complete: bool,
  ) {
    let Some(Argument::Expr(expr)) = call.arg(place.index) else {
      return;
    };
    let is_known = |name: &Id| !call.found.candidates(name).is_empty() || call.found.fixed(name).is_some();
    if !has_result(expr) {
      return;
    }
    // Without a candidate, the place for the result can tell the type argument.
    let mut known: Vec<(Id, Option<Type>)> = vec![];
    for name in call.names.iter().filter(|name| !is_known(name)) {
      if let Some(Some(ty)) = self.type_argument(call.expected_scope, name)
        && ty.as_parameter().is_none()
      {
        known.push((name.clone(), Some(ty)));
      }
    }
    // Next to other types, a type parameter does not take the function itself.
    let is_limited = self.type_of(call.own_scope, place.annotation).is_none()
      && self.open_target(call.own_scope, place.annotation).is_some()
      && !matches!(
        self.place_type(call.own_scope, place.annotation, false),
        Some(Type::Parameter(_))
      );
    let is_element = element.is_some();
    let needs_place = call.site.is_overload || is_limited;
    if !needs_place && known.is_empty() && !call.names.iter().any(is_known) {
      return;
    }
    let mut target = match element {
      Some(target) => target,
      None => self.place_type(call.own_scope, place.annotation, false),
    };
    target = target.map(|ty| self.without_barrier(ty));
    if target.is_none()
      && !is_element
      && let Some(mapping) = self.mapping_of(call.own_scope, place.annotation, &call.names)
      && mapping.is_plain()
    {
      // The members of `Partial<T>` are the ones of `T`.
      target = Some(Type::Parameter(mapping.parameter));
    }
    // An earlier argument for the same type parameter can already be a function.
    let args = self.current_arguments(call, &[]);
    known.extend(call.names.iter().cloned().zip(args).filter(|(name, _)| is_known(name)));
    if !needs_place {
      // Only the place of such an argument depends on the arguments before it.
      let is_open = |ty: &Type| {
        ty.as_parameter()
          .is_some_and(|id| known.iter().any(|(name, _)| name == id))
      };
      if !target.as_ref().is_some_and(|ty| ty.members().iter().any(is_open)) {
        return;
      }
    }
    self.ask_places(call.site.block, expr, target.as_ref(), &known, is_complete);
  }

  /// The first time, a literal with functions still tells its other parts.
  fn infer_from_parts(&mut self, call: &mut CallInference<'_, 'a>, expr: &'a Expr, target: Option<&Type>) {
    let Some(target) = target else { return };
    let block = call.site.block;
    match expr.unwrap_parens() {
      Expr::Array(array) => {
        for (index, element) in array.elems.iter().enumerate() {
          let Some(ExprOrSpread { spread: None, expr }) = element else {
            return;
          };
          let target = self.part_of_target(call, target, false, |symbols, ty| {
            symbols.expected_element(ty, Some(index))
          });
          self.infer_from_part(call, expr, target);
        }
      }
      Expr::Object(object) => {
        for prop in &object.props {
          let PropOrSpread::Prop(prop) = prop else { continue };
          let Prop::KeyValue(pair) = &**prop else { continue };
          let Names::Known(name) = self.object_key(block, &pair.key) else {
            continue;
          };
          let target = self.part_of_target(call, target, false, |symbols, ty| symbols.expected_member(ty, &name));
          self.infer_from_part(call, &pair.value, target);
        }
      }
      _ => {}
    }
  }

  fn infer_from_part(&mut self, call: &mut CallInference<'_, 'a>, expr: &'a Expr, target: Option<Type>) {
    let Some(target) = target else { return };
    if is_context_sensitive(expr) || has_function(expr, call.site.open_function) {
      return self.infer_from_parts(call, expr, Some(&target));
    }
    if self.generic_function(call, expr, &target).is_some() {
      return;
    }
    let ty = self.argument_value(call.site.block, expr, Some(Some(target.clone())));
    let ty = ty.map(|ty| {
      if self.is_literal_of(&ty, &target) {
        ty.fix()
      } else {
        ty.widen()
      }
    });
    call.found.top = Some(vec![]);
    self.infer_type(ty.as_ref(), &target, false, &mut call.found);
  }

  /// A part of the type that an argument has to have. The constraint of a type parameter only counts for the types of
  /// functions.
  fn part_of_target(
    &mut self,
    call: &CallInference<'_, 'a>,
    target: &Type,
    has_constraints: bool,
    part: impl Fn(&mut Self, &Type) -> Option<Type>,
  ) -> Option<Type> {
    let target = if has_constraints {
      target.clone()
    } else {
      target.without(|ty| ty.as_parameter().is_some_and(|name| call.names.contains(name)))
    };
    part(self, &target).filter(|ty| !matches!(ty, Type::Unknown))
  }

  /// Give the functions in an argument their context, in the order of the program. The result tells whether this is the
  /// function that something asks for, so that nothing after it counts.
  fn read_functions(&mut self, call: &mut CallInference<'_, 'a>, expr: &'a Expr, target: Option<&Type>) -> bool {
    let block = call.site.block;
    let target = target.map(|ty| self.without_barrier(ty.clone()));
    let target = target.as_ref();
    match expr {
      Expr::Array(array) => {
        for (index, element) in array.elems.iter().enumerate() {
          let Some(ExprOrSpread { spread: None, expr }) = element else {
            return false;
          };
          let target = target.and_then(|target| {
            self.part_of_target(call, target, true, |symbols, ty| {
              symbols.expected_element(ty, Some(index))
            })
          });
          if self.read_functions(call, expr, target.as_ref()) {
            return true;
          }
          if let Some(target) = target.filter(|_| is_context_sensitive(expr)) {
            call.sites.push((LiteralFunction::Expr(expr), target));
          }
        }
        false
      }
      Expr::Arrow(arrow) => {
        self.read_argument_function(call, FunctionBody::Arrow(arrow), is_context_sensitive(expr), target)
          || arrow.type_params.is_some() && self.read_generic_function(call, expr, target)
      }
      Expr::Bin(BinExpr {
        op: BinaryOp::LogicalOr | BinaryOp::NullishCoalescing,
        left,
        right,
        ..
      }) => self.read_functions(call, left, target) || self.read_functions(call, right, target),
      Expr::Cond(cond) => self.read_functions(call, &cond.cons, target) || self.read_functions(call, &cond.alt, target),
      Expr::Fn(function) => {
        let body = FunctionBody::Function(&function.function);
        self.read_argument_function(call, body, is_context_sensitive(expr), target)
          || function.function.type_params.is_some() && self.read_generic_function(call, expr, target)
      }
      Expr::Object(object) => {
        for prop in &object.props {
          let PropOrSpread::Prop(prop) = prop else { continue };
          let key = match &**prop {
            Prop::KeyValue(pair) => &pair.key,
            Prop::Method(method) => &method.key,
            _ => continue,
          };
          let target = match (target, self.object_key(block, key)) {
            (Some(target), Names::Known(name)) => {
              self.part_of_target(call, target, true, |symbols, ty| symbols.expected_member(ty, &name))
            }
            _ => None,
          };
          match &**prop {
            Prop::KeyValue(pair) => {
              if self.read_functions(call, &pair.value, target.as_ref()) {
                return true;
              }
              if let Some(target) = target.filter(|_| is_context_sensitive(&pair.value)) {
                call.sites.push((LiteralFunction::Expr(&pair.value), target));
              }
            }
            Prop::Method(method) => {
              let function = &*method.function;
              let body = FunctionBody::Function(function);
              if self.read_argument_function(call, body, is_sensitive_function(function), target.as_ref()) {
                return true;
              }
              if let Some(target) = target {
                call.sites.push((LiteralFunction::Method(function), target));
              }
            }
            _ => {}
          }
        }
        false
      }
      Expr::Paren(e) => self.read_functions(call, &e.expr, target),
      _ => self.read_generic_function(call, expr, target),
    }
  }

  /// The next function in a literal can use the results of the ones before it.
  fn infer_from_sites(&mut self, call: &mut CallInference<'_, 'a>) {
    let block = call.site.block;
    for (function, target) in std::mem::take(&mut call.sites) {
      let ty = match function {
        LiteralFunction::Expr(expr) => self.argument_value(block, expr, Some(Some(target.clone()))),
        LiteralFunction::Method(function) => {
          let function = self.inference.add_function(block, FunctionBody::Function(function));
          Some(Type::Function(function))
        }
      };
      call.found.top = None;
      self.infer_type(ty.as_ref(), &target, true, &mut call.found);
    }
  }

  /// The function types that the place of a function has.
  fn target_functions(
    &mut self,
    call: &CallInference<'_, 'a>,
    target: Option<&Type>,
    kind: SignatureKind,
  ) -> Vec<usize> {
    let mut functions = vec![];
    for signatures in self.target_signatures(call, target, kind) {
      if let [function] = signatures.as_slice()
        && self.inference.functions[*function].type_params.is_none()
      {
        functions.push(*function);
      }
    }
    functions
  }

  /// The signatures of each member of the type that the place of a function has.
  fn target_signatures(
    &mut self,
    call: &CallInference<'_, 'a>,
    target: Option<&Type>,
    kind: SignatureKind,
  ) -> Vec<Vec<usize>> {
    let mut signatures = vec![];
    for ty in target.map_or(&[][..], Type::members) {
      let ty = match ty.as_parameter() {
        // Its type argument is already known.
        Some(name) if call.names.contains(name) && call.found.has_candidates() => continue,
        Some(name) => self.constraint_or_unknown(name),
        None => Some(ty.clone()),
      };
      signatures.extend(ty.and_then(|ty| self.signatures_of(&ty, kind)));
    }
    signatures
  }

  fn read_argument_function(
    &mut self,
    call: &mut CallInference<'_, 'a>,
    body: FunctionBody<'a>,
    is_sensitive: bool,
    target: Option<&Type>,
  ) -> bool {
    let is_asked = call.site.open_function == Some(body.address());
    if body.type_params().is_some() {
      return is_asked;
    }
    let params = body.params();
    for function in self.target_functions(call, target, SignatureKind::Call) {
      let known = self.inference.functions[function].clone();
      if is_sensitive || known.params.len() > params.len() {
        self.infer_from_written_types(call, body, &known);
      }
      if !is_sensitive || self.is_open_list(call, &known) {
        continue;
      }
      let mut names = vec![];
      for (index, pat) in params.iter().enumerate() {
        if pattern_annotation(pat).is_none() {
          let last = if pat.is_rest() { usize::MAX } else { index };
          names.extend(self.parameter_names(call, &known, index, last));
        }
      }
      if let Some(Some(annotation)) = known.receiver {
        names.extend(self.names_in(known.block, annotation, &call.found));
      }
      self.fix_names(call, &names);
    }
    if is_sensitive {
      // A parameter of the function gets the types that all of these signatures have at its position.
      let signatures = self.target_signatures(call, target, SignatureKind::Call);
      let mut names = vec![];
      for function in signatures.into_iter().filter(|functions| functions.len() > 1).flatten() {
        let known = self.inference.functions[function].clone();
        for (index, pat) in params.iter().enumerate() {
          if pattern_annotation(pat).is_none() {
            let last = if pat.is_rest() { usize::MAX } else { index };
            names.extend(self.parameter_names(call, &known, index, last));
          }
        }
      }
      if !names.is_empty() {
        self.fix_names(call, &names);
      }
    }
    is_asked
  }

  /// Whether the last parameter of a function type is a type parameter for all of them. It stays open.
  fn is_open_list(&mut self, call: &CallInference<'_, 'a>, known: &Signature<'a>) -> bool {
    let Some(last) = known.params.last().filter(|param| param.is_rest) else {
      return false;
    };
    let ty = self.parameter_type(known, last);
    ty.is_some_and(|ty| ty.as_parameter().is_some_and(|name| call.names.contains(name)))
  }

  /// The types that a function writes for some of its parameters and for its result.
  fn infer_from_written_types(
    &mut self,
    call: &mut CallInference<'_, 'a>,
    body: FunctionBody<'a>,
    known: &Signature<'a>,
  ) {
    let block = call.site.block;
    call.found.top = None;
    let targets = self.arguments(known);
    for (index, pat) in body.params().into_iter().enumerate() {
      let Some(annotation) = pattern_annotation(pat).filter(|_| !pat.is_rest()) else {
        continue;
      };
      let mut ty = self.type_of(block, annotation);
      if matches!(pat, Pat::Ident(id) if id.id.optional) {
        ty = Type::optional(ty);
      }
      if let Some(Some(target)) = targets.as_ref().and_then(|targets| targets.at(index)) {
        self.infer_type(ty.as_ref(), &target, true, &mut call.found);
      }
    }
    if let (Some(annotation), Some(target)) = (body.return_type(), known.annotation)
      && !annotation.is_ts_type_predicate()
    {
      let ty = self.type_of(block, annotation);
      self.infer(known.block, target, ty.as_ref(), true, &mut call.found);
    }
  }

  /// The type parameters in the types of some parameters.
  fn parameter_names(
    &mut self,
    call: &CallInference<'_, 'a>,
    known: &Signature<'a>,
    first: usize,
    last: usize,
  ) -> Vec<Id> {
    let mut names = vec![];
    for (index, param) in known.params.iter().enumerate() {
      let is_used = if param.is_rest {
        index <= last
      } else {
        index >= first && index <= last
      };
      if !is_used {
        continue;
      }
      names.extend(match (&param.inferred, param.annotation) {
        (Some(ty), _) => self.parameters_of(ty),
        (None, Some(annotation)) => self.names_in(known.block, annotation, &call.found),
        (None, None) => vec![],
      });
    }
    names.retain(|name| call.names.contains(name));
    names
  }

  /// No other argument changes these type parameters anymore.
  fn fix_names(&mut self, call: &mut CallInference<'_, 'a>, names: &[Id]) {
    if names.iter().all(|name| call.found.fixed(name).is_some()) {
      return;
    }
    self.infer_from_sites(call);
    let args = self.current_arguments(call, names);
    for (name, ty) in call.names.iter().zip(args) {
      if names.contains(name) {
        call.found.fix(name, ty);
      }
    }
  }

  /// The single signature of a generic function, and the one of its place.
  fn generic_function(
    &mut self,
    call: &CallInference<'_, 'a>,
    expr: &'a Expr,
    target: &Type,
  ) -> Option<(usize, usize, SignatureKind)> {
    let is_possible = match expr.unwrap_parens() {
      Expr::Arrow(arrow) => arrow.type_params.is_some(),
      Expr::Fn(function) => function.function.type_params.is_some(),
      Expr::Array(_)
      | Expr::Assign(_)
      | Expr::Bin(_)
      | Expr::Lit(_)
      | Expr::New(_)
      | Expr::Object(_)
      | Expr::Tpl(_)
      | Expr::Unary(_)
      | Expr::Update(_) => false,
      _ => true,
    };
    if !is_possible {
      return None;
    }
    let contexts = [SignatureKind::Call, SignatureKind::Construct].map(|kind| {
      let functions = self.target_functions(call, Some(target), kind);
      <[usize; 1]>::try_from(functions).ok().map(|[function]| function)
    });
    if contexts == [None; 2] {
      return None;
    }
    let ty = self.argument_value(call.site.block, expr, Some(Some(target.clone())))?;
    let calls = self.signatures_of(&ty, SignatureKind::Call)?;
    let constructs = self.signatures_of(&ty, SignatureKind::Construct)?;
    let (function, context, kind) = match (calls.as_slice(), constructs.as_slice()) {
      ([function], []) => (*function, contexts[0]?, SignatureKind::Call),
      ([], [function]) => (*function, contexts[1]?, SignatureKind::Construct),
      _ => return None,
    };
    let is_generic = self.inference.functions[function].type_params.is_some();
    is_generic.then_some((function, context, kind))
  }

  /// A generic function takes the types of its parameters from its place.
  fn read_generic_function(&mut self, call: &mut CallInference<'_, 'a>, expr: &'a Expr, target: Option<&Type>) -> bool {
    if let Some(target) = target
      && let Some((function, context, _)) = self.generic_function(call, expr, target)
    {
      let is_complete = call.names.iter().all(|name| !call.found.candidates(name).is_empty());
      // The call can also give the type parameters to the function that it returns.
      let applied = if call.found.returns_function && !is_complete {
        None
      } else {
        let known = self.inference.functions[context].clone();
        let own = &self.inference.functions[function].params;
        let last = match own.last() {
          Some(param) if param.is_rest => usize::MAX,
          _ => own.len().wrapping_sub(1),
        };
        if last != usize::MAX || !own.is_empty() {
          let names = self.parameter_names(call, &known, 0, last);
          if !self.is_open_list(call, &known) {
            self.fix_names(call, &names);
          }
        }
        let args: Vec<_> = call
          .names
          .iter()
          .map(|name| match call.found.fixed(name) {
            Some(ty) => ty,
            None => Some(Type::Parameter(name.clone())),
          })
          .collect();
        let scope = self.apply(call.signature.block, call.type_params, &args);
        self.signature_in_context(function, context, None, Some(scope))
      };
      call.found.instantiate(function, applied);
    }
    false
  }

  /// The annotation of the elements of an array such as `T[]`, `readonly T[]` and `Array<T>`.
  pub(super) fn element_annotation(&mut self, scope: usize, annotation: &'a TsType) -> Option<&'a TsType> {
    match annotation {
      TsType::TsArrayType(array) => Some(&array.elem_type),
      TsType::TsParenthesizedType(inner) => self.element_annotation(scope, &inner.type_ann),
      TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::ReadOnly => {
        self.element_annotation(scope, &operator.type_ann)
      }
      TsType::TsTypeRef(TsTypeRef {
        type_name: TsEntityName::Ident(id),
        type_params: Some(args),
        ..
      }) if matches!(id.sym.as_str(), "Array" | "ReadonlyArray")
        && self.is_unresolved(id)
        && self.is_global_type(scope, &id.sym) =>
      {
        args.params.first().map(|ty| &**ty)
      }
      _ => None,
    }
  }

  /// Let the calls in the next argument see the type arguments that follow from the ones before it.
  fn update_open_parameters(&mut self, call: &CallInference<'_, 'a>) {
    let start = self.inference.open_params.len() - call.params.len();
    for (index, param) in call.params.iter().enumerate() {
      let candidates = call.found.best(&param.name);
      if let Some(ty) = call.found.fixed(&param.name) {
        self.inference.open_params[start + index].known = Some(ty);
      } else if !candidates.is_empty() && candidates.len() <= MAX_TYPES {
        // A call in an argument sees the type that would be fixed now.
        let ty = self.inferred_type(param, candidates, vec![], true);
        self.inference.open_params[start + index].known = Some(ty.map(|(ty, _)| ty));
      }
    }
  }

  /// The tuple of the arguments for a rest parameter.
  fn rest_argument(
    &mut self,
    block: usize,
    args: &[Argument<'a>],
    scope: usize,
    annotation: &'a TsType,
    name: &Id,
  ) -> Option<Type> {
    let expected = self.type_of(scope, annotation);
    let is_constant = matches!(&expected, Some(Type::Parameter(name)) if self.inference.const_params.contains(name));
    let mut parts = vec![];
    for (index, arg) in args.iter().enumerate() {
      let expr = match arg {
        Argument::Element(ty) => {
          parts.push(Part::Element(Element::new(ElementKind::Required, ty.clone())));
          continue;
        }
        Argument::Expr(expr) => *expr,
        Argument::List(ty) => {
          parts.push(Part::Spread(ty.clone()?));
          continue;
        }
      };
      let expected = match &expected {
        _ if is_constant => Some(Type::Spread(name.clone())),
        // An element of the type parameter keeps the literals of its constraint.
        Some(Type::Parameter(name)) => Some(Type::Spread(name.clone())),
        Some(ty) => self.context_of_list(&ty.clone(), index, args.len()),
        None => None,
      };
      let ty = self.argument_value(block, expr, Some(expected.clone()));
      let ty = match (ty, expected) {
        (Some(ty), Some(expected)) => {
          let is_kept =
            is_constant || self.is_literal_of(&ty, &expected) || self.has_primitive_part(&expected) == Some(true);
          Some(if is_kept { ty.fix() } else { ty.widen() })
        }
        (ty, _) => ty.filter(|ty| !ty.is_unit()),
      };
      parts.push(Part::Element(Element::new(ElementKind::Required, ty)));
    }
    // The elements of a type parameter such as `const T` only change if its constraint is a list that does.
    let constraint = self.constraint_or_unknown(name).filter(|_| is_constant);
    let is_readonly = constraint.is_some_and(|ty| !ty.members().iter().any(|ty| self.is_mutable_list(ty)));
    self.tuple(parts, is_readonly)
  }

  /// The type that the candidates of a type parameter have in common, and the other one that TypeScript tries if it does not
  /// belong to the constraint. The other candidates belong to type parameters that this one limits.
  fn inferred_type(
    &mut self,
    param: &TypeParameter,
    candidates: Vec<Candidate>,
    limited: Vec<Candidate>,
    is_fixed: bool,
  ) -> Option<(Type, Option<Type>)> {
    let is_primitive = param.is_const || param.is_key || param.has_primitive?;
    let widens =
      !is_primitive && candidates.iter().all(|candidate| candidate.is_whole) && (is_fixed || !param.is_result);
    let (arguments, others): (Vec<_>, Vec<_>) = candidates.into_iter().partition(|candidate| candidate.is_argument);
    let mut results = vec![];
    if !arguments.is_empty() {
      let limited = limited.iter().filter(|candidate| !candidate.is_argument);
      results.extend(others.iter().chain(limited).map(|candidate| candidate.ty.clone()));
    }
    let covariant = if others.is_empty() {
      None
    } else {
      let mut types = vec![];
      for candidate in others {
        let ty = candidate.ty?;
        types.push(if is_primitive {
          ty.fix()
        } else if widens {
          ty.widen()
        } else {
          ty
        });
      }
      let ty = self.common_type(types)?;
      // Other signatures can still read the same arguments.
      let ty = self.with_own_literals(ty);
      Some(self.normalized(ty))
    };
    // All arguments have to be possible for the parameters of functions.
    let mut contravariant: Option<Type> = None;
    let mut limits = vec![];
    let mut alternatives = vec![];
    for candidate in arguments {
      let is_key_owner = candidate.is_key_owner();
      let ty = candidate.ty?;
      limits.push(ty.clone());
      if candidate.is_alternative && !is_key_owner {
        alternatives.push(ty.clone());
      }
      contravariant = Some(match contravariant {
        None => ty,
        Some(known) if is_key_owner => self.intersection([Some(known), Some(ty)])?,
        Some(known) if self.is_related(Relation::Subtype, &ty, &known)? => ty,
        Some(known) => known,
      });
    }
    let Some(contravariant) = contravariant else {
      return covariant.map(|ty| (ty, None));
    };
    if alternatives.iter().any(|ty| ty.is_same(&contravariant)) {
      for ty in &alternatives {
        if !ty.is_same(&contravariant) && !self.is_related(Relation::Subtype, &contravariant, ty)? {
          // The order of the members decides, which nothing tells for certain.
          return None;
        }
      }
    }
    let Some(covariant) = covariant else {
      return Some((contravariant, None));
    };
    let mut is_preferred = false;
    if !covariant.is_never() && !covariant.is_any() {
      for limit in &limits {
        is_preferred |= self.is_assignable(&covariant, limit)?;
      }
      // The parameters of functions decide if the other candidates have nothing in common.
      for ty in results {
        is_preferred = is_preferred && self.is_assignable(&ty?, &covariant)?;
      }
    }
    Some(if is_preferred {
      (covariant, Some(contravariant))
    } else {
      (contravariant, Some(covariant))
    })
  }

  /// Whether a constraint such as `T extends string` keeps the literal types of the arguments. The constraint has the type if it
  /// is known.
  fn has_primitive(&mut self, block: usize, constraint: &'a TsType, ty: Option<&Type>, names: &[Id]) -> Option<bool> {
    if let Some(ty) = ty {
      return self.has_primitive_part(ty);
    }
    if let TsType::TsIndexedAccessType(_) = without_parens(constraint) {
      return Some(false);
    }
    if self.mapping_of(block, constraint, names).is_some() {
      return Some(false);
    }
    let ty = self.open_type(block, constraint)?;
    self.has_primitive_part(&ty)
  }

  pub(super) fn has_primitive_part(&mut self, ty: &Type) -> Option<bool> {
    let results: Vec<_> = ty
      .members()
      .iter()
      .map(|ty| match self.waited_value(ty) {
        Some(WaitingValue::Both(types)) => {
          let results: Vec<_> = types.iter().map(|ty| self.has_primitive_part(ty)).collect();
          any(results)
        }
        Some(WaitingValue::Uninferred(_)) => Some(false),
        _ => match ty {
          Type::Branded(ty, _) => self.has_primitive_part(ty),
          Type::BigInt
          | Type::Enum(_)
          | Type::Literal(..)
          | Type::Number
          | Type::String
          | Type::Symbol
          | Type::Template(_)
          | Type::Unique(_) => Some(true),
          Type::Waiting(_) if !self.is_member_access(ty) => None,
          _ => Some(false),
        },
      })
      .collect();
    any(results)
  }

  /// The type that contains all others, or the union of literal types of the same kind.
  pub(super) fn common_type(&mut self, mut types: Vec<Type>) -> Option<Type> {
    if types.len() > 1 {
      self.mark_compared(&types, true);
      // All object literals together are one candidate.
      let is_literal = |symbols: &Self, ty: &Type| match ty {
        Type::Object(scope) => symbols
          .inference
          .shapes
          .get(scope)
          .is_some_and(|shape| shape.is_literal),
        _ => false,
      };
      let (literals, others): (Vec<_>, Vec<_>) = types.into_iter().partition(|ty| is_literal(self, ty));
      types = others;
      if !literals.is_empty() {
        types.push(self.union_of_literals(literals)?);
      }
    }
    if types.len() < 2 {
      return types.pop();
    }
    // Unlike `undefined`, the type `void` is a candidate like all others.
    let is_nullable = |ty: &Type| matches!(ty.plain(), Type::Literal(Literal::Null | Literal::Undefined, _));
    let nullish = types.iter().flat_map(|ty| ty.members()).filter(|ty| is_nullable(ty));
    let nullish: Vec<_> = nullish.cloned().map(Some).collect();
    let types: Vec<_> = types.iter().map(|ty| ty.without(is_nullable)).collect();
    let mut known = types.iter().filter(|ty| !ty.is_never());
    let base = known.next().map(Type::base);
    let has_one_base = types.iter().filter(|ty| !ty.is_never()).all(|ty| {
      let own = ty.base();
      !own.is_same(ty) && base.as_ref().is_some_and(|base| base.is_same(&own))
    });
    let ty = if has_one_base {
      Type::union(types.into_iter().map(Some))?
    } else {
      self.common_supertype(&types)?
    };
    Type::union(std::iter::once(Some(ty)).chain(nullish))
  }

  fn common_supertype(&mut self, types: &[Type]) -> Option<Type> {
    if let Some(ty) = self.extended_supertype(types) {
      return Some(ty);
    }
    let mut candidate = types.first()?.clone();
    for ty in &types[1..] {
      if self.is_related(Relation::StrictSubtype, &candidate, ty)? {
        candidate = ty.clone();
      }
    }
    let mut is_common = true;
    for ty in types {
      is_common &= ty.is_same(&candidate) || self.is_related(Relation::StrictSubtype, ty, &candidate)?;
    }
    if is_common {
      self
        .inference
        .keep_type(CommonType::Supertype, types.to_vec(), &candidate);
      return Some(candidate);
    }
    let mut candidate = types.first()?.clone();
    for ty in &types[1..] {
      if self.is_related(Relation::Subtype, &candidate, ty)? {
        candidate = ty.clone();
      }
    }
    Some(candidate)
  }

  /// The union of the types of object literals. See `extended_supertype`.
  fn union_of_literals(&mut self, types: Vec<Type>) -> Option<Type> {
    let known = self.inference.known_type(CommonType::Union);
    let further = known.and_then(|(known, ty)| Some((ty.clone(), types.strip_prefix(known.as_slice())?)));
    let ty = match further {
      Some((ty, [])) => return Some(ty),
      Some((ty, further)) => {
        let types = std::iter::once(ty).chain(further.iter().cloned());
        self.union_of_results(types.map(Some))
      }
      None => self.union_of_results(types.iter().cloned().map(Some)),
    }?;
    self.inference.keep_type(CommonType::Union, types, &ty);
    Some(ty)
  }

  /// The type that contains all others if the one of the first of them is already known. Each argument of a call adds one type,
  /// so that comparing all of them again each time would take very long.
  fn extended_supertype(&mut self, types: &[Type]) -> Option<Type> {
    let (known, ty) = self.inference.known_type(CommonType::Supertype)?;
    let count = known.len();
    let mut candidate = ty.clone();
    let further = types.strip_prefix(known.as_slice())?;
    for ty in further {
      if self.is_related(Relation::StrictSubtype, &candidate, ty)? {
        candidate = ty.clone();
      } else if !self.is_related(Relation::StrictSubtype, ty, &candidate)? {
        return None;
      }
    }
    if types.len() > count {
      self
        .inference
        .keep_type(CommonType::Supertype, types.to_vec(), &candidate);
    }
    Some(candidate)
  }

  /// The types that a function writes for its result, in which the type parameters stand for themselves.
  fn written_results(&mut self, signature: &Signature<'a>, parameters: usize) -> Vec<Option<Type>> {
    if signature.parts.is_empty() {
      let annotation = signature.annotation;
      return vec![annotation.and_then(|annotation| self.type_of(parameters, annotation))];
    }
    let parts = signature.parts.iter().map(|part| {
      let part = self.inference.functions[*part].clone();
      let scope = match part.type_params {
        Some(params) => self.parameter_scope(part.block, params),
        None => part.block,
      };
      self.type_of(scope, part.annotation?)
    });
    parts.collect()
  }

  /// Whether the result of a function can be a type parameter itself.
  fn is_whole_result(&mut self, parameters: usize, signature: &Signature<'a>, name: &Id) -> bool {
    if let (false, Some(params)) = (signature.parts.is_empty(), signature.type_params) {
      // The result is the one of any of these functions, which have their own names for the type parameters.
      let index = params.params.iter().position(|param| param.name.to_id() == *name);
      return signature.parts.iter().any(|part| {
        let part = self.inference.functions[*part].clone();
        let Some(own) = part.type_params else { return false };
        let Some(param) = index.and_then(|index| own.params.get(index)) else {
          return false;
        };
        let scope = self.parameter_scope(part.block, own);
        self.is_whole_result(scope, &part, &param.name.to_id())
      });
    }
    match (signature.annotation, signature.body) {
      (Some(annotation), _) => self.is_whole(parameters, annotation, name),
      (None, Some(body)) => {
        let block = self.generic_block(signature.block).unwrap_or(signature.block);
        let function = self.inference.add_function(block, body);
        let ty = self.own_return_type(function);
        ty.is_none_or(|ty| {
          ty.members().iter().any(|ty| match ty {
            Type::Waiting(index) => match self.inference.waiting[*index].clone() {
              WaitingType::Annotation(block, annotation) => self.is_whole(block, annotation, name),
              WaitingType::Value(
                WaitingValue::Accessed(..)
                | WaitingValue::Both(_)
                | WaitingValue::Keys(_)
                | WaitingValue::Uninferred(_),
              ) => false,
              WaitingType::Value(
                WaitingValue::Awaited(ty) | WaitingValue::Flat(ty, _) | WaitingValue::Intersection(ty, _),
              ) => ty.as_parameter() == Some(name),
            },
            ty => ty.as_parameter() == Some(name),
          })
        })
      }
      (None, None) => false,
    }
  }

  /// Whether a result can be the type parameter itself, also through an alias such as `type Identity<T> = T`. It then
  /// keeps the literal types of the arguments. In the block, the type parameters stand for themselves.
  fn is_whole(&mut self, block: usize, ty: &'a TsType, id: &Id) -> bool {
    self
      .nested(|symbols| Some(symbols.nested_whole(block, ty, id)))
      .unwrap_or_default()
  }

  fn nested_whole(&mut self, block: usize, ty: &'a TsType, id: &Id) -> bool {
    match ty {
      TsType::TsConditionalType(ty) => {
        // `T extends U ? T : never` has another type than `T` in its true branch, unless `U` accepts anything.
        let (check, extends, _) = checked_types(ty);
        let is_checked = matches!(check, TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(name),
          ..
        }) if name.to_id() == *id)
          && self.type_of(block, extends).is_none_or(|ty| is_constraint(&ty));
        (!is_checked && self.is_whole(block, &ty.true_type, id)) || self.is_whole(block, &ty.false_type, id)
      }
      // A part of another type, e.g. `[T][0]`.
      TsType::TsIndexedAccessType(_) => {
        let ty = self.type_of(block, ty);
        ty.is_some_and(|ty| ty.has(&Type::Parameter(id.clone())))
      }
      TsType::TsParenthesizedType(ty) => self.is_whole(block, &ty.type_ann, id),
      TsType::TsTypePredicate(ty) => {
        let annotation = ty.type_ann.as_ref();
        annotation.is_some_and(|annotation| self.is_whole(block, &annotation.type_ann, id))
      }
      TsType::TsTypeRef(reference) => {
        let Some(name) = reference.type_name.as_ident() else {
          return false;
        };
        if name.to_id() == *id {
          return true;
        }
        // The type parameter of a base class can stand for it.
        if let Some(Some(ty)) = self.type_argument(block, &name.to_id())
          && ty.members().iter().any(|ty| ty.as_parameter() == Some(id))
        {
          return true;
        }
        let args = reference.type_params.as_ref().map_or(&[][..], |args| &args.params);
        if !args.iter().any(|arg| uses_any(arg, std::slice::from_ref(id))) {
          return false;
        }
        if let Some((parent, alias)) = self.type_alias(block, &reference.type_name) {
          // A recursive alias has no end.
          let Some(params) = alias
            .type_params
            .as_deref()
            .filter(|_| self.inference.spend().is_some())
          else {
            return false;
          };
          let scope = self.parameter_scope(parent, params);
          return params.params.iter().zip(args).any(|(param, arg)| {
            self.is_whole(block, arg, id) && self.is_whole(scope, &alias.type_ann, &param.name.to_id())
          });
        }
        matches!(name.sym.as_str(), "Awaited" | "Exclude" | "NonNullable")
          && self.is_unresolved(name)
          && self.is_global_type(block, &name.sym)
          && self.is_whole(block, &args[0], id)
      }
      TsType::TsUnionOrIntersectionType(ty) => {
        let types = match ty {
          TsUnionOrIntersectionType::TsIntersectionType(ty) => &ty.types,
          TsUnionOrIntersectionType::TsUnionType(ty) => &ty.types,
        };
        types.iter().any(|ty| self.is_whole(block, ty, id))
      }
      _ => false,
    }
  }
}

/// Whether a type is written as `keyof T`.
pub(super) fn is_key_type(ty: &TsType) -> bool {
  matches!(without_parens(ty), TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::KeyOf)
}

/// The same for a member of a union.
pub(super) fn has_key_type(ty: &TsType) -> bool {
  match without_parens(ty) {
    TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
      union.types.iter().any(|ty| has_key_type(ty))
    }
    ty => is_key_type(ty),
  }
}

/// A type that stands for a type parameter where the place of an argument depends on it, e.g. for `Record<K, V>`. A primitive
/// constraint keeps the literal types of the argument.
pub(super) fn stand_in(constraint: &Type) -> Option<Type> {
  Type::union(constraint.members().iter().map(|ty| {
    Some(match ty {
      Type::BigInt => Type::fixed(Literal::BigInt("0".into())),
      Type::Number => Type::fixed(Literal::number(0.0)),
      Type::String | Type::Template(_) => Type::string(""),
      ty => ty.clone(),
    })
  }))
}

fn is_function(expr: &Expr) -> bool {
  matches!(expr.unwrap_parens(), Expr::Arrow(_) | Expr::Fn(_))
}

/// Finds a call in an expression, also in its functions.
#[derive(Default)]
struct Calls(bool);

impl Visit for Calls {
  noop_visit_type!();

  fn visit_call_expr(&mut self, _: &CallExpr) {
    self.0 = true;
  }

  fn visit_expr(&mut self, expr: &Expr) {
    if !self.0 {
      expr.visit_children_with(self);
    }
  }

  fn visit_new_expr(&mut self, _: &NewExpr) {
    self.0 = true;
  }

  fn visit_opt_call(&mut self, _: &OptCall) {
    self.0 = true;
  }
}

impl<'a> Symbols<'a> {
  /// The callback that the library wraps in a promise, unless an annotation supplies its type.
  pub(super) fn resolved_callback(&mut self, block: usize, expr: &'a Expr) -> Option<&'a Expr> {
    let Expr::Call(call) = expr else { return None };
    let [arg] = call.args.as_slice() else { return None };
    if call.type_args.is_some()
      || arg.spread.is_some()
      || !matches!(arg.expr.unwrap_parens(), Expr::Arrow(_) | Expr::Fn(_))
    {
      return None;
    }
    let ty = self.expression_type(block, call.callee.as_expr()?)?;
    matches!(ty, Type::Global(name) if name == "Promise.resolve").then_some(&arg.expr)
  }

  /// Immediate calls supply the same context to each returned expression, including in longer blocks.
  fn has_list(&mut self, block: usize, expr: &'a Expr) -> bool {
    let value = without_const_assertion(expr).0;
    let callee = match value {
      Expr::Array(_) | Expr::Arrow(_) | Expr::Fn(_) | Expr::Object(_) => return true,
      Expr::Await(value) => return self.has_list(block, &value.arg),
      Expr::Seq(seq) => return seq.exprs.last().is_some_and(|value| self.has_list(block, value)),
      Expr::Cond(cond) => return self.has_list(block, &cond.cons) || self.has_list(block, &cond.alt),
      Expr::Call(_) if self.resolved_callback(block, value).is_some() => return true,
      Expr::Call(call) => call.callee.as_expr(),
      Expr::OptChain(chain) => chain.base.as_call().map(|call| &call.callee),
      _ => return false,
    };
    let Some(body) = callee.and_then(|expr| super::calls::called_function(expr)) else {
      return false;
    };
    if body.return_type().is_some() {
      return false;
    }
    self.read_function(block, body);
    let Some(flow) = self.flow.functions.get(&body.address()) else {
      return false;
    };
    let values = if body.is_generator() {
      flow
        .yields
        .iter()
        .filter_map(|value| value.expr.arg.as_deref())
        .chain(flow.returns.iter().copied())
        .collect()
    } else {
      flow.returns.clone()
    };
    values.iter().any(|expr| self.has_list(block, expr))
  }
}

fn has_call(expr: &Expr) -> bool {
  let mut calls = Calls::default();
  expr.visit_with(&mut calls);
  calls.0
}

/// Whether an argument has a function without a written result.
pub(super) fn has_result(expr: &Expr) -> bool {
  match expr.unwrap_parens() {
    Expr::Array(array) => array.elems.iter().flatten().any(|element| has_result(&element.expr)),
    Expr::Arrow(arrow) => arrow.return_type.is_none(),
    Expr::Fn(function) => function.function.return_type.is_none(),
    Expr::Object(object) => object.props.iter().any(|prop| match prop {
      PropOrSpread::Prop(prop) => matches!(&**prop, Prop::KeyValue(pair) if has_result(&pair.value)),
      PropOrSpread::Spread(_) => false,
    }),
    _ => false,
  }
}

/// Whether a literal has the function with this address.
fn has_function(expr: &Expr, function: Option<usize>) -> bool {
  let Some(address) = function else { return false };
  match expr {
    Expr::Array(array) => array
      .elems
      .iter()
      .flatten()
      .any(|element| has_function(&element.expr, function)),
    Expr::Arrow(arrow) => FunctionBody::Arrow(arrow).address() == address,
    Expr::Cond(cond) => has_function(&cond.cons, function) || has_function(&cond.alt, function),
    Expr::Fn(expr) => FunctionBody::Function(&expr.function).address() == address,
    Expr::Object(object) => object.props.iter().any(|prop| match prop {
      PropOrSpread::Prop(prop) => match &**prop {
        Prop::KeyValue(pair) => has_function(&pair.value, function),
        Prop::Method(method) => FunctionBody::Function(&method.function).address() == address,
        _ => false,
      },
      PropOrSpread::Spread(_) => false,
    }),
    Expr::Paren(e) => has_function(&e.expr, function),
    _ => false,
  }
}

/// The parts of an intersection.
pub(super) fn parts_of(annotation: &TsType) -> &[Box<TsType>] {
  match without_parens(annotation) {
    TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty)) => &ty.types,
    _ => &[],
  }
}
