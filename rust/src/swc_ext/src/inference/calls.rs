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

use super::annotations::{checked_types, is_constraint};
use super::candidates::{Candidate, Candidates};
use super::declarations::{Parameter, Shape, Signature};
use super::expressions::Context;
use super::signatures::SignatureKind;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// A call whose arguments decide about the type parameters of a function.
struct CallSite<'a> {
  args: &'a [ExprOrSpread],
  block: usize,
  /// Whether the result is an object of a class, which is never a type parameter itself.
  is_instance: bool,
  /// The type of the place for the result, if there is one.
  result: Option<Type>,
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

fn uses_any(ty: &TsType, names: &[Id]) -> bool {
  !names.is_empty() && !used_names(ty, names).is_empty()
}

impl<'a> Symbols<'a> {
  pub(super) fn call(&mut self, block: usize, call: &'a CallExpr, context: &Context) -> Option<Type> {
    let Callee::Expr(callee) = &call.callee else {
      return None;
    };
    let ty = if let Expr::Member(member) = callee.unwrap_parens()
      && (member.prop.is_ident_with("bind") || member.prop.is_computed())
    {
      let (receiver, method) = self.member_expression(block, callee)?;
      if let Some(bound) = self.bound_type(block, &receiver, &method, &call.args) {
        return Some(bound);
      }
      method
    } else {
      self.expression_type(block, callee)?
    };
    match ty.plain() {
      Type::Any => Some(Type::Any),
      Type::Function(function) => self.call_signature(block, *function, call, context),
      Type::Global(name) => self.call_global(block, name, call, context),
      Type::Method(list, name) => self.call_method(block, *list, name, call),
      Type::Object(_) => {
        let candidates = self.signatures_of(&ty, SignatureKind::Call)?;
        let [function] = candidates.as_slice() else {
          return self.call_overload(block, &candidates, call);
        };
        self.call_signature(block, *function, call, context)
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

  /// The first overload that accepts the arguments.
  fn call_overload(&mut self, block: usize, candidates: &[usize], call: &'a CallExpr) -> Option<Type> {
    'candidates: for function in &self.sorted_overloads(candidates) {
      let Signature {
        block: scope,
        params,
        type_params,
        ..
      } = self.inference.functions[*function].clone();
      let has_rest = params.last().is_some_and(|param| param.is_rest);
      let required = params
        .iter()
        .filter(|param| !param.is_optional && !param.is_rest)
        .count();
      if call.args.iter().any(|arg| arg.spread.is_some()) {
        return None;
      }
      if call.args.len() < required || (call.args.len() > params.len() && !has_rest) {
        continue;
      }
      if type_params.is_some() || has_rest {
        return None;
      }
      for (param, arg) in params.iter().zip(&call.args) {
        let Some(annotation) = param.annotation else { continue };
        let expected = self.type_of(scope, annotation)?;
        let value = self.initializer(block, &arg.expr, Some(Some(expected.clone())))?;
        if value.is_any() && !matches!(expected, Type::Any | Type::Unknown) {
          return None;
        }
        if !self.is_assignable(&value, &expected)? {
          continue 'candidates;
        }
      }
      return self.return_type(*function);
    }
    None
  }

  /// The first overload that accepts the arguments, one of which can have any type.
  pub(super) fn applicable_overload(
    &mut self,
    block: usize,
    candidates: &[usize],
    args: &'a [ExprOrSpread],
    open: usize,
  ) -> Option<usize> {
    'candidates: for function in self.sorted_overloads(candidates) {
      let signature = self.inference.functions[function].clone();
      if signature.type_params.is_some() {
        return None;
      }
      let params = self.arguments(&signature)?;
      if args.len() < params.required() || args.len() > params.count() && params.rest.is_none() {
        continue;
      }
      for (index, arg) in args.iter().enumerate().filter(|(index, _)| *index != open) {
        let expected = params.at(index)??;
        let value = self.initializer(block, &arg.expr, Some(Some(expected.clone())))?;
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

  fn call_signature(&mut self, block: usize, function: usize, call: &'a CallExpr, context: &Context) -> Option<Type> {
    let signature = self.inference.functions[function].clone();
    let (scope, annotation) = (signature.block, signature.annotation);
    let Some(type_params) = signature.type_params else {
      return self.return_type(function);
    };
    self.inference.spend()?;
    let args = match &call.type_args {
      Some(args) => args.params.iter().map(|ty| self.type_of(block, ty)).collect(),
      None => {
        let expected = context.expected.clone();
        let site = CallSite {
          args: &call.args,
          block,
          is_instance: false,
          result: expected.map(|expected| expected.unwrap_or(Type::Unknown)),
        };
        self.infer_arguments(&site, &signature, type_params)
      }
    };
    let types = self.apply(scope, type_params, &args);
    if let Some(annotation) = annotation {
      return self.type_of(types, annotation);
    }
    match self.return_type(function)? {
      Type::Function(_) | Type::Object(_) => None,
      ty => {
        let arguments = self.inference.type_arguments.get(&types);
        let types: Vec<_> = ty
          .members()
          .iter()
          .map(|ty| match ty {
            Type::Parameter(id) => arguments.and_then(|args| args.get(id)).cloned().flatten(),
            Type::Function(_) | Type::Object(_) => None,
            ty => Some(ty.clone()),
          })
          .collect();
        Type::union(types)
      }
    }
  }

  /// The type arguments of a class that follow from the arguments of its constructor.
  pub(super) fn constructor_arguments(
    &mut self,
    block: usize,
    args: Option<&'a [ExprOrSpread]>,
    parent: usize,
    params: Vec<Parameter<'a>>,
    type_params: &'a TsTypeParamDecl,
  ) -> Option<Vec<Option<Type>>> {
    self.inference.spend()?;
    let site = CallSite {
      args: args.unwrap_or_default(),
      block,
      is_instance: true,
      result: None,
    };
    let signature = Signature {
      block: parent,
      params,
      type_params: Some(type_params),
      ..Default::default()
    };
    Some(self.infer_arguments(&site, &signature, type_params))
  }

  /// The type arguments that follow from the arguments of a call.
  fn infer_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
  ) -> Vec<Option<Type>> {
    let (scope, block, args) = (signature.block, site.block, site.args);
    let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
    // The parameters that the result can be itself keep the literal types of the arguments.
    let parameters = self.parameter_scope(scope, type_params);
    let whole: Vec<_> = names
      .iter()
      .map(|id| !site.is_instance && signature.annotation.is_none_or(|ty| self.is_whole(parameters, ty, id)))
      .collect();
    let mut found = Candidates::new(names.clone(), true);
    // An argument for `const T` is read like one with `as const`.
    let constraints: Vec<_> = type_params
      .params
      .iter()
      .map(|param| param.constraint.as_deref().map(|ty| self.type_of(scope, ty)))
      .collect();
    for (param, constraint) in type_params.params.iter().zip(&constraints) {
      if param.is_const {
        let is_mutable = constraint
          .iter()
          .flatten()
          .any(|ty| ty.members().iter().any(|ty| self.is_mutable_list(ty)));
        self.inference.const_params.insert(param.name.to_id(), is_mutable);
      }
    }
    // A parameter with a primitive constraint keeps the literal types of properties and elements.
    let expected: Vec<_> = constraints
      .iter()
      .zip(&whole)
      .zip(&names)
      .map(|((constraint, is_whole), name)| match (&site.result, constraint) {
        _ if self.inference.const_params.contains_key(name) => Some(Type::Parameter(name.clone())),
        (_, Some(Some(ty))) if has_primitive(ty) => Some(expected_literals(ty)),
        // The place for the result says more about it.
        (Some(result), _) if !matches!(result, Type::Any | Type::Unknown) && *is_whole => Some(result.clone()),
        (_, Some(ty)) => ty.as_ref().map(expected_literals),
        (_, None) => Some(Type::Unknown),
      })
      .collect();
    let expected_scope = self.apply(scope, type_params, &expected);
    for (index, param) in signature.params.iter().enumerate() {
      let Some(annotation) = param.annotation else { continue };
      if param.is_rest {
        let Some(rest) = args.get(index..) else { continue };
        if let TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(id),
          type_params: None,
          ..
        }) = annotation
          && names.contains(&id.to_id())
          && rest.iter().all(|arg| arg.spread.is_none())
        {
          // The parameter stands for a tuple of all remaining arguments.
          let expected = self.type_of(expected_scope, annotation);
          let is_constant = matches!(expected, Some(Type::Parameter(_)));
          let expected = expected.and_then(|ty| if is_constant { Some(ty) } else { self.element(&ty) });
          let keeps_literals = is_constant || expected.as_ref().is_some_and(has_primitive);
          let types: Vec<_> = rest
            .iter()
            .map(|arg| {
              let ty = self.initializer(block, &arg.expr, Some(expected.clone()))?;
              Some(if keeps_literals { ty.fix() } else { ty.widen() })
            })
            .collect();
          let ty = self.shape(Shape::tuple(types));
          self.infer(parameters, annotation, Some(&ty), true, &mut found);
          continue;
        }
        let element = match annotation {
          TsType::TsArrayType(array) if rest.iter().all(|arg| arg.spread.is_none()) => &*array.elem_type,
          _ => {
            self.infer(parameters, annotation, None, false, &mut found);
            continue;
          }
        };
        for arg in rest {
          let expected = self.type_of(expected_scope, element);
          let ty = self.initializer(block, &arg.expr, Some(expected));
          self.infer(parameters, element, ty.as_ref(), false, &mut found);
        }
        continue;
      }
      let Some(arg) = args.get(index) else { continue };
      let expected = self.type_of(expected_scope, annotation);
      let mut ty = match arg.spread {
        Some(_) => None,
        None => self.initializer(block, &arg.expr, Some(expected)),
      };
      if param.is_optional {
        // The type of the parameter is a union with `undefined`.
        ty = ty.map(|ty| ty.without(Type::is_undefined).unchecked());
      }
      self.infer(parameters, annotation, ty.as_ref(), true, &mut found);
    }
    let mut args = vec![];
    let params = type_params.params.iter().zip(names).zip(whole);
    for ((((param, name), is_whole_result), constraint), expected) in params.zip(constraints).zip(expected) {
      // Whether the place for a value asks for a literal type.
      let keeps_literals = expected.is_some_and(|ty| ty.members().iter().any(Type::is_unit));
      let is_primitive = match &constraint {
        _ if param.is_const => true,
        Some(Some(ty)) => has_primitive(ty),
        Some(None) => true,
        None => false,
      };
      let candidates = self.preferred(found.take(&name));
      if candidates.is_empty() {
        if param.default.is_some() {
          // The default can use the arguments before it.
          let scope = self.apply(scope, type_params, &args);
          args.push(param.default.as_deref().and_then(|ty| self.type_of(scope, ty)));
        } else {
          args.push(constraint.unwrap_or(Some(Type::Unknown)));
        }
        continue;
      }
      let widens = !is_primitive && candidates.iter().all(|candidate| candidate.is_whole) && !is_whole_result;
      let has_several = candidates.len() > 1;
      let ty = Type::union(candidates.into_iter().map(|candidate| {
        let ty = candidate.ty?;
        Some(if keeps_literals || (is_primitive && !candidate.is_result) {
          ty.fix()
        } else if widens || candidate.is_result {
          ty.widen()
        } else {
          ty
        })
      }));
      // Only literals of the same kind combine to a union.
      args.push(ty.filter(|ty| !has_several || super::library::has_one_base(ty)));
    }
    args
  }

  /// The candidates that decide. The ones from the parameters of functions only count without a better one. All arguments
  /// then have to be possible, so several of them need a common type.
  fn preferred(&mut self, candidates: Vec<Candidate>) -> Vec<Candidate> {
    let (arguments, mut others): (Vec<_>, Vec<_>) = candidates.into_iter().partition(|candidate| candidate.is_argument);
    let is_open = |candidate: &Candidate| {
      let ty = candidate.ty.as_ref();
      ty.is_some_and(|ty| ty.is_any() || ty.is_never())
    };
    if arguments.is_empty() || !others.is_empty() && !others.iter().all(is_open) {
      return others;
    }
    let ty = arguments.iter().map(|candidate| candidate.ty.clone()).reduce(|a, b| {
      let (a, b) = (a?, b?);
      match self.is_assignable(&b, &a)? {
        true => Some(b),
        false => Some(a),
      }
    });
    others = arguments.into_iter().take(1).collect();
    if let (Some(candidate), Some(ty)) = (others.first_mut(), ty) {
      candidate.ty = ty;
    }
    others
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

/// A type that stands for a constraint when a literal asks whether its type stays.
fn expected_literals(constraint: &Type) -> Type {
  match constraint {
    Type::BigInt => Type::fixed(Literal::BigInt("0".into())),
    Type::Number => Type::fixed(Literal::number(0.0)),
    Type::String | Type::Template(_) => Type::string(""),
    ty => ty.clone(),
  }
}
