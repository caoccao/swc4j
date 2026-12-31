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

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;

use super::literals::{ArgumentFunction, ArgumentLiteral, ArrayPart, DefaultPlace, LiteralKind, Returned};
use super::matching::Inferred;
use super::nodes::{
  MappedKeys, MappedNode, Node, NodeId, ObjectNode, Reduction, Replay, ReplayParameter, Step, TupleElement,
};
use super::relations::{Relation, tuple_ends};
use crate::inference::annotations::{key_operand, without_parens};
use crate::inference::calls::called_function;
use crate::inference::contexts::ResultContext;
use crate::inference::declarations::{Field, FunctionBody, Kind, Names, Shape, Value, pattern_annotation};
use crate::inference::flow::address;
use crate::inference::lists::{Element, ElementKind, Part};
use crate::inference::signatures::SignatureKind;
use crate::inference::types::{Literal, Type};
use crate::symbols::Symbols;

/// How many parts the arguments of a replay can have.
const MAX_LITERALS: usize = 100;

/// How the containing expression uses a literal.
#[derive(Clone, Copy, PartialEq)]
enum LiteralContext {
  Value,
  Asserted,
  Awaited,
}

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
        roots.push(self.replay_literal(call, argument, expr, None, LiteralContext::Value, &mut replay)?);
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
      // Keep both the defaulted signature and the flow type at the read.
      let (Returned::Value(value), true) = (function.returned, function.defaults.is_empty()) else {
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
      (
        "Iterable"
        | "AsyncIterable"
        | "Generator"
        | "AsyncGenerator"
        | "Iterator"
        | "AsyncIterator"
        | "IterableIterator"
        | "AsyncIterableIterator",
        [ty, rest @ ..],
      ) if rest.len() <= 2 => {
        let element = self.replay_type(names, scope, ty, replay)?;
        let mut slots = [None; 2];
        for (slot, annotation) in slots.iter_mut().zip(rest) {
          let ty = self.replay_type(names, scope, annotation, replay)?;
          if replay.is_generic(ty) {
            return None;
          }
          *slot = Some(ty);
        }
        Some(replay.add(Node::Iterable {
          element,
          is_async: name.sym.starts_with("Async"),
          needs_next: !name.sym.ends_with("Iterable"),
          slots,
        }))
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
      Type::Library(library) if library.name == "Promise" => {
        let value = self.replay_known_type(names, library.args.first()?.as_ref()?, replay)?;
        Some(replay.add(Node::Promise(value)))
      }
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

  /// Only copy plain data fields whose types have already widened.
  fn replay_payload(&mut self, input: &Type, replay: &mut Replay) -> Option<NodeId> {
    let Type::Object(scope) = input else {
      return self.replay_known_type(&[], input, replay);
    };
    let shape = self.inference.shapes.get(scope)?;
    if !shape.is_literal || shape.is_list() || shape.names.is_empty() {
      return self.replay_known_type(&[], input, replay);
    }
    if shape.is_open
      || shape.has_spread
      || !shape.optionals.is_empty()
      || !shape.readonly.is_empty()
      || !shape.computed.is_empty()
      || shape.names.len() > MAX_LITERALS
    {
      return None;
    }
    let mut props = vec![];
    for (name, field) in shape.names.clone() {
      let Field::Known(Some(ty)) = field else { return None };
      props.push((name, self.replay_known_type(&[], &ty, replay)?));
    }
    Some(replay.object(props, false, false))
  }

  /// Read the parts of an argument.
  fn replay_literal(
    &mut self,
    call: &ReplayCall<'a>,
    argument: usize,
    expr: &'a Expr,
    parent: Option<(usize, usize)>,
    context: LiteralContext,
    replay: &mut Replay,
  ) -> Option<usize> {
    let block = call.block;
    let index = replay.literals.len();
    if index >= MAX_LITERALS {
      return None;
    }
    let unknown = replay.add(Node::Unknown);
    let (expr, explicit_await) = result_expression(expr)?;
    let (value, is_asserted) = without_const_assertion(expr);
    let is_regular = is_asserted || context == LiteralContext::Asserted;
    let awaited = context == LiteralContext::Awaited || explicit_await;
    let callback = awaited.then(|| self.resolved_callback(block, value)).flatten();
    let value = callback.unwrap_or(value).unwrap_parens();
    // Only the assertion extends into the members. An await applies to the whole value.
    let member = if is_regular {
      LiteralContext::Asserted
    } else {
      LiteralContext::Value
    };
    replay.literals.push(ArgumentLiteral {
      is_asserted,
      explicit_await,
      in_promise: callback.is_some(),
      is_regular,
      ..ArgumentLiteral::new(argument, parent, LiteralKind::Value(unknown))
    });
    let kind = match value {
      Expr::TsNonNull(assertion) => {
        let context = if awaited { LiteralContext::Awaited } else { member };
        let part = self.replay_literal(call, argument, &assertion.expr, Some((index, 0)), context, replay)?;
        LiteralKind::NonNull(part)
      }
      Expr::Cond(cond) => {
        let parent = Some((index, 0));
        let arm = if awaited {
          LiteralContext::Awaited
        } else {
          LiteralContext::Value
        };
        let left = self.replay_literal(call, argument, &cond.cons, parent, arm, replay)?;
        let right = self.replay_literal(call, argument, &cond.alt, parent, arm, replay)?;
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
            _ => self.replay_literal(call, argument, expr, parent, member, replay)?,
          };
          elements.push(ArrayPart { is_spread, literal });
        }
        LiteralKind::Array(elements)
      }
      Expr::Object(object) => {
        let mut props = vec![];
        // Leave nonliteral spreads and duplicate keys to ordinary inference.
        let mut properties = vec![];
        for prop in &object.props {
          match prop {
            PropOrSpread::Spread(spread) => {
              let source = spread.expr.unwrap_parens().as_object()?;
              if properties.len() + source.props.len() > MAX_LITERALS {
                return None;
              }
              properties.extend(&source.props);
            }
            _ => properties.push(prop),
          }
        }
        for (position, prop) in properties.into_iter().enumerate() {
          if replay.literals.len() >= MAX_LITERALS {
            return None;
          }
          let PropOrSpread::Prop(prop) = prop else { return None };
          let Names::Known(name) = (match &**prop {
            Prop::KeyValue(pair) => self.object_key(block, &pair.key),
            Prop::Method(method) => self.object_key(block, &method.key),
            Prop::Shorthand(id) => Names::Known(id.sym.clone()),
            _ => return None,
          }) else {
            return None;
          };
          if props.iter().any(|(other, _)| *other == name) {
            return None;
          }
          let parent = Some((index, position));
          let value = match &**prop {
            Prop::Shorthand(id) => {
              let (ty, is_regular) = self.replay_local(id, replay)?;
              let literal = replay.literals.len();
              replay.literals.push(ArgumentLiteral {
                is_regular,
                is_variable: true,
                ..ArgumentLiteral::new(argument, parent, LiteralKind::Value(ty))
              });
              literal
            }
            Prop::KeyValue(pair) => self.replay_literal(call, argument, &pair.value, parent, member, replay)?,
            Prop::Method(method) => {
              let literal = replay.literals.len();
              replay
                .literals
                .push(ArgumentLiteral::new(argument, parent, LiteralKind::Value(unknown)));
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
        if props.is_empty() && !replay.inside_default(index) {
          return None;
        }
        LiteralKind::Object(props)
      }
      Expr::TsAs(TsAsExpr { type_ann, .. }) | Expr::TsTypeAssertion(TsTypeAssertion { type_ann, .. }) => {
        let ty = self.type_of(block, type_ann)?;
        let ty = self
          .replay_known_type(&[], &ty, replay)
          .or_else(|| self.replay_type(&[], block, type_ann, replay))?;
        replay.literals[index].is_regular = true;
        replay.keep_literals(ty)?;
        LiteralKind::Value(ty)
      }
      Expr::Arrow(_) | Expr::Call(_) | Expr::Fn(_) | Expr::OptChain(_) if is_asserted => return None,
      Expr::Arrow(arrow) => {
        LiteralKind::Function(self.replay_function(call, FunctionBody::Arrow(arrow), index, false, replay)?)
      }
      Expr::Call(_) if awaited && callee_of(value).and_then(called_function).is_none() => {
        // A promise that already has a type supplies its own list shape to a conditional arm.
        let ty = self.expression_type(block, value)?;
        let input = promised_value(&ty)?;
        let payload = self.replay_payload(&input, replay)?;
        replay.literals[index].is_regular = true;
        replay.keep_literals(payload)?;
        LiteralKind::Value(replay.add(Node::Promise(payload)))
      }
      Expr::Call(_) if callee_of(value).and_then(called_function).is_none() => {
        let (ty, _) = self.replay_variable(block, value, replay)?;
        if replay.nodes[ty] != Node::Never {
          return None;
        }
        LiteralKind::Value(ty)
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
      is_variable: true,
      ..ArgumentLiteral::new(argument, parent, LiteralKind::Value(ty))
    });
    Some(replay.literals.len() - 1)
  }

  /// Contextualize each member before its literal widens. A nested array can have its own tuple and mutability context.
  fn pattern_context(&mut self, literal: usize, expected: &Type, replay: &mut Replay) -> Option<()> {
    replay.spend()?;
    if let LiteralKind::Alternatives(parts) = &replay.literals[literal].kind {
      for part in parts.clone() {
        self.pattern_context(part, expected, replay)?;
      }
      return Some(());
    }
    if let LiteralKind::Value(ty) = replay.literals[literal].kind
      && let Node::Plain(value) = &replay.nodes[ty]
      && (expected.is_unit() || expected == &Type::boolean())
      && self.is_literal_of(value, expected)
    {
      replay.literals[literal].is_regular = true;
      replay.keep_literals(ty)?;
    }
    let Type::Object(scope) = expected else { return Some(()) };
    let members: Vec<_> = match &replay.literals[literal].kind {
      LiteralKind::Array(elements) => elements
        .iter()
        .take_while(|part| !part.is_spread)
        .enumerate()
        .map(|(index, part)| (index.to_string().into(), part.literal))
        .collect(),
      LiteralKind::Object(props) => props.clone(),
      _ => return Some(()),
    };
    replay.literals[literal].mutable_list = self.has_mutable_list(expected);
    replay.literals[literal].tuple_context = self.is_tuple_like(expected);
    for (key, part) in members {
      if let Some(expected) = self.property(*scope, &key) {
        self.pattern_context(part, &expected.without(Type::is_undefined), replay)?;
      }
    }
    Some(())
  }

  fn replay_default(
    &mut self,
    call: &ReplayCall<'a>,
    argument: usize,
    expr: &'a Expr,
    pattern: Option<&'a Pat>,
    owner: DefaultPlace,
    replay: &mut Replay,
  ) -> Option<NodeId> {
    if matches!(pattern, Some(Pat::Array(array)) if array.elems.len() > MAX_LITERALS) {
      return None;
    }
    let index = replay.literals.len();
    let kind = LiteralKind::Default { input: None, owner };
    replay.literals.push(ArgumentLiteral::new(argument, None, kind));
    let literal = self.replay_literal(call, argument, expr, Some((index, 0)), LiteralContext::Value, replay)?;
    if let Some(pat @ (Pat::Array(_) | Pat::Object(_))) = pattern
      && let Some(expected) = self.pattern_type(call.block, pat, false)
    {
      self.pattern_context(literal, &expected, replay)?;
    }
    let ty = replay.create_part(literal)?;
    let input = replay.widen(ty)?;
    replay.literals[index].kind = LiteralKind::Default {
      input: Some(input),
      owner,
    };
    Some(input)
  }

  /// Keep the caller's type separate from the initialized value. A rest projection has no contextual member for its fallback.
  fn binding_default(
    &mut self,
    call: &ReplayCall<'a>,
    owner: usize,
    (pattern, default): (Option<&'a Pat>, &'a Expr),
    given: Option<NodeId>,
    place: DefaultPlace,
    replay: &mut Replay,
  ) -> Option<(NodeId, NodeId)> {
    let argument = replay.literals[owner].argument;
    // A matching fixed literal absorbs a fresh fallback before widening. A different fresh value widens independently.
    let place = if let Some(input) = given {
      if let Some(value) = self.replay_value(call.block, default, replay) {
        if replay.members(input).contains(&value) && !replay.is_undefined(value) {
          return Some((input, replay.without_undefined(input)?));
        }
        DefaultPlace::Uncontextualized
      } else if place == DefaultPlace::Uncontextualized
        || place == DefaultPlace::Element && matches!(pattern, Some(Pat::Array(_) | Pat::Object(_)))
      {
        // A nested tuple element infers its fallback in the context of its own pattern.
        DefaultPlace::Uncontextualized
      } else {
        DefaultPlace::Supplied(input)
      }
    } else {
      place
    };
    let mut fallback = self.replay_default(call, argument, default, pattern, place, replay)?;
    if let Some(input) = given {
      let defined = replay.without_undefined(input)?;
      let binding = replay.union(&[defined, fallback], Reduction::Subtype)?;
      Some((input, binding))
    } else {
      if let Some(pattern) = pattern {
        fallback = self.nested(|s| s.project_pattern(call, owner, pattern, fallback, Some(place), replay))?;
      }
      let undefined = replay.undefined();
      let input = replay.union(&[fallback, undefined], Reduction::Literal)?;
      Some((input, fallback))
    }
  }

  fn replay_pattern(
    &mut self,
    call: &ReplayCall<'a>,
    owner: usize,
    assign: &'a AssignPat,
    replay: &mut Replay,
  ) -> Option<NodeId> {
    let argument = replay.literals[owner].argument;
    let place = DefaultPlace::Parameter(owner);
    let input = self.replay_default(call, argument, &assign.right, Some(&assign.left), place, replay)?;
    self.project_pattern(call, owner, &assign.left, input, Some(place), replay)
  }

  /// Project nested bindings and rest slices independently. A supplied inner member retains its declared shape.
  fn project_pattern(
    &mut self,
    call: &ReplayCall<'a>,
    owner: usize,
    pattern: &'a Pat,
    input: NodeId,
    initializer: Option<DefaultPlace>,
    replay: &mut Replay,
  ) -> Option<NodeId> {
    replay.spend()?;
    match pattern {
      Pat::Ident(id) => {
        replay.locals.insert(id.to_id(), input);
      }
      Pat::Array(pat) => {
        if pat.elems.len() > MAX_LITERALS {
          return None;
        }
        let mut tuple = match replay.nodes[input].clone() {
          Node::Tuple {
            elements, is_readonly, ..
          } if initializer.is_some() && !elements.iter().any(|e| e.is_rest) => Some((elements, is_readonly)),
          _ => None,
        };
        for (i, part) in pat.elems.iter().enumerate() {
          let mut missing = None;
          if let Some(part) = part {
            if let Pat::Rest(rest) = part {
              let tail = replay.rest_slice(input, i)?;
              self.nested(|s| s.project_pattern(call, owner, &rest.arg, tail, None, replay))?;
              break;
            }
            let given = replay.pattern_element(input, i)?;
            let (binding, value) = match part {
              Pat::Assign(a) => {
                // Only a single parameter tuple can acquire a missing optional position from this default.
                let place = match initializer {
                  Some(DefaultPlace::Parameter(_) | DefaultPlace::Property(_))
                    if given.is_some() || tuple.is_some() =>
                  {
                    DefaultPlace::Element
                  }
                  Some(DefaultPlace::Supplied(_)) if given.is_some() => DefaultPlace::Element,
                  _ => DefaultPlace::Uncontextualized,
                };
                let (ty, value) = self.binding_default(call, owner, (Some(&a.left), &a.right), given, place, replay)?;
                missing = Some(ty);
                (&*a.left, value)
              }
              _ => (part, given?),
            };
            if given.is_some() {
              self.nested(|s| s.project_pattern(call, owner, binding, value, None, replay))?;
            }
          }
          if let Some((elements, _)) = &mut tuple
            && i >= elements.len()
          {
            elements.push(TupleElement {
              ty: missing.unwrap_or_else(|| replay.add(Node::Any)),
              is_optional: true,
              is_rest: false,
            });
          }
        }
        if let Some((elements, is_readonly)) = tuple {
          return Some(replay.add(Node::Tuple {
            elements,
            is_literal: false,
            is_readonly,
          }));
        }
      }
      Pat::Object(pat) => return self.project_object(call, owner, pat, input, initializer, replay),
      _ => {}
    }
    Some(input)
  }

  /// Combine supplied properties before applying a default. Each alternative keeps its own caller-facing shape.
  fn project_object(
    &mut self,
    call: &ReplayCall<'a>,
    owner: usize,
    pat: &'a ObjectPat,
    input: NodeId,
    initializer: Option<DefaultPlace>,
    replay: &mut Replay,
  ) -> Option<NodeId> {
    if pat.props.len() > MAX_LITERALS {
      return None;
    }
    let members = replay.members(input);
    let mut objects = vec![];
    for &ty in &members {
      let Node::Object(index) = replay.nodes[ty] else {
        return None;
      };
      objects.push(replay.objects[index].clone());
    }
    let mut props = vec![];
    let mut last = HashMap::new();
    for prop in &pat.props {
      let (key, binding, default) = match prop {
        ObjectPatProp::Assign(a) => (a.key.sym.clone(), None, a.value.as_deref()),
        ObjectPatProp::KeyValue(pair) => {
          let Names::Known(key) = self.object_key(call.block, &pair.key) else {
            return None;
          };
          match &*pair.value {
            Pat::Assign(a) => (key, Some(&*a.left), Some(&*a.right)),
            pat => (key, Some(pat), None),
          }
        }
        ObjectPatProp::Rest(_) => continue,
      };
      last.insert(key.clone(), props.len());
      props.push((key, prop, binding, default));
    }
    let place = match initializer {
      Some(DefaultPlace::Parameter(_) | DefaultPlace::Supplied(_)) => DefaultPlace::Property(owner),
      _ => DefaultPlace::Uncontextualized,
    };
    let mut inputs = HashMap::new();
    for (index, (key, prop, binding, default)) in props.iter().cloned().enumerate() {
      replay.spend()?;
      let final_index = last[&key];
      // The final declaration of a missing key supplies the input for every binding of that key.
      let (source, projected) = match inputs.entry(key.clone()) {
        Entry::Occupied(entry) => *entry.get(),
        Entry::Vacant(entry) => {
          let (_, _, pattern, default) = props[final_index];
          let input = match replay.pattern_property(&mut objects, &key, default.is_some())? {
            Some(ty) => (ty, None),
            None => {
              let Some(default) = default else { continue };
              let (ty, value) = self.binding_default(call, owner, (pattern, default), None, place, replay)?;
              for object in &mut objects {
                object.props.push((key.clone(), ty));
              }
              (ty, Some(value))
            }
          };
          *entry.insert(input)
        }
      };
      // A missing member was already projected while inferring its input. Earlier bindings still have their own defaults.
      let projected = projected.filter(|_| index == final_index);
      let value = match (projected, default) {
        (Some(value), _) => value,
        (_, Some(default)) => {
          self
            .binding_default(call, owner, (binding, default), Some(source), place, replay)?
            .1
        }
        _ => source,
      };
      if let ObjectPatProp::Assign(a) = prop {
        replay.locals.insert(a.key.to_id(), value);
      } else if let Some(binding) = binding
        && projected.is_none()
      {
        let context = (place != DefaultPlace::Uncontextualized).then_some(DefaultPlace::Supplied(source));
        self.nested(|s| s.project_pattern(call, owner, binding, value, context, replay))?;
      }
    }
    if initializer.is_none() {
      return Some(input);
    }
    let mut types = vec![];
    for object in objects {
      let index = replay.objects.len();
      replay.objects.push(object);
      types.push(replay.add(Node::Object(index)));
    }
    replay.union(&types, Reduction::Literal)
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
    let mut delegated = vec![];
    let mut bare_yield = false;
    let returns = if body.is_generator() {
      let mut values = vec![];
      for value in &flow.yields {
        // Leave typed next arguments and delegates with their own iteration protocol to full inference.
        if value.destination.is_some() {
          return None;
        }
        let Some(arg) = value.expr.arg.as_deref() else {
          bare_yield = true;
          continue;
        };
        if value.expr.delegate {
          let value = arg.unwrap_parens();
          if !without_const_assertion(value).0.is_array()
            && !callee_of(value)
              .and_then(called_function)
              .is_some_and(|inner| inner.is_generator() && (!inner.is_async() || body.is_async()))
          {
            return None;
          }
          delegated.push((value, values.len()));
        }
        values.push(arg);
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
    if returns.is_empty() && !body.is_generator() {
      return None;
    }
    for param in body.params() {
      replay.bound.extend(find_pat_ids::<_, Id>(param));
    }
    let argument = replay.literals[literal].argument;
    let mut params = vec![];
    let mut required = 0;
    let mut defaults = vec![];
    let mut has_rest = false;
    for param in body.params() {
      if is_called {
        // The parameters of such a function do not matter for its result.
        break;
      }
      let (mut ty, optional) = match param {
        Pat::Ident(id) => {
          let ty = self.type_of(call.block, &id.type_ann.as_ref()?.type_ann)?;
          (self.replay_known_type(&[], &ty, replay)?, id.optional)
        }
        Pat::Assign(assign) => {
          let ty = match pattern_annotation(&assign.left) {
            Some(annotation) => {
              let ty = self.type_of(call.block, annotation)?;
              self.replay_known_type(&[], &ty, replay)?
            }
            None => {
              let ty = self.replay_pattern(call, literal, assign, replay)?;
              let input = self.replayed_type(replay, ty)?;
              defaults.push((params.len(), input.clone()));
              if find_pat_ids::<_, Id>(&assign.left)
                .iter()
                .any(|id| !replay.locals.contains_key(id))
              {
                for (id, binding) in self.parameter_bindings(call.block, &assign.left, Some(input)) {
                  if let Some(binding) = binding.and_then(|ty| self.replay_known_type(&[], &ty, replay)) {
                    replay.locals.entry(id).or_insert(binding);
                  }
                }
              }
              ty
            }
          };
          (ty, true)
        }
        Pat::Rest(rest) => {
          let ty = self.type_of(call.block, &rest.type_ann.as_ref()?.type_ann)?;
          let list = self.replay_known_type(&[], &ty, replay)?;
          match &replay.nodes[list] {
            Node::Array { element, .. } => {
              params.push(*element);
              has_rest = true;
            }
            Node::Tuple { elements, .. } => {
              for element in elements.clone() {
                if has_rest {
                  return None;
                }
                has_rest = element.is_rest;
                let mut ty = element.ty;
                if element.is_optional {
                  let undefined = replay.undefined();
                  ty = replay.union(&[ty, undefined], Reduction::Literal)?;
                } else if !has_rest {
                  required = params.len() + 1;
                }
                params.push(ty);
              }
            }
            _ => return None,
          }
          break;
        }
        _ => return None,
      };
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
    let context = if body.is_async() {
      LiteralContext::Awaited
    } else {
      LiteralContext::Value
    };
    let mut delegates = vec![];
    let (returned, is_asserted) = if returns.len() > 1 || body.is_generator() {
      let parent = Some((literal, 0));
      let parts = returns
        .into_iter()
        .map(|value| self.replay_literal(call, argument, value, parent, context, replay));
      let mut parts = parts.collect::<Option<Vec<_>>>()?;
      if bare_yield {
        parts.push(replay.undefined_part(argument, parent));
      }
      for (expr, index) in delegated {
        let part = parts[index];
        replay.literals[part].is_delegate = true;
        delegates.push((expr, part));
      }
      // An empty yield collection contributes never, independently of any return.
      (Returned::Part(replay.alternatives(argument, parent, parts)), false)
    } else {
      let value = returns[0];
      let (literal_value, is_asserted) = without_const_assertion(result_expression(value)?.0);
      let known = self.replay_value(call.block, literal_value, replay).or_else(|| {
        // The type of a variable such as `const a = 1` widens like the literal itself.
        self
          .replay_variable(call.block, literal_value, replay)
          .and_then(|(ty, fixed)| (!fixed).then_some(ty))
      });
      let returned = match known {
        Some(value) => Returned::Value(value),
        None => Returned::Part(self.replay_literal(call, argument, value, Some((literal, 0)), context, replay)?),
      };
      (returned, is_asserted)
    };
    let known = self.inference.compared_functions.get(&address).cloned();
    if body.is_generator() && known.is_some() {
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
    if body.is_generator() {
      let flow = self.flow.functions.get(&address)?;
      function.completion = Some(if flow.returns.is_empty() {
        let ty = self.returned_value(call.block, body, ResultContext::None, is_called)?;
        Returned::Value(self.replay_known_type(&[], &ty, replay)?)
      } else {
        let (returns, end, bare) = (flow.returns.clone(), flow.end, flow.returns_nothing);
        let parent = Some((literal, 1));
        let mut parts = vec![];
        for expr in returns {
          if let Expr::Yield(yielded) = expr.unwrap_parens()
            && yielded.delegate
          {
            // The same iteration supplies its elements and the value of yield*.
            let operand = yielded.arg.as_ref()?.unwrap_parens();
            let (_, delegate) = delegates.iter().find(|(expr, _)| std::ptr::eq(*expr, operand))?;
            parts.push(replay.literals.len());
            replay.literals.push(ArgumentLiteral::new(
              argument,
              parent,
              LiteralKind::Completion(*delegate),
            ));
          } else {
            parts.push(self.replay_literal(call, argument, expr, parent, context, replay)?);
          }
        }
        if bare || self.is_reachable(end) {
          parts.push(replay.undefined_part(argument, parent));
        }
        Returned::Part(replay.alternatives(argument, parent, parts))
      });
    }
    function.is_method = matches!(body, FunctionBody::Function(_));
    function.is_regular = matches!(returned, Returned::Value(_)) && is_asserted;
    function.params = params;
    function.defaults = defaults;
    function.has_rest = has_rest;
    function.required = required;
    replay.functions.push(function);
    Some(replay.functions.len() - 1)
  }

  /// Follow unchanged copies back to the parameter, then narrow each read in evaluation order.
  fn replay_local(&mut self, id: &Ident, replay: &mut Replay) -> Option<(NodeId, bool)> {
    let mut read = id;
    let mut copies = vec![];
    let mut seen = HashSet::new();
    let mut ty = loop {
      replay.spend()?;
      let name = read.to_id();
      let assigned = self.inference.last_assignments.contains_key(&name);
      if let Some(&ty) = replay.locals.get(&name) {
        if assigned && !copies.is_empty() {
          return None;
        }
        break ty;
      }
      if assigned || !seen.insert(name.clone()) {
        return None;
      }
      let variable = self.variable_of(&name)?;
      if !variable.pat.is_ident() || pattern_annotation(variable.pat).is_some() {
        return None;
      }
      let Value::Expr(init) = variable.value else { return None };
      let mut source = init.unwrap_parens();
      let asserted = source.is_ts_non_null();
      while let Expr::TsNonNull(assertion) = source {
        source = assertion.expr.unwrap_parens();
      }
      copies.push((read, asserted));
      read = source.as_ident()?;
    };
    let mut fixed = true;
    let mut is_copy = false;
    loop {
      let declared = self.replayed_type(replay, ty)?;
      let narrowed = self.narrowed_binding(
        &(read.to_id(), vec![]),
        Some(declared.clone()),
        address(read),
        Some(read),
        is_copy,
      )?;
      if narrowed != declared {
        fixed = narrowed.clone().fix() == narrowed;
        ty = self.replay_known_type(&[], &narrowed, replay)?;
      }
      let Some((next, asserted)) = copies.pop() else {
        return Some((ty, fixed));
      };
      if asserted {
        ty = replay.non_null(ty)?;
      }
      read = next;
      is_copy = true;
    }
  }

  /// The type of a variable or of a member of one, and whether its literal types never widen.
  fn replay_variable(&mut self, block: usize, expr: &'a Expr, replay: &mut Replay) -> Option<(NodeId, bool)> {
    if let Expr::Ident(id) = expr.unwrap_parens()
      && let Some(local) = self.replay_local(id, replay)
    {
      return Some(local);
    }
    if let Expr::TsNonNull(assertion) = expr.unwrap_parens()
      && let Some(id) = assertion.expr.unwrap_parens().as_ident()
      && let Some((local, fixed)) = self.replay_local(id, replay)
    {
      return Some((replay.non_null(local)?, fixed));
    }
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
      Expr::Lit(Lit::Null(_)) => return replay.plain(Type::fixed(Literal::Null)),
      Expr::Unary(UnaryExpr { op: UnaryOp::Void, .. }) => return Some(replay.undefined()),
      Expr::TsNonNull(e) if matches!(e.expr.unwrap_parens(), Expr::Lit(Lit::Null(_)) | Expr::Ident(_)) => {
        if let Expr::Ident(id) = e.expr.unwrap_parens()
          && replay.bound.contains(&id.to_id())
        {
          return None;
        }
        let ty = self.expression_type(block, expr)?;
        return ty.is_never().then(|| replay.add(Node::Never));
      }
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
        shape.optionals.extend(object.optionals.iter().cloned());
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
      Node::Generator {
        yielded,
        returned,
        is_async,
      } => {
        let yielded = self.replayed_type(replay, *yielded)?;
        let returned = self.replayed_type(replay, *returned)?;
        let name = if *is_async { "AsyncGenerator" } else { "Generator" };
        self.library_type(&name.into(), &[Some(yielded), Some(returned), Some(Type::Unknown)])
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

/// Flow analysis already recorded effects of earlier operands. Only the last one supplies the value.
fn result_expression(mut expr: &Expr) -> Option<(&Expr, bool)> {
  let mut explicit_await = false;
  loop {
    expr = match expr.unwrap_parens() {
      Expr::Seq(seq) => seq.exprs.last()?,
      Expr::Await(awaited) => {
        explicit_await = true;
        &awaited.arg
      }
      other => return Some((other, explicit_await)),
    };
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
  pub(super) fn inside_default(&self, mut literal: usize) -> bool {
    while let Some((parent, _)) = self.literals[literal].parent {
      if matches!(self.literals[parent].kind, LiteralKind::Default { .. }) {
        return true;
      }
      literal = parent;
    }
    false
  }

  /// Keep an omitted property distinct from an explicitly supplied undefined.
  #[allow(clippy::option_option)]
  fn pattern_property(&mut self, objects: &mut [ObjectNode], key: &Atom, has_default: bool) -> Option<Option<NodeId>> {
    let mut supplied = vec![];
    let mut missing = vec![];
    for object in objects {
      self.spend()?;
      if has_default {
        object.optionals.insert(key.clone());
      }
      if let Some((_, ty)) = object.props.iter().find(|(name, _)| name == key) {
        supplied.push(*ty);
      } else {
        missing.push(object);
      }
    }
    if supplied.is_empty() {
      return Some(None);
    }
    let mut input = self.union(&supplied, Reduction::Literal)?;
    if !missing.is_empty() {
      let ty = if has_default {
        input
      } else {
        let undefined = self.undefined();
        input = self.union(&[input, undefined], Reduction::Literal)?;
        undefined
      };
      for object in missing {
        object.optionals.insert(key.clone());
        object.props.push((key.clone(), ty));
      }
    }
    Some(Some(input))
  }

  /// Read all alternatives at this position without changing the original union.
  #[allow(clippy::option_option)]
  fn pattern_element(&mut self, input: NodeId, index: usize) -> Option<Option<NodeId>> {
    let mut types = vec![];
    let mut missing = false;
    let mut fixed = false;
    for ty in self.members(input) {
      self.spend()?;
      match &self.nodes[ty] {
        Node::Tuple { elements, .. } => {
          let (first, _) = tuple_ends(elements);
          if first < elements.len() && first <= index {
            types.extend(elements[first..].iter().map(|part| part.ty));
          } else if let Some(part) = elements.get(index) {
            fixed = true;
            types.push(part.ty);
          } else {
            missing = true;
          }
        }
        Node::Array { element, .. } => types.push(*element),
        _ => return None,
      }
    }
    // Without a named position, a mixed union uses its number index signature.
    if !fixed && let Some(element) = self.common_element(input) {
      return Some(Some(element));
    }
    if types.is_empty() {
      return Some(None);
    }
    if missing {
      types.push(self.undefined());
    }
    self.union(&types, Reduction::Literal).map(Some)
  }

  /// A rest binding copies tuples up to the variadic region. After it starts, no suffix position is fixed.
  fn rest_slice(&mut self, input: NodeId, index: usize) -> Option<NodeId> {
    if let Some(element) = self.common_element(input) {
      return Some(self.array(element, false));
    }
    let mut tails = vec![];
    for ty in self.members(input) {
      self.spend()?;
      let Node::Tuple { elements, .. } = &self.nodes[ty] else {
        return None;
      };
      let (first, suffix) = tuple_ends(elements);
      if first < elements.len() && (index > first || index == first && suffix == 0) {
        let types: Vec<_> = elements[first..].iter().map(|part| part.ty).collect();
        let element = self.union(&types, Reduction::Literal)?;
        tails.push(self.array(element, false));
      } else {
        let elements = elements.get(index..).unwrap_or_default().to_vec();
        tails.push(self.add(Node::Tuple {
          elements,
          is_literal: false,
          is_readonly: false,
        }));
      }
    }
    self.union(&tails, Reduction::Literal)
  }

  fn undefined_part(&mut self, argument: usize, parent: Option<(usize, usize)>) -> usize {
    let value = self.undefined();
    self.literals.push(ArgumentLiteral {
      is_regular: true,
      ..ArgumentLiteral::new(argument, parent, LiteralKind::Value(value))
    });
    self.literals.len() - 1
  }

  fn alternatives(&mut self, argument: usize, parent: Option<(usize, usize)>, parts: Vec<usize>) -> usize {
    self
      .literals
      .push(ArgumentLiteral::new(argument, parent, LiteralKind::Alternatives(parts)));
    self.literals.len() - 1
  }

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
