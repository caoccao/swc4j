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

//! Infers the results of calls, including generic and overloaded functions.

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::annotations::{checked_types, is_constraint, is_intersection, without_parens};
use super::candidates::{Candidate, Candidates};
use super::contexts::Call;
use super::declarations::{Parameter, Relation, Shape, Signature, pattern_annotation};
use super::expressions::Context;
use super::flow::address;
use super::lists::{Element, ElementKind, Part};
use super::narrowing::FINAL;
use super::signatures::SignatureKind;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// A call whose arguments decide about the type parameters of a function.
pub(super) struct CallSite<'a> {
  pub args: &'a [ExprOrSpread],
  pub block: usize,
  /// Whether the result is an object of a class, which is never a type parameter itself.
  pub is_instance: bool,
  /// The functions from this argument on do not count if their parameters have no types, because the call gives them some.
  pub open: Option<usize>,
  /// The type of the place for the result, if there is one.
  pub result: Option<Type>,
  /// The arguments of the class that this place asks for.
  pub result_args: Option<Vec<Option<Type>>>,
}

impl<'a> CallSite<'a> {
  pub fn new(block: usize, args: &'a [ExprOrSpread]) -> Self {
    Self {
      args,
      block,
      is_instance: false,
      open: None,
      result: None,
      result_args: None,
    }
  }
}

/// What a call knows about a type parameter before it reads the arguments.
struct TypeParameter {
  /// The outer option is none without a constraint, and the inner one if it is not known.
  constraint: Option<Option<Type>>,
  is_const: bool,
  /// Whether it stands for keys, e.g. `K extends keyof T`, which keep their literal types.
  is_key: bool,
  /// Whether the result can be the type parameter itself, which keeps the literal types of the arguments.
  is_result: bool,
  name: Id,
}

/// Where a conditional type has `infer`. Without a match, this limits the type.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum InferPlace {
  /// An argument of a generic type, which can have a constraint.
  Argument,
  /// The elements after `...`.
  List,
  Other,
  /// Between the texts of a template literal type.
  Text,
}

/// The names after `infer` in a conditional type.
#[derive(Default)]
pub(crate) struct InferredNames {
  pub names: Vec<Id>,
  /// The places of each name, and whether it has a constraint of its own.
  pub(super) places: Vec<(Vec<InferPlace>, bool)>,
}

impl InferredNames {
  fn add(&mut self, ty: &TsType, place: InferPlace) {
    let TsType::TsInferType(infer) = ty else {
      return ty.visit_with(self);
    };
    let id = infer.type_param.name.to_id();
    let is_constrained = infer.type_param.constraint.is_some();
    match self.names.iter().position(|name| *name == id) {
      // Several uses of a name share its constraint.
      Some(index) => {
        let (places, has_constraint) = &mut self.places[index];
        *has_constraint |= is_constrained;
        if !places.contains(&place) {
          places.push(place);
        }
      }
      None => {
        self.names.push(id);
        self.places.push((vec![place], is_constrained));
      }
    }
  }
}

impl Visit for InferredNames {
  fn visit_rest_pat(&mut self, rest: &RestPat) {
    if let Some(annotation) = &rest.type_ann {
      self.add(&annotation.type_ann, InferPlace::List);
    }
  }

  fn visit_ts_conditional_type(&mut self, _: &TsConditionalType) {}

  fn visit_ts_rest_type(&mut self, rest: &TsRestType) {
    self.add(&rest.type_ann, InferPlace::List);
  }

  fn visit_ts_tpl_lit_type(&mut self, template: &TsTplLitType) {
    template.types.iter().for_each(|ty| self.add(ty, InferPlace::Text));
  }

  fn visit_ts_tuple_element(&mut self, element: &TsTupleElement) {
    let place = if matches!(element.label, Some(Pat::Rest(_))) {
      InferPlace::List
    } else {
      InferPlace::Other
    };
    self.add(&element.ty, place);
  }

  fn visit_ts_type(&mut self, ty: &TsType) {
    if ty.is_ts_infer_type() {
      self.add(ty, InferPlace::Other);
    } else {
      ty.visit_children_with(self);
    }
  }

  fn visit_ts_type_param_instantiation(&mut self, args: &TsTypeParamInstantiation) {
    args.params.iter().for_each(|ty| self.add(ty, InferPlace::Argument));
  }
}

/// Which type parameters a type uses.
struct UsedNames<'a> {
  names: &'a [Id],
  used: Vec<Id>,
}

impl Visit for UsedNames<'_> {
  fn visit_ident(&mut self, id: &Ident) {
    let id = id.to_id();
    if self.names.contains(&id) {
      self.used.push(id);
    }
  }
}

/// The type parameters with these names that a type uses.
fn used_names(ty: &TsType, names: &[Id]) -> Vec<Id> {
  let mut used = UsedNames { names, used: vec![] };
  ty.visit_with(&mut used);
  used.used
}

pub(super) fn uses_any(ty: &TsType, names: &[Id]) -> bool {
  !names.is_empty() && !used_names(ty, names).is_empty()
}

impl<'a> Symbols<'a> {
  pub(super) fn call(&mut self, block: usize, call: Call<'a>, context: &Context) -> Option<Type> {
    let callee = call.callee;
    let ty = if let Expr::Member(member) = callee.unwrap_parens()
      && (member.prop.is_ident_with("bind") || member.prop.is_computed())
    {
      let (receiver, method) = self.member_expression(block, callee)?;
      if let Some(bound) = self.bound_type(block, &receiver, &method, call.args) {
        return Some(bound);
      }
      method
    } else {
      self.expression_type(block, callee)?
    };
    self.call_type(block, &ty, call, context)
  }

  /// The result of a call of a function with this type.
  pub(super) fn call_type(&mut self, block: usize, ty: &Type, call: Call<'a>, context: &Context) -> Option<Type> {
    match ty.plain() {
      Type::Any => Some(Type::Any),
      Type::Function(function) => self.call_signature(block, *function, call, context),
      Type::Global(name) => self.call_global(block, name, call, context),
      Type::Method(list, name) => self.call_method(block, *list, name, call),
      Type::Object(_) => {
        let candidates = self.signatures_of(ty, SignatureKind::Call)?;
        let function = match candidates.as_slice() {
          [function] => *function,
          candidates => self.applicable_overload(block, candidates, call.args, usize::MAX)?,
        };
        self.call_signature(block, function, call, context)
      }
      Type::Union(types) => {
        // The members of a union can have the same method, e.g. two literal types.
        let is_plain = |functions: &[Signature], ty: &Type| matches!(ty, Type::Function(function) if functions[*function].type_params.is_none());
        if !types.iter().all(|ty| is_plain(&self.inference.functions, ty)) {
          return None;
        }
        let results: Vec<_> = types
          .iter()
          .map(|ty| match ty {
            Type::Function(function) => self.return_type(*function),
            _ => None,
          })
          .collect();
        Type::union(results)
      }
      // The methods of primitive values.
      Type::BigInt | Type::Literal(..) | Type::Number | Type::Other | Type::String | Type::Template(_) => {
        Some(Type::Other)
      }
      _ => None,
    }
  }

  /// Binding only the receiver preserves its type unless an explicit this parameter has to be removed.
  /// Partial application infers the remaining parameters from the final overload.
  pub(super) fn bound_type(
    &mut self,
    block: usize,
    receiver: &Type,
    method: &Type,
    args: &'a [ExprOrSpread],
  ) -> Option<Type> {
    let calls = self.signatures_of(receiver, SignatureKind::Call)?;
    let (kind, functions) = if calls.is_empty() {
      (
        SignatureKind::Construct,
        self.signatures_of(receiver, SignatureKind::Construct)?,
      )
    } else {
      (SignatureKind::Call, calls)
    };
    let function = *functions.last()?;
    if *method != self.function_member(&"bind".into(), kind)? {
      return None;
    }
    let mut count = 0;
    for arg in args {
      if arg.spread.is_some() {
        let Type::Object(scope) = self.expression_type(block, &arg.expr)? else {
          return None;
        };
        let elements = self.list_elements(scope)?;
        if elements
          .iter()
          .any(|element| element.kind != super::lists::ElementKind::Required)
        {
          return None;
        }
        count += elements.len();
      } else {
        count += 1;
      }
    }
    let count = count.saturating_sub(1);
    if count == 0 {
      // OmitThisParameter keeps the entire callable when unknown extends its receiver.
      let signature = self.inference.functions[function].clone();
      match self.receiver(&signature) {
        None => return Some(receiver.clone()),
        Some(Some(ref ty)) if self.is_assignable(&Type::Unknown, ty)? => return Some(receiver.clone()),
        Some(None) => return None,
        _ => {}
      }
    }
    let function = self.base_signature(function)?;
    let mut signature = self.inference.functions[function].clone();
    let fixed = signature.params.iter().take_while(|param| !param.is_rest).count();
    signature.params.drain(..count.min(fixed));
    if count > 0 && signature.params.last().is_some_and(|param| param.is_rest) {
      let rest = signature.params.last_mut()?;
      let ty = match rest.inferred.take() {
        Some(ty) => ty,
        None => self.type_of(signature.block, rest.annotation?)?,
      };
      // Partial application infers one argument list from the first tuple alternative, even when only the fixed parameters were supplied.
      let list = ty.members().first()?;
      rest.inferred = Some(self.rest(list, count.saturating_sub(fixed))?);
    }
    signature.receiver = None;
    let bound = self.inference.add_signature(signature);
    let mut shape = Shape::object();
    match kind {
      SignatureKind::Call => shape.calls.push(bound),
      SignatureKind::Construct => shape.constructs.push(bound),
    }
    Some(self.shape(shape))
  }

  /// The first overload that accepts the arguments, one of which can have any type.
  pub(super) fn applicable_overload(
    &mut self,
    block: usize,
    candidates: &[usize],
    args: &'a [ExprOrSpread],
    open: usize,
  ) -> Option<usize> {
    if args.iter().any(|arg| arg.spread.is_some()) {
      return None;
    }
    'candidates: for function in self.sorted_overloads(candidates) {
      let mut signature = self.inference.functions[function].clone();
      let count = signature.params.len();
      let is_required = |param: &&Parameter| !param.is_optional && !param.is_rest;
      let has_rest = signature.params.last().is_some_and(|param| param.is_rest);
      if args.len() > count && !has_rest || args.len() < signature.params.iter().filter(is_required).count() {
        continue;
      }
      if let Some(params) = signature.type_params.take() {
        signature.block = self.call_scope(block, args, &signature, params)?;
      }
      let params = self.arguments(&signature)?;
      if args.len() < params.required() || args.len() > params.count() && params.rest.is_none() {
        continue;
      }
      for (index, arg) in args.iter().enumerate().filter(|(index, _)| *index != open) {
        let expected = params.at(index)??;
        let value = self.overload_argument(block, &arg.expr, &expected)?;
        if value.is_any() && !matches!(expected, Type::Any | Type::Unknown) {
          return None;
        }
        if !self.is_assignable(&value, &expected)? {
          continue 'candidates;
        }
      }
      return Some(function);
    }
    None
  }

  /// The type of an argument for an overload. Each overload can ask for another type, so without the known ones, the work
  /// would multiply with each call in the argument of another one.
  fn overload_argument(&mut self, block: usize, arg: &'a Expr, expected: &Type) -> Option<Type> {
    let key = (block, address(arg), expected.clone());
    if let Some(known) = self.inference.overload_arguments.get(&key) {
      return known.clone();
    }
    self.inference.overload_depth += 1;
    let (value, origin) = self.track(|symbols| symbols.initializer(block, arg, Some(Some(expected.clone()))));
    self.inference.overload_depth -= 1;
    if self.inference.overload_depth == 0 {
      self.inference.overload_arguments.clear();
    } else if origin == FINAL {
      self.inference.overload_arguments.insert(key, value.clone());
    }
    value
  }

  /// TypeScript tries the overloads with literal types first.
  fn sorted_overloads(&self, candidates: &[usize]) -> Vec<usize> {
    let has_literal = |function: &usize| {
      let mut params = self.inference.functions[*function].params.iter();
      params.any(|param| param.annotation.is_some_and(TsType::is_ts_lit_type))
    };
    let mut candidates = candidates.to_vec();
    candidates.sort_by_key(|function| !has_literal(function));
    candidates
  }

  fn call_signature(&mut self, block: usize, function: usize, call: Call<'a>, context: &Context) -> Option<Type> {
    let signature = self.inference.functions[function].clone();
    let (scope, annotation) = (signature.block, signature.annotation);
    let Some(type_params) = signature.type_params else {
      return self.return_type(function);
    };
    self.inference.spend()?;
    let args = match call.type_args {
      Some(args) => args.params.iter().map(|ty| self.type_of(block, ty)).collect(),
      None => {
        let site = CallSite {
          result: context.expected.clone().flatten(),
          ..CallSite::new(block, call.args)
        };
        self.infer_arguments(&site, &signature, type_params)
      }
    };
    let types = self.apply(scope, type_params, &args);
    match annotation {
      Some(annotation) => self.type_of(types, annotation),
      None => {
        let ty = self.return_type(function)?;
        self.with_arguments(&ty, types)
      }
    }
  }

  /// A scope with the type arguments that follow from the arguments of a call.
  pub(super) fn call_scope(
    &mut self,
    block: usize,
    args: &'a [ExprOrSpread],
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
  ) -> Option<usize> {
    self.inference.spend()?;
    let types = self.infer_arguments(&CallSite::new(block, args), signature, type_params);
    Some(self.apply(signature.block, type_params, &types))
  }

  /// The same with only the arguments that tell the type of the parameters of one of them, which is a function.
  pub(super) fn scope_before(
    &mut self,
    block: usize,
    args: &'a [ExprOrSpread],
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
    index: usize,
  ) -> Option<usize> {
    self.inference.spend()?;
    let site = CallSite {
      open: Some(index),
      ..CallSite::new(block, args)
    };
    let types = self.infer_arguments(&site, signature, type_params);
    Some(self.apply(signature.block, type_params, &types))
  }

  /// The type arguments of a class that follow from the arguments of its constructor.
  pub(super) fn constructor_arguments(
    &mut self,
    site: &CallSite<'a>,
    parent: usize,
    params: Vec<Parameter<'a>>,
    annotation: Option<&'a TsType>,
    type_params: &'a TsTypeParamDecl,
  ) -> Option<Vec<Option<Type>>> {
    self.inference.spend()?;
    let signature = Signature {
      annotation,
      block: parent,
      params,
      type_params: Some(type_params),
      ..Default::default()
    };
    Some(self.infer_arguments(site, &signature, type_params))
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
      && let Some(result) = self.with_constraints(result)
      && !matches!(result, Type::Any | Type::Unknown)
    {
      self.infer(parameters, annotation, Some(&result), true, &mut found);
    }
    found
  }

  /// The type arguments that follow from the arguments of a call.
  fn infer_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
  ) -> Vec<Option<Type>> {
    let scope = signature.block;
    let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
    for param in &type_params.params {
      let constraint = (scope, param.constraint.as_deref());
      self.inference.call_constraints.insert(param.name.to_id(), constraint);
    }
    let parameters = self.parameter_scope(scope, type_params);
    let mut params = vec![];
    for (param, name) in type_params.params.iter().zip(&names) {
      let constraint = param.constraint.as_deref().map(|ty| self.type_of(scope, ty));
      if param.is_const {
        let is_mutable = constraint
          .iter()
          .flatten()
          .any(|ty| ty.members().iter().any(|ty| self.is_mutable_list(ty)));
        self.inference.const_params.insert(name.clone(), is_mutable);
      }
      params.push(TypeParameter {
        constraint,
        is_const: param.is_const,
        is_key: param.constraint.as_deref().is_some_and(is_key_type),
        is_result: !site.is_instance && self.is_whole_result(parameters, signature, name),
        name: name.clone(),
      });
    }
    // The place for the result decides if no argument does, and it keeps the literal types that it names.
    let mut results = self.expected_arguments(site, signature, parameters, &names);
    let mut expected = vec![];
    let mut has_result = false;
    for param in &params {
      let candidates = results.candidates(&param.name);
      let ty = Type::union(candidates.iter().map(|candidate| candidate.ty.clone()));
      let is_known = !candidates.is_empty() && !param.is_const;
      has_result |= is_known;
      let ty = match (ty, &param.constraint) {
        (Some(ty), Some(Some(constraint))) if is_known => self.limited_argument(ty, None, constraint.clone()),
        (ty, _) => ty,
      };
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
    let mut found = Candidates::new(names.clone(), true);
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
    self.infer_from_arguments(
      site,
      signature,
      &names,
      [parameters, expected_scope, stand_ins],
      &mut found,
    );
    let mut args = vec![];
    for (param, decl) in params.iter().zip(&type_params.params) {
      let candidates = found.take(&param.name);
      let mut ty = if candidates.is_empty() {
        let candidates = results.take(&param.name);
        if !candidates.is_empty() {
          self.inferred_type(param, candidates)
        } else if let Some(default) = decl.default.as_deref() {
          // The default can use the arguments before it.
          let scope = self.apply(scope, type_params, &args);
          self.type_of(scope, default).map(|ty| (ty, None))
        } else {
          args.push(match &param.constraint {
            Some(_) => self.applied_constraint(scope, type_params, &args, decl),
            None => Some(Type::Unknown),
          });
          continue;
        }
      } else {
        self.inferred_type(param, candidates)
      };
      if decl.constraint.is_some()
        && let Some((inferred, fallback)) = ty
      {
        let constraint = self.applied_constraint(scope, type_params, &args, decl);
        ty = constraint
          .and_then(|constraint| self.limited_argument(inferred, fallback, constraint))
          .map(|ty| (ty, None));
      }
      args.push(ty.map(|(ty, _)| ty));
    }
    args
  }

  /// The constraint of a type parameter with the arguments that are known.
  fn applied_constraint(
    &mut self,
    scope: usize,
    type_params: &'a TsTypeParamDecl,
    args: &[Option<Type>],
    param: &'a TsTypeParam,
  ) -> Option<Type> {
    let constraint = param.constraint.as_deref()?;
    let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
    if !uses_any(constraint, &names) {
      return self.type_of(scope, constraint);
    }
    let used = used_names(constraint, &names);
    let is_known = |name: &Id| {
      names
        .iter()
        .position(|other| other == name)
        .is_some_and(|index| index < args.len())
    };
    if !used.iter().all(is_known) {
      return None;
    }
    let mut args = args.to_vec();
    args.resize(names.len(), None);
    let scope = self.apply(scope, type_params, &args);
    self.type_of(scope, constraint)
  }

  /// TypeScript takes the constraint if the inferred type does not belong to it.
  fn limited_argument(&mut self, ty: Type, fallback: Option<Type>, constraint: Type) -> Option<Type> {
    if ty.is_any() || self.is_assignable(&ty, &constraint)? {
      return Some(ty);
    }
    match fallback {
      Some(fallback) if self.is_assignable(&fallback, &constraint)? => Some(fallback),
      _ => Some(constraint),
    }
  }

  /// Read the arguments with the types of the parameters, and match them. In the scopes, the type parameters stand for
  /// themselves, for what the place of the result asks for, and for something with their constraints.
  fn infer_from_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    names: &[Id],
    [parameters, expected_scope, stand_ins]: [usize; 3],
    found: &mut Candidates,
  ) {
    let (block, args) = (site.block, site.args);
    let is_skipped = |index: usize, arg: &ExprOrSpread| {
      site.open.is_some_and(|open| index >= open) && (site.open == Some(index) || is_open_function(&arg.expr))
    };
    for (index, param) in signature.params.iter().enumerate() {
      let Some(annotation) = param.annotation else { continue };
      if !uses_any(annotation, names) {
        continue;
      }
      let element = match annotation {
        TsType::TsArrayType(array) if param.is_rest => &*array.elem_type,
        annotation => annotation,
      };
      let top = names.iter().filter(|name| self.is_whole(parameters, element, name));
      found.top = Some(top.cloned().collect());
      if param.is_rest {
        let Some(rest) = args.get(index..) else { continue };
        if rest
          .iter()
          .enumerate()
          .any(|(position, arg)| is_skipped(index + position, arg))
        {
          continue;
        }
        let list = self.type_of(parameters, annotation);
        if let Some(Type::Parameter(name)) = &list
          && names.contains(name)
        {
          // The parameter stands for a tuple of all remaining arguments.
          let ty = self.rest_argument(block, rest, expected_scope, annotation, name);
          self.infer(parameters, annotation, ty.as_ref(), true, found);
          continue;
        }
        let element = match annotation {
          TsType::TsArrayType(array) if rest.iter().all(|arg| arg.spread.is_none()) => &*array.elem_type,
          annotation => {
            let ty = self.rest_argument(block, rest, expected_scope, annotation, &names[0]);
            self.infer(parameters, annotation, ty.as_ref(), false, found);
            continue;
          }
        };
        for arg in rest {
          let expected = self.type_of(expected_scope, element);
          let ty = self.initializer(block, &arg.expr, Some(expected));
          self.infer(parameters, element, ty.as_ref(), false, found);
        }
        continue;
      }
      let Some(arg) = args.get(index) else { continue };
      if is_skipped(index, arg) {
        continue;
      }
      // Some types need to know more than the name of a type parameter.
      let expected = self
        .type_of(expected_scope, annotation)
        .or_else(|| self.type_of(stand_ins, annotation));
      let mut ty = match arg.spread {
        Some(_) => None,
        None => self.initializer(block, &arg.expr, Some(expected.clone())),
      };
      if let (Some(value), Some(expected)) = (&ty, &expected)
        && self.is_literal_of(value, expected)
      {
        // The place keeps the type of the literal.
        ty = ty.map(Type::fix);
      }
      if param.is_optional {
        // The type of the parameter is a union with `undefined`.
        ty = ty.map(|ty| ty.without(Type::is_undefined).unchecked());
      }
      let target = self.type_of(parameters, annotation);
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
        let is_mixed = |ty: &Type| !ty.is_literal() && ty.members().iter().any(Type::is_unit);
        ty = ty.filter(|ty| !is_mixed(ty));
        ty = ty.map(|ty| if ty.is_unit() { ty.fix() } else { ty });
      }
      self.infer(parameters, annotation, ty.as_ref(), true, found);
    }
  }

  /// The tuple of the arguments for a rest parameter.
  fn rest_argument(
    &mut self,
    block: usize,
    args: &'a [ExprOrSpread],
    scope: usize,
    annotation: &'a TsType,
    name: &Id,
  ) -> Option<Type> {
    let expected = self.type_of(scope, annotation);
    let is_constant =
      matches!(&expected, Some(Type::Parameter(name)) if self.inference.const_params.contains_key(name));
    let mut parts = vec![];
    for (index, arg) in args.iter().enumerate() {
      if arg.spread.is_some() {
        parts.push(Part::Spread(self.expression_type(block, &arg.expr)?));
        continue;
      }
      let expected = match &expected {
        _ if is_constant => Some(Type::Parameter(name.clone())),
        // An element of the type parameter keeps the literals of its constraint.
        Some(Type::Parameter(name)) => Some(Type::Spread(name.clone())),
        Some(ty) => self.expected_element(&ty.clone(), Some(index)),
        None => None,
      };
      let ty = self.initializer(block, &arg.expr, Some(expected.clone()));
      let ty = match (ty, expected) {
        (Some(ty), Some(expected)) => Some(if is_constant || self.is_literal_of(&ty, &expected) {
          ty.fix()
        } else {
          ty.widen()
        }),
        (ty, _) => ty.filter(|ty| !ty.is_unit()),
      };
      parts.push(Part::Element(Element::new(ElementKind::Required, ty)));
    }
    self.tuple(parts, false)
  }

  /// The type that the candidates of a type parameter have in common, and the other one that TypeScript tries if it does not
  /// belong to the constraint.
  fn inferred_type(&mut self, param: &TypeParameter, candidates: Vec<Candidate>) -> Option<(Type, Option<Type>)> {
    let is_primitive = param.is_const
      || param.is_key
      || match &param.constraint {
        Some(Some(ty)) => has_primitive(ty),
        Some(None) => return None,
        None => false,
      };
    let widens = !is_primitive && candidates.iter().all(|candidate| candidate.is_whole) && !param.is_result;
    let (arguments, others): (Vec<_>, Vec<_>) = candidates.into_iter().partition(|candidate| candidate.is_argument);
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
      Some(self.normalized(ty))
    };
    // All arguments have to be possible for the parameters of functions.
    let mut contravariant: Option<Type> = None;
    let mut limits = vec![];
    for candidate in arguments {
      let ty = candidate.ty?;
      limits.push(ty.clone());
      contravariant = Some(match contravariant {
        None => ty,
        Some(known) if self.is_related(Relation::Subtype, &ty, &known)? => ty,
        Some(known) => known,
      });
    }
    let Some(contravariant) = contravariant else {
      return covariant.map(|ty| (ty, None));
    };
    let Some(covariant) = covariant else {
      return Some((contravariant, None));
    };
    let mut is_preferred = false;
    if !covariant.is_never() && !covariant.is_any() {
      for limit in &limits {
        is_preferred |= self.is_assignable(&covariant, limit)?;
      }
    }
    Some(if is_preferred {
      (covariant, Some(contravariant))
    } else {
      (contravariant, Some(covariant))
    })
  }

  /// The type that contains all others, or the union of literal types of the same kind.
  pub(super) fn common_type(&mut self, mut types: Vec<Type>) -> Option<Type> {
    if types.len() > 1 {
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
        types.push(self.union_of_results(literals.into_iter().map(Some))?);
      }
    }
    if types.len() < 2 {
      return types.pop();
    }
    let nullish = types.iter().flat_map(|ty| ty.members()).filter(|ty| ty.is_nullish());
    let nullish: Vec<_> = nullish.cloned().map(Some).collect();
    let types: Vec<_> = types.iter().map(Type::without_nullish).collect();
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

  /// Whether the result of a function can be a type parameter itself.
  fn is_whole_result(&mut self, parameters: usize, signature: &Signature<'a>, name: &Id) -> bool {
    match (signature.annotation, signature.body) {
      (Some(annotation), _) => self.is_whole(parameters, annotation, name),
      (None, Some(body)) => {
        let function = self.inference.add_function(signature.block, body);
        let ty = self.return_type(function);
        let is_parameter = |ty: &Type| ty.as_parameter() == Some(name);
        ty.is_none_or(|ty| ty.members().iter().any(is_parameter))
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
        matches!(name.sym.as_str(), "Awaited" | "Exclude" | "NoInfer" | "NonNullable")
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

/// Whether a constraint such as `T extends string` keeps the literal types of the arguments.
fn has_primitive(constraint: &Type) -> bool {
  let is_primitive = |ty: &Type| {
    matches!(
      ty,
      Type::BigInt | Type::Enum(_) | Type::Literal(..) | Type::Number | Type::String | Type::Template(_)
    )
  };
  constraint.members().iter().any(is_primitive)
}

/// Whether a type is written as `keyof T`.
pub(super) fn is_key_type(ty: &TsType) -> bool {
  matches!(without_parens(ty), TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::KeyOf)
}

/// A type that stands for a type parameter where the place of an argument depends on it, e.g. for `Record<K, V>`. A primitive
/// constraint keeps the literal types of the argument.
fn stand_in(constraint: &Type) -> Option<Type> {
  Type::union(constraint.members().iter().map(|ty| {
    Some(match ty {
      Type::BigInt => Type::fixed(Literal::BigInt("0".into())),
      Type::Number => Type::fixed(Literal::number(0.0)),
      Type::String | Type::Template(_) => Type::string(""),
      ty => ty.clone(),
    })
  }))
}

/// Whether an expression is a function with a parameter that gets its type from the call.
fn is_open_function(expr: &Expr) -> bool {
  let is_open = |pat: &Pat| pattern_annotation(pat).is_none();
  match expr.unwrap_parens() {
    Expr::Arrow(arrow) => arrow.params.iter().any(is_open),
    Expr::Fn(function) => function.function.params.iter().any(|param| is_open(&param.pat)),
    _ => false,
  }
}
