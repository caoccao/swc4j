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

//! Replays the call of a function with a literal and its result for the type parameters.

use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;

use super::literals::{ArgumentFunction, ArgumentLiteral, ArrayPart, LiteralKind, Returned};
use super::matching::Inferred;
use super::nodes::{MappedKeys, MappedNode, Node, NodeId, Reduction, Replay, ReplayParameter, Step, TupleElement};
use super::relations::Relation;
use crate::inference::annotations::{key_operand, without_parens};
use crate::inference::calls::called_function;
use crate::inference::declarations::{Field, FunctionBody, Kind, Names, Shape};
use crate::inference::flow::address;
use crate::inference::lists::{Element, ElementKind, Part};
use crate::inference::signatures::SignatureKind;
use crate::inference::types::{Literal, Type};
use crate::symbols::Symbols;

/// How many parts the arguments of a replay can have.
const MAX_LITERALS: usize = 100;

/// The type of the parameter in one of the functions that a call belongs to.
pub(in crate::inference) struct ReplayPlace<'a> {
  pub annotation: &'a TsType,
  /// The type parameters of this function.
  pub names: Vec<Id>,
  /// The scope in which the type parameters stand for themselves.
  pub scope: usize,
}

/// An argument, and its places in the functions that a call belongs to.
pub(in crate::inference) struct ReplayArgument<'a> {
  pub expr: &'a Expr,
  pub places: Vec<ReplayPlace<'a>>,
}

/// A call whose arguments tell the type parameters.
pub(in crate::inference) struct ReplayCall<'a> {
  pub arguments: Vec<ReplayArgument<'a>>,
  /// The scope of the code with the call.
  pub block: usize,
  /// Whether the result can be the first type parameter itself, which keeps the literal types of the arguments.
  pub is_result: bool,
  /// The type parameters in the places of the arguments.
  pub params: Vec<&'a TsTypeParam>,
  /// The scope in which they stand for themselves.
  pub scope: usize,
}

impl<'a> Symbols<'a> {
  /// The type argument for the first type parameter of a call with a literal as its argument. Another one can only have its keys.
  /// There is no result if the replay does not know enough about the call. This also decides about the results of the functions
  /// in the arguments.
  pub(in crate::inference) fn replay_call(&mut self, call: &ReplayCall<'a>) -> Option<Type> {
    let mut replay = Replay::default();
    // TypeScript has this type before all other ones, which decides about the order of a union.
    replay.add(Node::Skipped);
    let names: Vec<_> = call.params.iter().map(|param| param.name.to_id()).collect();
    for param in &call.params {
      let constraint = match param.constraint.as_deref() {
        Some(constraint) => Some(self.replay_type(&names, call.scope, constraint, &mut replay)?),
        None => None,
      };
      replay.params.push(ReplayParameter {
        constraint,
        is_const: param.is_const,
        is_result: call.is_result && replay.params.is_empty(),
      });
      replay.inferred.push(Inferred::default());
    }
    // Another type parameter can only be `K extends keyof T`.
    let first = replay.add(Node::Parameter(0));
    let keys = replay.add(Node::Keys(first));
    let others: Vec<_> = replay.params.iter().skip(1).map(|param| param.constraint).collect();
    if !matches!(others.as_slice(), [] | [_]) || others.iter().any(|constraint| *constraint != Some(keys)) {
      return None;
    }
    let mut roots = vec![];
    for argument in &call.arguments {
      let mut combined: Option<NodeId> = None;
      for place in &argument.places {
        self.replay_parts(&place.names, place.scope, place.annotation, &mut replay)?;
        let ty = self.replay_type(&place.names, place.scope, place.annotation, &mut replay)?;
        // TypeScript combines two functions at a time.
        combined = Some(match combined {
          Some(known) => replay.intersection(&[known, ty])?,
          None => ty,
        });
      }
      replay.places.push(combined?);
    }
    for argument in 0..call.arguments.len() {
      // A place such as `T | unknown` says nothing about the type parameters.
      if replay.is_generic(replay.places[argument]) {
        let expr = call.arguments[argument].expr;
        roots.push(self.replay_literal(call, argument, expr, None, false, &mut replay)?);
      }
    }
    if roots.is_empty() {
      return None;
    }
    let has_default = call.params[0].default.is_some();
    if roots.iter().any(|root| replay.has_method(*root)) {
      // TypeScript looks at the call without the methods first.
      let places = replay.places.clone();
      replay.skips_methods = true;
      replay.resolve_call(&roots, has_default)?;
      replay.skips_methods = false;
      replay.places = places;
    }
    let ty = replay.resolve_call(&roots, has_default)?;
    replay.step = Step::Finish;
    // Resolve the containing result first. Reducing the union of its elements may be
    // the first operation that asks for a nested signature.
    for index in (0..replay.functions.len()).rev() {
      replay.ask(index)?;
    }
    let ty = self.replayed_type(&replay, ty)?;
    for function in &replay.functions {
      for (index, ty) in &function.defaults {
        self.inference.functions[function.signature].params[*index].inferred = Some(ty.clone());
      }
      let Returned::Value(value) = function.returned else {
        let result = self.replayed_type(&replay, function.result?)?;
        self.inference.unclear_functions.remove(&function.address);
        self.inference.settle_result(function.address, result);
        continue;
      };
      let result = match replay.nodes[function.result?] {
        Node::Promise(ty) if function.is_async => ty,
        _ => function.result?,
      };
      let value = match &replay.nodes[value] {
        // Only the place for a promise keeps the type in one.
        Node::Plain(ty) if result == value && function.is_async => {
          self.library_type(&"Promise".into(), &[Some(ty.clone())])
        }
        Node::Plain(ty) if result == value => Some(ty.clone()),
        _ => None,
      };
      self.inference.unclear_functions.remove(&function.address);
      if !self.inference.compared_functions.contains_key(&function.address) {
        self.inference.decide_result(function.address, value);
      }
    }
    Some(ty)
  }

  /// TypeScript makes the types in an annotation before the annotation itself, but arrays and functions only with the types around
  /// them. The order of the members of a union follows from that, and so the order of the candidates.
  fn replay_parts(&mut self, names: &[Id], scope: usize, annotation: &'a TsType, replay: &mut Replay) -> Option<()> {
    let annotation = without_parens(annotation);
    let parts: Vec<&'a TsType> = match annotation {
      TsType::TsArrayType(ty) => return self.replay_parts(names, scope, &ty.elem_type, replay),
      TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(ty)) => {
        return self.replay_parts(names, scope, &ty.type_ann.type_ann, replay);
      }
      TsType::TsTupleType(ty) => ty.elem_types.iter().map(|element| &*element.ty).collect(),
      TsType::TsTypeOperator(ty) => {
        self.replay_parts(names, scope, &ty.type_ann, replay)?;
        if !without_parens(&ty.type_ann).is_ts_tuple_type() {
          return Some(());
        }
        vec![]
      }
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
      TsType::TsTypeLit(_) | TsType::TsMappedType(_) => vec![],
      _ => return Some(()),
    };
    for part in parts {
      if !part.is_ts_rest_type() {
        self.replay_parts(names, scope, part, replay)?;
      }
    }
    self.replay_type(names, scope, annotation, replay).map(|_| ())
  }

  /// The type for an annotation.
  fn replay_type(&mut self, names: &[Id], scope: usize, annotation: &'a TsType, replay: &mut Replay) -> Option<NodeId> {
    self.nested(|symbols| symbols.nested_replay_type(names, scope, annotation, replay))
  }

  fn nested_replay_type(
    &mut self,
    names: &[Id],
    scope: usize,
    annotation: &'a TsType,
    replay: &mut Replay,
  ) -> Option<NodeId> {
    replay.spend_on_annotation()?;
    match without_parens(annotation) {
      TsType::TsArrayType(ty) => {
        let element = self.replay_type(names, scope, &ty.elem_type, replay)?;
        Some(replay.array(element, false))
      }
      TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(ty))
        if ty.params.is_empty() && ty.type_params.is_none() =>
      {
        let result = self.replay_type(names, scope, &ty.type_ann.type_ann, replay)?;
        Some(replay.add(Node::Signature(result)))
      }
      TsType::TsMappedType(ty) => self.replay_mapped_type(names, scope, ty, replay),
      TsType::TsTupleType(ty) => {
        let mut elements = vec![];
        for element in &ty.elem_types {
          let (ty, is_optional, is_rest) = match without_parens(&element.ty) {
            TsType::TsOptionalType(ty) => (&*ty.type_ann, true, false),
            TsType::TsRestType(ty) => match without_parens(&ty.type_ann) {
              TsType::TsArrayType(ty) => (&*ty.elem_type, false, true),
              _ => return None,
            },
            ty => (ty, false, false),
          };
          elements.push(TupleElement {
            is_optional,
            is_rest,
            ty: self.replay_type(names, scope, ty, replay)?,
          });
        }
        if elements.iter().filter(|element| element.is_rest).count() > 1 {
          return None;
        }
        if let [TupleElement { is_rest: true, ty, .. }] = *elements {
          return Some(replay.array(ty, false));
        }
        Some(replay.add(Node::Tuple {
          elements,
          is_literal: false,
          is_readonly: false,
        }))
      }
      TsType::TsTypeOperator(TsTypeOperator {
        op: TsTypeOperatorOp::KeyOf,
        type_ann,
        ..
      }) => {
        let object = self.replay_type(names, scope, type_ann, replay)?;
        matches!(replay.nodes[object], Node::Parameter(_)).then(|| replay.add(Node::Keys(object)))
      }
      TsType::TsTypeOperator(TsTypeOperator {
        op: TsTypeOperatorOp::ReadOnly,
        type_ann,
        ..
      }) => {
        let list = self.replay_type(names, scope, type_ann, replay)?;
        replay.with_readonly(list, true)
      }
      TsType::TsTypeLit(ty) if !ty.members.is_empty() => {
        let key = (address(ty), scope);
        if let Some(known) = replay.parts.get(&key) {
          return Some(*known);
        }
        let mut props = vec![];
        for member in &ty.members {
          let TsTypeElement::TsPropertySignature(prop) = member else {
            return None;
          };
          let (Expr::Ident(name), false, false, false) = (&*prop.key, prop.computed, prop.optional, prop.readonly)
          else {
            return None;
          };
          let ty = self.replay_type(names, scope, &prop.type_ann.as_ref()?.type_ann, replay)?;
          props.push((name.sym.clone(), ty));
        }
        let object = replay.object(props, false, false);
        replay.parts.insert(key, object);
        Some(object)
      }
      TsType::TsTypeRef(reference) => self.replay_reference(names, scope, annotation, reference, replay),
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty)) => {
        let types = ty.types.iter().map(|ty| self.replay_type(names, scope, ty, replay));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        replay.intersection(&types)
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(ty)) => {
        let types = ty.types.iter().map(|ty| self.replay_type(names, scope, ty, replay));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        replay.union(&types, Reduction::Literal)
      }
      annotation => {
        let ty = self.type_of(scope, annotation)?;
        self.replay_known_type(names, &ty, replay)
      }
    }
  }

  fn replay_reference(
    &mut self,
    names: &[Id],
    scope: usize,
    annotation: &'a TsType,
    reference: &'a TsTypeRef,
    replay: &mut Replay,
  ) -> Option<NodeId> {
    let args = reference.type_params.as_ref().map_or(&[][..], |args| &args.params);
    if let Some((parent, alias)) = self.type_alias(scope, &reference.type_name) {
      self.inference.spend()?;
      let scope = match alias.type_params.as_deref() {
        Some(params) => {
          let args: Vec<_> = args.iter().map(|ty| self.type_of(scope, ty)).collect();
          if args.iter().any(Option::is_none) {
            return None;
          }
          self.apply(parent, params, &args)
        }
        None => parent,
      };
      return self.replay_type(names, scope, &alias.type_ann, replay);
    }
    let TsEntityName::Ident(name) = &reference.type_name else {
      return None;
    };
    let is_global = Self::is_library_name(name) || self.is_unresolved(name) && self.is_global_type(scope, &name.sym);
    if !is_global {
      let ty = self.type_of(scope, annotation)?;
      return self.replay_known_type(names, &ty, replay);
    }
    let modifiers = match &*name.sym {
      "Partial" => (Some(true), None),
      "Readonly" => (None, Some(true)),
      "Required" => (Some(false), None),
      _ => (None, None),
    };
    match (&*name.sym, args) {
      ("Array", [element]) => {
        let element = self.replay_type(names, scope, element, replay)?;
        Some(replay.array(element, false))
      }
      ("Iterable", [ty]) => {
        let ty = self.replay_type(names, scope, ty, replay)?;
        Some(replay.add(Node::Iterable(ty)))
      }
      ("NoInfer", [ty]) => {
        let ty = self.replay_type(names, scope, ty, replay)?;
        match replay.nodes[ty] {
          Node::NoInfer(_) => Some(ty),
          _ => Some(replay.no_infer(ty)),
        }
      }
      ("Partial" | "Readonly" | "Required", [object]) => {
        let object = self.replay_type(names, scope, object, replay)?;
        replay.map_object(object, MappedKeys::All, modifiers)
      }
      ("Promise", [ty]) => {
        let ty = self.replay_type(names, scope, ty, replay)?;
        Some(replay.add(Node::Promise(ty)))
      }
      ("Pick", [object, keys]) => {
        let object = self.replay_type(names, scope, object, replay)?;
        let keys = self.replay_type(names, scope, keys, replay)?;
        let is_known = match replay.nodes[keys] {
          Node::Keys(object) => replay.nodes[object] == Node::Parameter(0),
          ref keys => *keys == Node::Parameter(1),
        };
        if !is_known {
          return None;
        }
        replay.map_object(object, MappedKeys::Given(keys), modifiers)
      }
      ("ReadonlyArray", [element]) => {
        let element = self.replay_type(names, scope, element, replay)?;
        Some(replay.array(element, true))
      }
      _ => None,
    }
  }

  /// `{ readonly [K in keyof T]?: T[K] }`
  fn replay_mapped_type(
    &mut self,
    names: &[Id],
    scope: usize,
    mapped: &'a TsMappedType,
    replay: &mut Replay,
  ) -> Option<NodeId> {
    let object = key_operand(mapped.type_param.constraint.as_deref()?)?;
    let TsType::TsIndexedAccessType(value) = without_parens(mapped.type_ann.as_deref()?) else {
      return None;
    };
    let is_name = |ty: &TsType, id: &Id| match without_parens(ty) {
      TsType::TsTypeRef(TsTypeRef {
        type_name: TsEntityName::Ident(name),
        type_params: None,
        ..
      }) => name.to_id() == *id,
      _ => false,
    };
    let TsType::TsTypeRef(TsTypeRef {
      type_name: TsEntityName::Ident(name),
      type_params: None,
      ..
    }) = without_parens(object)
    else {
      return None;
    };
    if mapped.name_type.is_some()
      || !is_name(&value.obj_type, &name.to_id())
      || !is_name(&value.index_type, &mapped.type_param.name.to_id())
    {
      return None;
    }
    let modifier = |modifier: Option<TruePlusMinus>| modifier.map(|modifier| modifier != TruePlusMinus::Minus);
    let object = self.replay_type(names, scope, object, replay)?;
    let modifiers = (modifier(mapped.optional), modifier(mapped.readonly));
    replay.map_object(object, MappedKeys::All, modifiers)
  }

  /// A type of the engine without any type parameter except for the ones of the call.
  fn replay_known_type(&mut self, names: &[Id], ty: &Type, replay: &mut Replay) -> Option<NodeId> {
    replay.spend_on_annotation()?;
    let plain = self.without_barrier(ty.clone());
    if plain != *ty {
      let inner = self.replay_known_type(names, &plain, replay)?;
      return Some(replay.no_infer(inner));
    }
    if ty.is_never() {
      return Some(replay.add(Node::Never));
    }
    match ty {
      Type::Any => Some(replay.add(Node::Any)),
      Type::BigInt | Type::Number | Type::String | Type::Symbol => replay.plain(ty.clone()),
      Type::Function(function) => {
        let signature = &self.inference.functions[*function];
        if !signature.params.is_empty() || signature.type_params.is_some() {
          return None;
        }
        let result = self.return_type(*function)?;
        let result = self.replay_known_type(names, &result, replay)?;
        let signature = replay.add(Node::Signature(result));
        replay.known_functions.entry(signature).or_insert_with(|| ty.clone());
        Some(signature)
      }
      Type::Literal(..) => replay.plain(ty.clone().fix()),
      Type::NonPrimitive => Some(replay.add(Node::NonPrimitive)),
      Type::Object(scope) => {
        if self.is_anonymous_empty_object(*scope) {
          return Some(replay.add(Node::Empty));
        }
        let shape = self.inference.shapes.get(scope)?;
        if !shape.is_list() {
          return None;
        }
        let (is_array, is_readonly) = (shape.kind == Kind::Array, shape.is_readonly);
        let mut elements = vec![];
        for element in self.list_elements(*scope)? {
          elements.push(TupleElement {
            is_optional: element.kind == ElementKind::Optional,
            is_rest: element.kind == ElementKind::Rest,
            ty: self.replay_known_type(names, &element.ty?, replay)?,
          });
        }
        if is_array {
          return Some(replay.array(elements.first()?.ty, is_readonly));
        }
        Some(replay.add(Node::Tuple {
          elements,
          is_literal: false,
          is_readonly,
        }))
      }
      Type::Parameter(name) => {
        let index = names.iter().position(|other| other == name)?;
        Some(replay.add(Node::Parameter(index)))
      }
      Type::Union(types) => {
        let types = types.iter().map(|ty| self.replay_known_type(names, ty, replay));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        replay.union(&types, Reduction::Literal)
      }
      Type::Unknown => Some(replay.add(Node::Unknown)),
      _ => None,
    }
  }

  /// Read the parts of an argument.
  fn replay_literal(
    &mut self,
    call: &ReplayCall<'a>,
    argument: usize,
    expr: &'a Expr,
    parent: Option<(usize, usize)>,
    is_regular: bool,
    replay: &mut Replay,
  ) -> Option<usize> {
    let block = call.block;
    let index = replay.literals.len();
    if index >= MAX_LITERALS {
      return None;
    }
    let unknown = replay.add(Node::Unknown);
    let (value, is_asserted) = without_const_assertion(expr);
    // The elements of a literal with an assertion are also a part of it.
    let is_regular = is_asserted || is_regular;
    replay.literals.push(ArgumentLiteral {
      argument,
      is_asserted,
      is_regular,
      is_variable: false,
      kind: LiteralKind::Value(unknown),
      parent,
    });
    let kind = match value {
      Expr::Cond(cond) => {
        let left = self.replay_literal(call, argument, &cond.cons, parent, is_regular, replay)?;
        let right = self.replay_literal(call, argument, &cond.alt, parent, is_regular, replay)?;
        LiteralKind::Alternatives(vec![left, right])
      }
      Expr::Array(array) => {
        let mut elements = vec![];
        for (position, element) in array.elems.iter().enumerate() {
          let ExprOrSpread { expr, spread } = element.as_ref()?;
          let is_spread = spread.is_some();
          let parent = Some((index, position));
          let literal = match without_const_assertion(expr) {
            (value, _) if is_spread && !value.is_array() => self.replay_list(call, argument, value, parent, replay)?,
            _ => self.replay_literal(call, argument, expr, parent, is_regular, replay)?,
          };
          elements.push(ArrayPart { is_spread, literal });
        }
        if elements.is_empty() {
          return None;
        }
        LiteralKind::Array(elements)
      }
      Expr::Object(object) => {
        let mut props = vec![];
        for (position, prop) in object.props.iter().enumerate() {
          let PropOrSpread::Prop(prop) = prop else { return None };
          let key = match &**prop {
            Prop::KeyValue(pair) => &pair.key,
            Prop::Method(method) => &method.key,
            _ => return None,
          };
          let Names::Known(name) = self.object_key(block, key) else {
            return None;
          };
          if props.iter().any(|(other, _)| *other == name) {
            return None;
          }
          let parent = Some((index, position));
          let value = match &**prop {
            Prop::KeyValue(pair) => self.replay_literal(call, argument, &pair.value, parent, is_regular, replay)?,
            Prop::Method(method) => {
              let literal = replay.literals.len();
              replay.literals.push(ArgumentLiteral {
                argument,
                is_asserted: false,
                is_regular: false,
                is_variable: false,
                kind: LiteralKind::Value(unknown),
                parent,
              });
              let body = FunctionBody::Function(&method.function);
              let function = self.replay_function(call, body, literal, false, replay)?;
              replay.functions[function].is_bivariant = true;
              replay.literals[literal].kind = LiteralKind::Function(function);
              literal
            }
            _ => return None,
          };
          props.push((name, value));
        }
        if props.is_empty() {
          return None;
        }
        LiteralKind::Object(props)
      }
      Expr::Arrow(_) | Expr::Call(_) | Expr::Fn(_) | Expr::OptChain(_) if is_asserted => return None,
      Expr::Arrow(arrow) => {
        LiteralKind::Function(self.replay_function(call, FunctionBody::Arrow(arrow), index, false, replay)?)
      }
      Expr::Call(_) | Expr::OptChain(_) => {
        let body = callee_of(value).and_then(called_function)?;
        let function = self.replay_function(call, body, index, true, replay)?;
        if let (Returned::Value(value), true) = (
          replay.functions[function].returned,
          replay.functions[function].is_regular,
        ) {
          replay.literals[index].is_regular = true;
          replay.regular.insert(value);
        }
        LiteralKind::Call(function)
      }
      Expr::Fn(function) if function.ident.is_none() => {
        let body = FunctionBody::Function(&function.function);
        LiteralKind::Function(self.replay_function(call, body, index, false, replay)?)
      }
      expr => {
        let (value, is_regular) = match self.replay_value(block, expr, replay) {
          Some(value) => (value, is_regular),
          None => {
            replay.literals[index].is_variable = !self.is_enum_member(block, expr.unwrap_parens());
            let (value, never_widens) = self.replay_variable(block, expr, replay)?;
            (value, never_widens || is_regular)
          }
        };
        replay.literals[index].is_regular = is_regular;
        if is_regular {
          replay.keep_literals(value)?;
        } else {
          replay.fresh.insert(value);
        }
        LiteralKind::Value(value)
      }
    };
    replay.literals[index].kind = kind;
    Some(index)
  }

  /// Read a list in a spread element that is no literal.
  fn replay_list(
    &mut self,
    call: &ReplayCall<'a>,
    argument: usize,
    expr: &'a Expr,
    parent: Option<(usize, usize)>,
    replay: &mut Replay,
  ) -> Option<usize> {
    let (ty, _) = self.replay_variable(call.block, expr, replay)?;
    if !replay.is_list(ty) || replay.literals.len() >= MAX_LITERALS {
      return None;
    }
    replay.keep_literals(ty)?;
    replay.literals.push(ArgumentLiteral {
      argument,
      is_asserted: false,
      is_regular: false,
      is_variable: true,
      kind: LiteralKind::Value(ty),
      parent,
    });
    Some(replay.literals.len() - 1)
  }

  /// Read the return expressions recorded for this function, excluding returns of nested functions.
  fn replay_function(
    &mut self,
    call: &ReplayCall<'a>,
    body: FunctionBody<'a>,
    literal: usize,
    is_called: bool,
    replay: &mut Replay,
  ) -> Option<usize> {
    if body.type_params().is_some() && !is_called || body.return_type().is_some() || body.receiver().is_some() {
      return None;
    }
    self.read_function(call.block, body);
    let flow = self.flow.functions.get(&body.address())?;
    let returns = if body.is_generator() {
      // A delegated yield, a next parameter or a separate return type needs the full generator inference.
      if !flow.returns.is_empty() {
        return None;
      }
      let mut values = vec![];
      for value in &flow.yields {
        if value.expr.delegate || value.destination.is_some() {
          return None;
        }
        values.push(value.expr.arg.as_deref()?);
      }
      if !self.is_reachable(flow.end) {
        return None;
      }
      values
    } else {
      let returns = flow.returns.clone();
      if flow.returns_nothing
        || !matches!(body, FunctionBody::Arrow(arrow) if arrow.body.is_expr()) && self.is_reachable(flow.end)
      {
        return None;
      }
      returns
    };
    if returns.is_empty() {
      return None;
    }
    for param in body.params() {
      replay.bound.extend(find_pat_ids::<_, Id>(param));
    }
    let mut params = vec![];
    let mut required = 0;
    let mut defaults = vec![];
    let mut has_rest = false;
    for param in body.params() {
      if is_called {
        // The parameters of such a function do not matter for its result.
        break;
      }
      let (ty, optional) = match param {
        Pat::Ident(id) => (self.type_of(call.block, &id.type_ann.as_ref()?.type_ann)?, id.optional),
        Pat::Assign(assign) => {
          let id = assign.left.as_ident()?;
          let ty = match &id.type_ann {
            Some(annotation) => self.type_of(call.block, &annotation.type_ann)?,
            None => {
              self.replay_value(call.block, &assign.right, replay)?;
              let ty = self.expression_type(call.block, &assign.right)?.widen();
              defaults.push((params.len(), ty.clone()));
              ty
            }
          };
          (ty, true)
        }
        Pat::Rest(rest) => {
          let ty = self.type_of(call.block, &rest.type_ann.as_ref()?.type_ann)?;
          let list = self.replay_known_type(&[], &ty, replay)?;
          let Node::Array { element, .. } = replay.nodes[list] else {
            return None;
          };
          params.push(element);
          has_rest = true;
          break;
        }
        _ => return None,
      };
      let mut ty = self.replay_known_type(&[], &ty, replay)?;
      if optional {
        let undefined = replay.undefined();
        ty = replay.union(&[ty, undefined], Reduction::Literal)?;
      }
      params.push(ty);
      if !optional {
        required = params.len();
      }
    }
    let address = body.address();
    let argument = replay.literals[literal].argument;
    let mut values = vec![];
    for mut value in returns {
      // An async return already unwraps a promise. Explicit await of a literal must still
      // give that literal the return context, including a callback's own signature.
      while let Expr::Await(awaited) = value.unwrap_parens() {
        value = &awaited.arg;
      }
      values.push(value);
    }
    let value = values[0];
    let (literal_value, is_asserted) = without_const_assertion(value);
    let known = match self.replay_value(call.block, literal_value, replay) {
      Some(value) => Some(value),
      // The type of a variable such as `const a = 1` widens like the literal itself.
      None => match self.replay_variable(call.block, literal_value, replay) {
        Some((value, false)) => Some(value),
        _ => None,
      },
    };
    let returned = match known {
      _ if values.len() > 1 => {
        let parent = Some((literal, 0));
        let parts = values
          .into_iter()
          .map(|value| self.replay_literal(call, argument, value, parent, false, replay));
        let parts = parts.collect::<Option<_>>()?;
        let index = replay.literals.len();
        replay.literals.push(ArgumentLiteral {
          argument,
          is_asserted: false,
          is_regular: false,
          is_variable: false,
          kind: LiteralKind::Alternatives(parts),
          parent,
        });
        Returned::Part(index)
      }
      Some(value) => Returned::Value(value),
      None => Returned::Part(self.replay_literal(call, argument, value, Some((literal, 0)), false, replay)?),
    };
    let known = self.inference.compared_functions.get(&address).cloned();
    if body.is_generator() && (known.is_some() || matches!(returned, Returned::Value(_))) {
      return None;
    }
    let result = match (known, returned) {
      (Some(_), _) if self.inference.unclear_functions.contains(&address) => return None,
      (Some(Some(place)), Returned::Value(value)) => {
        let place = if body.is_async() {
          promised_value(&place)?
        } else {
          place
        };
        let is_kept = matches!(&replay.nodes[value], Node::Plain(ty) if *ty == place.fix());
        Some(if is_kept { value } else { return None })
      }
      (Some(None), Returned::Value(value)) if is_asserted => Some(value),
      (Some(None), Returned::Value(value)) => Some(replay.placed_literal(value, None)?),
      // Something else has already looked at the place.
      (Some(_), Returned::Part(_)) => return None,
      (None, _) => None,
    };
    let result = match result {
      Some(value) if body.is_async() => Some(replay.add(Node::Promise(value))),
      result => result,
    };
    let mut function = ArgumentFunction::new(
      address,
      self.inference.add_function(call.block, body),
      literal,
      returned,
      result,
    );
    function.is_async = body.is_async();
    function.is_generator = body.is_generator();
    function.is_method = matches!(body, FunctionBody::Function(_));
    function.is_regular = is_asserted;
    function.params = params;
    function.defaults = defaults;
    function.has_rest = has_rest;
    function.required = required;
    replay.functions.push(function);
    Some(replay.functions.len() - 1)
  }

  /// The type of a variable or of a member of one, and whether its literal types never widen.
  fn replay_variable(&mut self, block: usize, expr: &'a Expr, replay: &mut Replay) -> Option<(NodeId, bool)> {
    let mut object = expr.unwrap_parens();
    let mut callee = None;
    if let Expr::Call(call) = object {
      object = call.callee.as_expr()?.unwrap_parens();
      callee = Some(object);
    }
    while let Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(_),
      ..
    }) = object
    {
      object = obj.unwrap_parens();
    }
    // The parameters of a function in the argument have no type here.
    if object.as_ident().is_none_or(|id| replay.bound.contains(&id.to_id())) {
      return None;
    }
    if let Some(callee) = callee {
      // The place of the call would tell the type parameters of a generic function.
      let callee = self.expression_type(block, callee)?;
      let functions = self.signatures_of(&callee, SignatureKind::Call)?;
      let is_generic = |function: &usize| self.inference.functions[*function].type_params.is_some();
      if functions.is_empty() || functions.iter().any(is_generic) {
        return None;
      }
    }
    let ty = self.expression_type(block, expr)?;
    let fixed = ty.clone().fix();
    if fixed == ty {
      return Some((self.replay_known_type(&[], &ty, replay)?, true));
    }
    // The type of `const a = 1` widens as the literal itself does.
    matches!(ty, Type::Literal(..)).then_some(())?;
    Some((replay.plain(fixed)?, false))
  }

  /// The type of a value that has the same one in each place, except that a literal can widen.
  fn replay_value(&mut self, block: usize, expr: &'a Expr, replay: &mut Replay) -> Option<NodeId> {
    let is_literal = match expr.unwrap_parens() {
      Expr::Lit(Lit::BigInt(_) | Lit::Bool(_) | Lit::Num(_) | Lit::Str(_)) => true,
      Expr::Tpl(template) => template.exprs.is_empty(),
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Minus,
        arg,
        ..
      }) => arg.is_lit(),
      _ => false,
    };
    if !is_literal {
      return None;
    }
    let ty = self.expression_type(block, expr)?.fix();
    if !matches!(ty, Type::Literal(..)) {
      return None;
    }
    replay.plain(ty)
  }

  /// The type of the engine for the result of a replay.
  fn replayed_type(&mut self, replay: &Replay, id: NodeId) -> Option<Type> {
    self.inference.spend()?;
    match &replay.nodes[id] {
      Node::Any => Some(Type::Any),
      Node::Array {
        element, is_readonly, ..
      } => {
        let element = self.replayed_type(replay, *element)?;
        let list = self.shape(Shape::array(Some(element)));
        self.with_mutability(list, !is_readonly)
      }
      Node::Empty | Node::Hollow(_) => Some(self.shape(Shape::object())),
      Node::Function(index) => Some(Type::Function(replay.functions[*index].signature)),
      Node::Never => Some(Type::never()),
      Node::NonPrimitive => Some(Type::NonPrimitive),
      Node::Object(index) => {
        let object = &replay.objects[*index];
        if object.is_partial {
          return None;
        }
        let mut shape = Shape::object();
        for (name, ty) in &object.props {
          let ty = self.replayed_type(replay, *ty)?;
          shape.names.insert(name.clone(), Field::Known(Some(ty)));
          if object.is_readonly {
            shape.readonly.insert(name.clone());
          }
        }
        Some(self.shape(shape))
      }
      Node::Plain(ty) => Some(ty.clone()),
      Node::Generator { yielded, is_async } => {
        let yielded = self.replayed_type(replay, *yielded)?;
        let name = if *is_async { "AsyncGenerator" } else { "Generator" };
        self.library_type(
          &name.into(),
          &[Some(yielded), Some(Type::fixed(Literal::Void)), Some(Type::Unknown)],
        )
      }
      Node::Promise(ty) => {
        let ty = self.replayed_type(replay, *ty)?;
        self.library_type(&"Promise".into(), &[Some(ty)])
      }
      Node::Signature(_) => replay.known_functions.get(&id).cloned(),
      Node::Tuple {
        elements, is_readonly, ..
      } => {
        let mut parts = vec![];
        for element in elements {
          let kind = match element {
            TupleElement { is_rest: true, .. } => ElementKind::Rest,
            TupleElement { is_optional: true, .. } => ElementKind::Optional,
            _ => ElementKind::Required,
          };
          let ty = self.replayed_type(replay, element.ty)?;
          parts.push(Part::Element(Element::new(kind, Some(ty))));
        }
        self.tuple(parts, *is_readonly)
      }
      Node::Union(types) => {
        let types = types.iter().map(|ty| self.replayed_type(replay, *ty));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        Type::union(types.into_iter().map(Some))
      }
      Node::Unknown => Some(Type::Unknown),
      _ => None,
    }
  }
}

/// The value in an assertion such as `[1] as const`, and whether there is one.
pub(in crate::inference) fn without_const_assertion(expr: &Expr) -> (&Expr, bool) {
  let mut is_asserted = false;
  let mut value = expr.unwrap_parens();
  while let Expr::TsConstAssertion(assertion) = value {
    is_asserted = true;
    value = assertion.expr.unwrap_parens();
  }
  (value, is_asserted)
}

/// The type in a promise.
fn promised_value(ty: &Type) -> Option<Type> {
  match ty {
    Type::Library(library) if library.name == "Promise" => library.args.first()?.clone(),
    _ => None,
  }
}

/// The callee of a call, also of an optional one.
fn callee_of(expr: &Expr) -> Option<&Expr> {
  match expr {
    Expr::Call(call) => call.callee.as_expr().map(|callee| &**callee),
    Expr::OptChain(chain) => chain.base.as_call().map(|call| &*call.callee),
    _ => None,
  }
}

impl Replay {
  /// The type argument of the first type parameter for the arguments with these literals. The places have it afterwards.
  fn resolve_call(&mut self, roots: &[usize], has_default: bool) -> Option<NodeId> {
    for root in roots {
      let argument = self.literals[*root].argument;
      self.step = Step::Create(argument);
      let source = self.create(*root)?;
      self.step = Step::Compare;
      self.match_argument(source, self.places[argument])?;
    }
    let ty = self.type_argument(0)?;
    if self.inferred[0].candidates.is_empty() && has_default {
      return None;
    }
    // Now TypeScript checks the arguments with the type arguments.
    let keys = self.add(Node::Keys(ty));
    for argument in 0..self.places.len() {
      self.places[argument] = self.instantiate(self.places[argument], &[ty, keys])?;
    }
    let inferred = std::mem::take(&mut self.inferred);
    for root in roots {
      let argument = self.literals[*root].argument;
      self.step = Step::Create(argument);
      let source = self.create(*root)?;
      self.step = Step::Compare;
      if !self.is_related(source, self.places[argument], Relation::Assignable)? {
        // The program is not valid.
        return None;
      }
    }
    self.inferred = inferred;
    Some(ty)
  }

  fn map_object(
    &mut self,
    object: NodeId,
    keys: MappedKeys,
    (optional, readonly): (Option<bool>, Option<bool>),
  ) -> Option<NodeId> {
    let mapped = MappedNode {
      keys,
      object,
      optional,
      readonly,
    };
    match self.nodes[object] {
      Node::NoInfer(inner) if self.is_list(inner) => self.picked(mapped, inner),
      // A mapped type for a list is a list.
      Node::Array { .. } | Node::Tuple { .. } if keys == MappedKeys::All => self.mapped(mapped, &[]),
      Node::Picked { .. } => self.picked(mapped, object),
      Node::Mapped(_) | Node::Parameter(_) => Some(self.add(Node::Mapped(mapped))),
      Node::NoInfer(inner) if matches!(self.nodes[inner], Node::Mapped(_) | Node::Parameter(_)) => {
        Some(self.add(Node::Mapped(mapped)))
      }
      _ => None,
    }
  }
}
