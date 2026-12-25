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

use super::contexts::Call;
use super::declarations::{Parameter, Relation, Shape, Signature};
use super::expressions::Context;
use super::overloads::{CallReceiver, CallSite, Selection};
use super::signatures::SignatureKind;
use super::types::{MAX_TYPES, Type};
use crate::symbols::Symbols;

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
pub(super) fn used_names(ty: &TsType, names: &[Id]) -> Vec<Id> {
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
    let known = match ty.plain() {
      Type::Any => return Some(Type::Any),
      Type::Global(name) => self.call_global(block, name, call, context),
      Type::Method(list, name) => self.call_method(block, *list, name, call),
      // The methods of primitive values.
      Type::BigInt | Type::Literal(..) | Type::Number | Type::Other | Type::String | Type::Template(_) => {
        return Some(Type::Other);
      }
      _ => None,
    };
    if known.is_some() {
      return known;
    }
    let site = CallSite {
      is_unclear: matches!(context.expected, Some(None)),
      result: context.expected.clone().flatten(),
      ..self.call_site(block, call)
    };
    if let Type::Union(types) = ty.plain() {
      return self.call_union(&site, types);
    }
    let functions = self.signatures_of(ty, SignatureKind::Call)?;
    if functions.is_empty() {
      return None;
    }
    self.call_result(&site, &functions)
  }

  /// The result of a call of a value with one of several types.
  fn call_union(&mut self, site: &CallSite<'a>, types: &[Type]) -> Option<Type> {
    let mut lists = vec![];
    for ty in types {
      let functions = self.signatures_of(ty, SignatureKind::Call)?;
      if functions.is_empty() || functions.len() > MAX_TYPES {
        return None;
      }
      lists.push(functions);
    }
    let (groups, is_ordered) = self.union_signatures(&lists)?;
    if let [functions] = groups.as_slice() {
      return self.call_group(site, functions);
    }
    // All functions of a group have to accept the arguments.
    for relation in [Relation::Subtype, Relation::Assignable] {
      let mut accepted = vec![];
      for functions in &groups {
        let mut is_accepted = true;
        for function in functions {
          let mut skips = true;
          is_accepted = is_accepted && self.overload(site, *function, relation, &mut skips)?.is_some();
        }
        if is_accepted {
          accepted.push(functions);
        }
      }
      match accepted.as_slice() {
        [] => {}
        [functions] => return self.call_group(site, functions),
        [functions, ..] if is_ordered => return self.call_group(site, functions),
        _ => return None,
      }
    }
    None
  }

  /// The signatures that TypeScript finds for a value with one of several types. Each of them stands for one function of each
  /// type. The result also tells whether their order is known.
  fn union_signatures(&mut self, lists: &[Vec<usize>]) -> Option<(Vec<Vec<usize>>, bool)> {
    let is_generic = |symbols: &Self, function: usize| symbols.inference.functions[function].type_params.is_some();
    if lists.iter().all(|list| list.len() == 1) {
      return Some((vec![lists.concat()], true));
    }
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut is_exact = true;
    for (index, list) in lists.iter().enumerate() {
      for function in list {
        let mut is_known = false;
        for group in &groups {
          is_known |= self.has_identical_parameters(group[0], *function)?;
        }
        if is_known || is_generic(self, *function) {
          continue;
        }
        let mut group = vec![*function];
        for (position, others) in lists.iter().enumerate() {
          if position != index {
            let others = others.iter().copied().filter(|other| !is_generic(self, *other));
            let others: Vec<_> = others.collect();
            if let Some((other, is_identical)) = self.matching_signature(*function, &others)? {
              is_exact &= is_identical;
              group.push(other);
            }
          }
        }
        if group.len() == lists.len() {
          groups.push(group);
        }
      }
    }
    if !groups.is_empty() {
      return Some((groups, is_exact));
    }
    // Without a common signature, only one of the types can have several of them.
    let mut overloaded = lists.iter().filter(|list| list.len() > 1);
    let (Some(overloads), None) = (overloaded.next(), overloaded.next()) else {
      return None;
    };
    let others: Vec<_> = lists
      .iter()
      .filter(|list| list.len() == 1)
      .map(|list| list[0])
      .collect();
    let groups = overloads
      .iter()
      .map(|function| [&[*function], others.as_slice()].concat());
    Some((groups.collect(), true))
  }

  /// The signature that has the same parameters as another one, or else one that also accepts all of its arguments.
  fn matching_signature(&mut self, function: usize, others: &[usize]) -> Option<Option<(usize, bool)>> {
    for other in others {
      if self.has_identical_parameters(function, *other)? {
        return Some(Some((*other, true)));
      }
    }
    let known = self.inference.functions[function].clone();
    let params = self.arguments(&known)?;
    for other in others {
      let signature = self.inference.functions[*other].clone();
      let accepted = self.arguments(&signature)?;
      let mut is_matched = accepted.required() <= params.required();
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
        return Some(Some((*other, false)));
      }
    }
    Some(None)
  }

  /// The result of a call of one of several functions. An argument belongs to all of them, so that its parameter has an
  /// intersection of their types.
  fn call_group(&mut self, site: &CallSite<'a>, functions: &[usize]) -> Option<Type> {
    let is_generic = |symbols: &Self, function: &usize| symbols.inference.functions[*function].type_params.is_some();
    let mut results = vec![];
    let (generic, others): (Vec<_>, Vec<_>) = functions
      .iter()
      .copied()
      .partition(|function| is_generic(self, function));
    for function in &others {
      let selection = self.selected_signature(site, &[*function])?;
      results.push(self.selected_result(site, selection));
    }
    let Some((first, generic)) = generic.split_first() else {
      return Type::union(results);
    };
    let mut signature = self.inference.functions[*first].clone();
    let type_params = signature.type_params?;
    let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
    // Another generic function can only share the type parameters if it asks the same of its arguments.
    for function in generic {
      let own = self.shared_signature(*first, type_params)?;
      let other = self.shared_signature(*function, type_params)?;
      if !self.has_identical_parameters(own, other)? {
        return None;
      }
    }
    for other in &others {
      let known = self.inference.functions[*other].clone();
      let params = self.arguments(&known)?;
      for (index, param) in signature.params.iter_mut().enumerate() {
        if !param.annotation.is_some_and(|annotation| uses_any(annotation, &names)) {
          continue;
        }
        match params.at(index) {
          None | Some(Some(Type::Unknown)) => {}
          // Together with `any`, no type parameter is left.
          Some(Some(ty)) if ty.is_any() => param.annotation = None,
          Some(ty) => {
            param.limit = Some(match param.limit.take() {
              Some(limit) => self.intersection([Some(limit), ty])?,
              None => ty?,
            });
          }
        }
      }
    }
    let args = match &site.type_args {
      Some(args) => args.to_vec(),
      None => self.infer_arguments(site, &signature, type_params),
    };
    for function in std::iter::once(first).chain(generic) {
      let known = &self.inference.functions[*function];
      let (block, type_params) = (known.block, known.type_params?);
      let scope = self.apply(block, type_params, &args);
      results.push(self.selected_result(
        site,
        Selection {
          function: *function,
          scope,
        },
      ));
    }
    Type::union(results)
  }

  /// The result of a signature with the type arguments and the object of a call.
  pub(super) fn selected_result(&mut self, site: &CallSite<'a>, selection: Selection) -> Option<Type> {
    let Selection { function, scope } = selection;
    let signature = &self.inference.functions[function];
    let ty = match (signature.type_params, signature.annotation) {
      (None, _) => self.own_return_type(function),
      (Some(_), Some(annotation)) => self.type_of(scope, annotation),
      (Some(_), None) => {
        let ty = self.own_return_type(function)?;
        self.with_arguments(&ty, scope)
      }
    }?;
    if !self.inference.has_receivers || !self.mentions_receiver_type(&ty)? {
      return Some(ty);
    }
    if self.inference.functions[function].object.is_some() {
      return self.type_for_object(ty, function);
    }
    match self.call_receiver(site) {
      CallReceiver::Object(receiver) | CallReceiver::Unchecked(receiver) => self.with_receiver(&ty, &receiver?),
      CallReceiver::Void => None,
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
}
