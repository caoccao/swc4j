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

use std::collections::HashMap;

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::declarations::Signature;
use super::expressions::Context;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// A type that an argument gives a type parameter.
pub(super) struct Candidate {
  pub ty: Option<Type>,
  /// Whether it is the result of a function, which gets a wider type.
  is_result: bool,
  /// Whether the parameter has exactly this type, not a part of it.
  is_whole: bool,
}

pub(super) type Candidates = HashMap<Id, Vec<Candidate>>;

/// A call whose arguments decide about the type parameters of a function.
struct CallSite<'a> {
  args: &'a [ExprOrSpread],
  block: usize,
  /// The type of the place for the result, if there is one.
  result: Option<Type>,
}

/// The names after `infer` in a conditional type.
#[derive(Default)]
pub(super) struct InferredNames(pub Vec<Id>);

impl Visit for InferredNames {
  fn visit_ts_conditional_type(&mut self, _: &TsConditionalType) {}

  fn visit_ts_infer_type(&mut self, infer: &TsInferType) {
    self.0.push(infer.type_param.name.to_id());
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

impl<'a> Symbols<'a> {
  pub(super) fn call(&mut self, block: usize, call: &'a CallExpr, context: &Context) -> Option<Type> {
    let Callee::Expr(callee) = &call.callee else {
      return None;
    };
    match self.expression_type(block, callee)? {
      Type::Any => Some(Type::Any),
      Type::Function(function) => self.call_signature(block, function, call, context),
      Type::Global(name) => self.call_global(block, &name, call, context),
      Type::Method(list, name) => self.call_method(block, list, &name, &call.args),
      Type::Object(scope) => {
        let signatures = self.inference.signatures(scope).to_vec();
        // The implementation of an overloaded function is not visible.
        let is_overload = |function: &usize| self.inference.functions[*function].body.is_none();
        let overloads: Vec<_> = signatures.iter().copied().filter(is_overload).collect();
        let candidates = if overloads.is_empty() { signatures } else { overloads };
        let [function] = candidates.as_slice() else {
          return self.call_overload(block, &candidates, call);
        };
        self.call_signature(block, *function, call, context)
      }
      // The methods of primitive values.
      Type::Literal(..) | Type::Number | Type::Other | Type::String => Some(Type::Other),
      _ => None,
    }
  }

  /// The first overload that accepts the arguments.
  fn call_overload(&mut self, block: usize, candidates: &[usize], call: &'a CallExpr) -> Option<Type> {
    // TypeScript tries the ones with literal types first.
    let has_literal = |function: &usize| {
      let mut params = self.inference.functions[*function].params.iter();
      params.any(|param| param.annotation.is_some_and(TsType::is_ts_lit_type))
    };
    let mut candidates = candidates.to_vec();
    candidates.sort_by_key(|function| !has_literal(function));
    'candidates: for function in &candidates {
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
        let value = self.initializer(block, &arg.expr, Some(Some(expected.clone())), false)?;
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

  /// The type arguments that follow from the arguments of a call.
  fn infer_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
  ) -> Vec<Option<Type>> {
    let (scope, block, args) = (signature.block, site.block, site.args);
    let is_whole_result = |id: &Id| signature.annotation.is_none_or(|ty| has_whole(ty, id));
    let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
    let mut found = Candidates::new();
    let is_constant = type_params.params.iter().any(|param| param.is_const);
    let constraints: Vec<_> = type_params
      .params
      .iter()
      .map(|param| param.constraint.as_deref().map(|ty| self.type_of(scope, ty)))
      .collect();
    // A parameter with a primitive constraint keeps the literal types of properties and elements.
    let expected: Vec<_> = constraints
      .iter()
      .zip(&names)
      .map(|(constraint, name)| match (&site.result, constraint) {
        // The place for the result says more about it.
        (Some(result), _) if !matches!(result, Type::Any | Type::Unknown) && is_whole_result(name) => {
          Some(result.clone())
        }
        (_, Some(ty)) => ty.as_ref().map(expected_literals),
        (_, None) => Some(Type::Unknown),
      })
      .collect();
    let expected_scope = self.apply(scope, type_params, &expected);
    for (index, param) in signature.params.iter().enumerate() {
      let Some(annotation) = param.annotation else { continue };
      if param.is_rest {
        let Some(rest) = args.get(index..) else { continue };
        let element = match annotation {
          TsType::TsArrayType(array) if rest.iter().all(|arg| arg.spread.is_none()) => &*array.elem_type,
          _ => {
            self.infer(scope, annotation, None, &names, false, &mut found);
            continue;
          }
        };
        for arg in rest {
          let expected = self.type_of(expected_scope, element);
          let ty = self.initializer(block, &arg.expr, Some(expected), false);
          self.infer(scope, element, ty.as_ref(), &names, false, &mut found);
        }
        continue;
      }
      let expected = self.type_of(expected_scope, annotation);
      let context = Context {
        is_constant,
        expected: Some(expected),
        ..Default::default()
      };
      let ty = match args.get(index) {
        Some(ExprOrSpread { spread: None, expr }) if param.is_optional => {
          let ty = self.expression(block, expr, &context);
          ty.map(|ty| ty.without(super::declarations::is_undefined))
        }
        Some(ExprOrSpread { spread: None, expr }) => self.expression(block, expr, &context),
        Some(_) => None,
        None => continue,
      };
      self.infer(scope, annotation, ty.as_ref(), &names, true, &mut found);
    }
    let mut args = vec![];
    for (((param, name), constraint), expected) in type_params.params.iter().zip(names).zip(constraints).zip(expected) {
      // Whether the place for a value asks for a literal type.
      let keeps_literals = expected.is_some_and(|ty| ty.members().iter().any(Type::is_unit));
      let is_primitive = match &constraint {
        Some(Some(ty)) => {
          let is_primitive = |ty: &Type| matches!(ty, Type::Enum(_) | Type::Literal(..) | Type::Number | Type::String);
          ty.members().iter().any(is_primitive)
        }
        Some(None) => true,
        None => false,
      };
      let Some(candidates) = found.remove(&name) else {
        if param.default.is_some() {
          // The default can use the arguments before it.
          let scope = self.apply(scope, type_params, &args);
          args.push(param.default.as_deref().and_then(|ty| self.type_of(scope, ty)));
        } else {
          args.push(constraint.unwrap_or(Some(Type::Unknown)));
        }
        continue;
      };
      let widens = !is_primitive && candidates.iter().all(|candidate| candidate.is_whole) && !is_whole_result(&name);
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
      let kinds = ty.as_ref().map_or(0, |ty| {
        let mut kinds: Vec<_> = ty.members().iter().map(|ty| ty.base()).collect();
        kinds.dedup();
        kinds.len()
      });
      // Only literals of the same kind combine to a union.
      args.push(ty.filter(|_| !has_several || kinds <= 1));
    }
    args
  }

  /// Match the type of an argument with the annotation of its parameter.
  pub(super) fn infer(
    &mut self,
    scope: usize,
    annotation: &'a TsType,
    ty: Option<&Type>,
    names: &[Id],
    is_whole: bool,
    found: &mut Candidates,
  ) {
    let mut used = UsedNames { names, used: vec![] };
    annotation.visit_with(&mut used);
    if used.used.is_empty() {
      return;
    }
    let mut parts: Vec<(&'a TsType, Option<Type>)> = vec![];
    match (annotation, ty) {
      (TsType::TsInferType(infer), ty) => {
        let id = infer.type_param.name.to_id();
        let candidate = Candidate {
          ty: ty.cloned(),
          is_result: false,
          is_whole,
        };
        return found.entry(id).or_default().push(candidate);
      }
      (
        TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(id),
          type_params: None,
          ..
        }),
        ty,
      ) if names.contains(&id.to_id()) => {
        let candidate = Candidate {
          ty: ty.cloned(),
          is_result: false,
          is_whole,
        };
        return found.entry(id.to_id()).or_default().push(candidate);
      }
      (TsType::TsParenthesizedType(inner), ty) => {
        return self.infer(scope, &inner.type_ann, ty, names, is_whole, found);
      }
      (TsType::TsTypeOperator(operator), ty) if operator.op == TsTypeOperatorOp::ReadOnly => {
        return self.infer(scope, &operator.type_ann, ty, names, is_whole, found);
      }
      (TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)), Some(ty)) => {
        let is_nullish = |ty: &TsType| {
          matches!(ty, TsType::TsKeywordType(keyword)
            if matches!(keyword.kind, TsKeywordTypeKind::TsNullKeyword | TsKeywordTypeKind::TsUndefinedKeyword))
        };
        let rest: Vec<_> = union.types.iter().filter(|ty| !is_nullish(ty)).collect();
        if let [rest] = rest.as_slice() {
          return self.infer(scope, rest, Some(&ty.without_nullish()), names, is_whole, found);
        }
        // The type parameter gets the members that the other types do not have.
        let is_used = |ty: &TsType| {
          let mut used = UsedNames { names, used: vec![] };
          ty.visit_with(&mut used);
          !used.used.is_empty()
        };
        let (generic, others): (Vec<_>, Vec<_>) = union.types.iter().partition(|ty| is_used(ty));
        if let [generic] = generic.as_slice() {
          let others: Vec<_> = others.into_iter().map(|ty| self.type_of(scope, ty)).collect();
          let is_other = |ty: &Type| others.iter().flatten().any(|other| other.has(ty));
          let rest = ty.without(is_other);
          if others.iter().all(Option::is_some) {
            if !rest.is_never() {
              self.infer(scope, generic, Some(&rest), names, is_whole, found);
            }
            return;
          }
        }
      }
      (TsType::TsArrayType(array), Some(ty)) => parts.push((&array.elem_type, self.element(ty))),
      (
        TsType::TsTypeRef(TsTypeRef {
          type_name: TsEntityName::Ident(id),
          type_params: Some(args),
          ..
        }),
        Some(ty),
      ) if matches!(
        id.sym.as_str(),
        "Array" | "Iterable" | "ReadonlyArray" | "ReadonlySet" | "Set"
      ) =>
      {
        if let [element] = args.params.as_slice() {
          parts.push((element, self.element(ty)));
        }
      }
      (TsType::TsTupleType(tuple), Some(ty))
        if tuple.elem_types.iter().all(|element| !element.ty.is_ts_rest_type()) =>
      {
        for (index, element) in tuple.elem_types.iter().enumerate() {
          parts.push((&element.ty, self.member(ty, &index.to_string().into())));
        }
      }
      (TsType::TsTypeLit(literal), Some(ty)) => {
        for member in &literal.members {
          if let TsTypeElement::TsPropertySignature(prop) = member
            && let Some(annotation) = &prop.type_ann
            && let Expr::Ident(id) = &*prop.key
            && !prop.computed
          {
            parts.push((&annotation.type_ann, self.member(ty, &id.sym)));
          }
        }
      }
      (TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(function)), Some(Type::Function(value)))
        if self.inference.functions[*value].type_params.is_none() =>
      {
        let result = &*function.type_ann.type_ann;
        let ty = self.returned_literal(*value);
        let mut results = Candidates::new();
        self.infer(scope, result, ty.as_ref(), names, false, &mut results);
        for (id, mut candidates) in results {
          candidates.iter_mut().for_each(|candidate| candidate.is_result = true);
          found.entry(id).or_default().extend(candidates);
        }
        return;
      }
      _ => {}
    }
    for (part, ty) in &parts {
      self.infer(scope, part, ty.as_ref(), names, false, found);
    }
    // The parts that this does not follow make the parameters unknown.
    if parts.is_empty() {
      for id in used.used {
        let candidate = Candidate {
          ty: None,
          is_result: false,
          is_whole,
        };
        found.entry(id).or_default().push(candidate);
      }
    }
  }
}

/// Whether a result is the type parameter itself or a union with it. It then keeps the literal types of the arguments.
fn has_whole(ty: &TsType, id: &Id) -> bool {
  match ty {
    TsType::TsParenthesizedType(ty) => has_whole(&ty.type_ann, id),
    TsType::TsTypeRef(TsTypeRef {
      type_name: TsEntityName::Ident(name),
      ..
    }) => name.to_id() == *id,
    TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
      union.types.iter().any(|ty| has_whole(ty, id))
    }
    _ => false,
  }
}

/// A type that stands for a constraint when a literal asks whether its type stays.
fn expected_literals(constraint: &Type) -> Type {
  match constraint {
    Type::Number => Type::fixed(Literal::number(0.0)),
    Type::String => Type::string(""),
    ty => ty.clone(),
  }
}
