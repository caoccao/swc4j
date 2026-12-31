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

//! Infers the results of calls, including generic and overloaded functions.

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::contexts::{Call, is_callback};
use super::declarations::{FunctionBody, Parameter, Shape, Signature};
use super::expressions::Context;
use super::library::returns_list;
use super::overloads::{CallReceiver, CallSite, Selection};
use super::signatures::SignatureKind;
use super::types::Type;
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

/// The members of a union of functions in the order that they usually have in TypeScript, which creates the types such as
/// `() => void` after the other ones.
pub(super) fn ordered_functions(types: &[Type]) -> Vec<Type> {
  let is_function = |ty: &Type| matches!(ty, Type::Function(_));
  let (functions, mut ordered): (Vec<_>, Vec<_>) = types.iter().cloned().partition(is_function);
  ordered.extend(functions);
  ordered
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

/// The function that a call such as `(() => 1)()` makes and calls.
pub(super) fn called_function(callee: &Expr) -> Option<FunctionBody<'_>> {
  match callee.unwrap_parens() {
    Expr::Arrow(arrow) => Some(FunctionBody::Arrow(arrow)),
    Expr::Fn(function) => Some(FunctionBody::Function(&function.function)),
    _ => None,
  }
}

impl<'a> Symbols<'a> {
  pub(super) fn call(&mut self, block: usize, call: Call<'a>, context: &Context) -> Option<Type> {
    let callee = call.callee;
    if let Some(result) = self.immediate_result(block, callee, context) {
      return Some(result);
    }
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

  /// The result of a call such as `(() => [1])()` in a place that asks for something.
  pub(super) fn immediate_result(&mut self, block: usize, callee: &'a Expr, context: &Context) -> Option<Type> {
    let expected = context.expected.clone()?;
    let body = called_function(callee).filter(|body| body.return_type().is_none() && !body.is_generator())?;
    let result = self.called_result(block, body, expected)?;
    // The arguments tell its own type parameters.
    (body.type_params().is_none() || self.nested_parameters(&result).is_empty()).then_some(result)
  }

  /// The result of a call of a function with this type.
  pub(super) fn call_type(&mut self, block: usize, ty: &Type, call: Call<'a>, context: &Context) -> Option<Type> {
    let known = match ty.plain() {
      Type::Any => return Some(Type::Any),
      // The signature decides about the results of functions.
      Type::Global(name) if passes_values(name, call.args) && self.is_declared_function(name) => None,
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
      let is_method = |ty: &Type| matches!(ty, Type::Method(_, name) if returns_list(name));
      if types.iter().all(is_method) {
        let results: Vec<_> = types
          .iter()
          .map(|ty| self.call_type(block, ty, call, context))
          .collect();
        return Type::union(results);
      }
      let is_flat = |ty: &Type| matches!(ty, Type::Method(_, name) if name == "flat");
      if types.iter().all(is_flat) {
        // This method belongs to the whole value.
        let lists = types.iter().filter_map(|ty| match ty {
          Type::Method(list, _) => Some(Some(Type::Object(*list))),
          _ => None,
        });
        let lists = Type::union(lists)?;
        return self.flat_call(block, &lists, call);
      }
      let ordered = ordered_functions(types);
      let Some(signatures) = self.union_signatures(&ordered) else {
        // A method of arrays such as `indexOf` can have the same result for all of them.
        if !types.iter().all(|ty| matches!(ty, Type::Method(..))) {
          return None;
        }
        let first = self.call_type(block, &types[0], call, context)?;
        for ty in &types[1..] {
          let other = self.call_type(block, ty, call, context)?;
          if !self.is_identical(&first, &other)? {
            return None;
          }
        }
        return Some(first);
      };
      if signatures.is_empty() {
        let method = self.shared_array_method(block, call.callee)?;
        return self.call_type(block, &method, call, context);
      }
      let result = self.call_result(&site, &signatures)?;
      if *ordered != **types && signatures.len() > 1 {
        // Only a result that does not depend on the order is certain.
        let signatures = self.union_signatures(types)?;
        let other = self.call_result(&site, &signatures)?;
        return self.is_identical(&result, &other)?.then_some(result);
      }
      return Some(result);
    }
    let functions = self.signatures_of(ty, SignatureKind::Call)?;
    if functions.is_empty() {
      return None;
    }
    self.call_result(&site, &functions)
  }

  /// Whether the library declares a function.
  fn is_declared_function(&mut self, name: &str) -> bool {
    let functions = self.signatures_of(&Type::Global(name.into()), SignatureKind::Call);
    functions.is_some_and(|functions| !functions.is_empty())
  }

  /// The result of a signature with the type arguments and the object of a call.
  pub(super) fn selected_result(&mut self, site: &CallSite<'a>, selection: Selection) -> Option<Type> {
    let Selection { function, scope } = selection;
    let signature = &self.inference.functions[function];
    if !signature.parts.is_empty() {
      return self.result_of_parts(site, selection);
    }
    let ty = match (signature.type_params, signature.annotation) {
      (None, _) => self.own_return_type(function),
      (Some(_), Some(annotation)) => self.annotated_type(scope, annotation),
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
    let args = self.infer_arguments(site, &signature, type_params);
    let scope = self.apply(parent, type_params, &args);
    self.settle_results(site, &signature, scope);
    Some(args)
  }
}

/// Whether the values for a function of the library have functions.
fn passes_values(name: &str, args: &[ExprOrSpread]) -> bool {
  let mut args = args.iter().enumerate();
  args.any(|(index, arg)| !is_callback(name, index) && passes_function(&arg.expr))
}

/// Whether a value has a function without a written result, as far as the code shows it.
pub(super) fn passes_function(expr: &Expr) -> bool {
  match expr.unwrap_parens() {
    Expr::Array(array) => array
      .elems
      .iter()
      .flatten()
      .any(|element| passes_function(&element.expr)),
    Expr::Arrow(arrow) => arrow.return_type.is_none(),
    Expr::Cond(cond) => passes_function(&cond.cons) || passes_function(&cond.alt),
    Expr::Fn(function) => function.function.return_type.is_none(),
    Expr::Object(object) => object.props.iter().any(|prop| match prop {
      PropOrSpread::Prop(prop) => matches!(&**prop, Prop::KeyValue(pair) if passes_function(&pair.value)),
      PropOrSpread::Spread(_) => false,
    }),
    _ => false,
  }
}
