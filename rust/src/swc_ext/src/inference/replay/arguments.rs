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

use super::literals::{ArgumentFunction, ArgumentLiteral, LiteralKind};
use super::matching::Inferred;
use super::nodes::{MappedKeys, MappedNode, Node, NodeId, Reduction, Replay, ReplayParameter, Step, TupleElement};
use super::relations::Relation;
use crate::inference::annotations::{key_operand, without_parens};
use crate::inference::declarations::{Field, FunctionBody, Kind, Names, Shape};
use crate::inference::lists::{Element, ElementKind, Part};
use crate::inference::types::Type;
use crate::symbols::Symbols;

/// How many parts an argument of a replay can have.
const MAX_LITERALS: usize = 100;

/// The type of the parameter in one of the functions that a call belongs to.
pub(in crate::inference) struct ReplayPlace<'a> {
  pub annotation: &'a TsType,
  /// The type parameters of this function.
  pub names: Vec<Id>,
  /// The scope in which the type parameters stand for themselves.
  pub scope: usize,
}

/// A call with one argument that tells the type parameters.
pub(in crate::inference) struct ReplayCall<'a> {
  pub argument: &'a Expr,
  /// The scope of the code with the call.
  pub block: usize,
  /// The type parameters in the place of the argument.
  pub params: Vec<&'a TsTypeParam>,
  pub places: Vec<ReplayPlace<'a>>,
  /// The scope in which they stand for themselves.
  pub scope: usize,
}

impl<'a> Symbols<'a> {
  /// The type argument for the first type parameter of a call with a list as its argument. Another one can only have its keys.
  /// There is no result if the replay does not know enough about the call. This also decides about the results of the functions
  /// in the argument.
  pub(in crate::inference) fn replay_call(&mut self, call: &ReplayCall<'a>) -> Option<Type> {
    let mut replay = Replay::default();
    let names: Vec<_> = call.params.iter().map(|param| param.name.to_id()).collect();
    for param in &call.params {
      let constraint = match param.constraint.as_deref() {
        Some(constraint) => Some(self.replay_type(&names, call.scope, constraint, &mut replay)?),
        None => None,
      };
      replay.params.push(ReplayParameter {
        constraint,
        is_const: param.is_const,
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
    let mut combined: Option<NodeId> = None;
    for place in &call.places {
      self.replay_parts(&place.names, place.scope, place.annotation, &mut replay)?;
      let ty = self.replay_type(&place.names, place.scope, place.annotation, &mut replay)?;
      // TypeScript combines two functions at a time.
      combined = Some(match combined {
        Some(known) => replay.intersection(&[known, ty])?,
        None => ty,
      });
    }
    replay.place = combined?;
    if !replay.is_generic(replay.place) {
      return None;
    }
    self.replay_literal(call.block, call.argument, None, &mut replay)?;
    let place = replay.place;
    let source = replay.create(0)?;
    replay.step = Step::Compare;
    replay.match_argument(source, place)?;
    let ty = replay.type_argument(0)?;
    if replay.inferred[0].candidates.is_empty() && call.params[0].default.is_some() {
      return None;
    }
    // Now TypeScript checks the argument with the type arguments.
    let keys = replay.add(Node::Keys(ty));
    replay.place = replay.instantiate(place, &[ty, keys])?;
    replay.step = Step::Create;
    let source = replay.create(0)?;
    replay.step = Step::Compare;
    if !replay.is_related(source, replay.place, Relation::Assignable)? {
      // The program is not valid.
      return None;
    }
    replay.step = Step::Finish;
    for index in 0..replay.functions.len() {
      replay.ask(index)?;
    }
    let ty = self.replayed_type(call.block, call.argument, &replay, ty)?;
    for function in &replay.functions {
      let value = match &replay.nodes[function.value] {
        Node::Plain(value) if function.result == Some(function.value) => Some(value.clone()),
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
            TsType::TsOptionalType(_) => return None,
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
        readonly_list(replay, list)
      }
      TsType::TsTypeLit(ty) if !ty.members.is_empty() => {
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
        Some(replay.object(props, false, false))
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
          Node::Mapped(_) | Node::Parameter(_) => Some(replay.add(Node::NoInfer(ty))),
          Node::NoInfer(_) => Some(ty),
          _ => None,
        }
      }
      ("Partial" | "Readonly" | "Required", [object]) => {
        let object = self.replay_type(names, scope, object, replay)?;
        replay.map_object(object, MappedKeys::All, modifiers)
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
      return matches!(replay.nodes[inner], Node::Parameter(_)).then(|| replay.add(Node::NoInfer(inner)));
    }
    if ty.is_never() {
      return Some(replay.add(Node::Never));
    }
    match ty {
      Type::Any => Some(replay.add(Node::Any)),
      Type::BigInt | Type::Number | Type::String | Type::Symbol => replay.plain(ty.clone()),
      Type::Function(function) => {
        let signature = &self.inference.functions[*function];
        if !signature.params.is_empty() || signature.type_params.is_some() || signature.body.is_some() {
          return None;
        }
        let result = self.return_type(*function)?;
        let result = self.replay_known_type(names, &result, replay)?;
        Some(replay.add(Node::Signature(result)))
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

  /// Read the parts of the argument.
  fn replay_literal(
    &mut self,
    block: usize,
    expr: &'a Expr,
    parent: Option<(usize, usize)>,
    replay: &mut Replay,
  ) -> Option<usize> {
    let index = replay.literals.len();
    if index >= MAX_LITERALS {
      return None;
    }
    let unknown = replay.add(Node::Unknown);
    replay.literals.push(ArgumentLiteral {
      kind: LiteralKind::Value(unknown),
      parent,
    });
    let kind = match expr.unwrap_parens() {
      Expr::Array(array) => {
        let mut elements = vec![];
        for (position, element) in array.elems.iter().enumerate() {
          let Some(ExprOrSpread { spread: None, expr }) = element else {
            return None;
          };
          elements.push(self.replay_literal(block, expr, Some((index, position)), replay)?);
        }
        if elements.is_empty() {
          return None;
        }
        LiteralKind::Array(elements)
      }
      Expr::Object(object) if parent.is_some() => {
        let mut props = vec![];
        for (position, prop) in object.props.iter().enumerate() {
          let PropOrSpread::Prop(prop) = prop else { return None };
          let Prop::KeyValue(pair) = &**prop else { return None };
          let Names::Known(name) = self.object_key(block, &pair.key) else {
            return None;
          };
          if props.iter().any(|(other, _)| *other == name) {
            return None;
          }
          let value = self.replay_literal(block, &pair.value, Some((index, position)), replay)?;
          props.push((name, value));
        }
        if props.is_empty() {
          return None;
        }
        LiteralKind::Object(props)
      }
      Expr::Arrow(arrow) => {
        let ArrowFunctionBody::Expr(value) = &*arrow.body else {
          return None;
        };
        if arrow.is_generator || !arrow.params.is_empty() || arrow.type_params.is_some() || arrow.return_type.is_some()
        {
          return None;
        }
        let address = FunctionBody::Arrow(arrow).address();
        // The place of an async function has a promise, which says nothing about the literal.
        let value = match self.replay_value(block, value, replay) {
          Some(value) if !arrow.is_async => value,
          Some(_) => replay.add(Node::Opaque(address)),
          None if is_closed(value) => replay.add(Node::Opaque(address)),
          None => return None,
        };
        let result = match self.inference.compared_functions.get(&address) {
          Some(_) if self.inference.unclear_functions.contains(&address) => return None,
          Some(Some(place)) => {
            let is_kept = matches!(&replay.nodes[value], Node::Plain(ty) if *ty == place.clone().fix());
            Some(if is_kept { value } else { return None })
          }
          Some(None) => Some(replay.placed_literal(value, None)?),
          None => None,
        };
        replay
          .functions
          .push(ArgumentFunction::new(address, index, value, result));
        LiteralKind::Function(replay.functions.len() - 1)
      }
      expr => LiteralKind::Value(self.replay_value(block, expr, replay)?),
    };
    replay.literals[index].kind = kind;
    Some(index)
  }

  /// The type of a value that has the same one in each place, except that a literal can widen.
  fn replay_value(&mut self, block: usize, expr: &'a Expr, replay: &mut Replay) -> Option<NodeId> {
    let is_literal = match expr.unwrap_parens() {
      Expr::Lit(Lit::BigInt(_) | Lit::Bool(_) | Lit::Num(_) | Lit::Str(_)) => true,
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
  fn replayed_type(&mut self, block: usize, argument: &'a Expr, replay: &Replay, id: NodeId) -> Option<Type> {
    self.inference.spend()?;
    match &replay.nodes[id] {
      Node::Any => Some(Type::Any),
      Node::Array {
        element, is_readonly, ..
      } => {
        let element = self.replayed_type(block, argument, replay, *element)?;
        let list = self.shape(Shape::array(Some(element)));
        self.with_mutability(list, !is_readonly)
      }
      Node::Empty | Node::Hollow(_) => Some(self.shape(Shape::object())),
      Node::Function(index) => {
        let body = function_body(argument, replay.functions[*index].address)?;
        Some(Type::Function(self.inference.add_function(block, body)))
      }
      Node::Never => Some(Type::never()),
      Node::NonPrimitive => Some(Type::NonPrimitive),
      Node::Object(index) => {
        let object = &replay.objects[*index];
        let mut shape = Shape::object();
        for (name, ty) in &object.props {
          let ty = self.replayed_type(block, argument, replay, *ty)?;
          shape.names.insert(name.clone(), Field::Known(Some(ty)));
          if object.is_readonly {
            shape.readonly.insert(name.clone());
          }
        }
        Some(self.shape(shape))
      }
      Node::Plain(ty) => Some(ty.clone()),
      Node::Signature(_) => None,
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
          let ty = self.replayed_type(block, argument, replay, element.ty)?;
          parts.push(Part::Element(Element::new(kind, Some(ty))));
        }
        self.tuple(parts, *is_readonly)
      }
      Node::Union(types) => {
        let types = types.iter().map(|ty| self.replayed_type(block, argument, replay, *ty));
        let types: Vec<_> = types.collect::<Option<_>>()?;
        Type::union(types.into_iter().map(Some))
      }
      Node::Unknown => Some(Type::Unknown),
      _ => None,
    }
  }
}

/// Whether an expression only has literals, whose types do not depend on their places here.
fn is_closed(expr: &Expr) -> bool {
  match expr.unwrap_parens() {
    Expr::Array(array) => array.elems.iter().all(|element| match element {
      Some(ExprOrSpread { spread: None, expr }) => is_closed(expr),
      _ => false,
    }),
    Expr::Lit(literal) => !matches!(literal, Lit::Null(_)),
    Expr::Object(object) => object.props.iter().all(|prop| match prop {
      PropOrSpread::Prop(prop) => {
        matches!(&**prop, Prop::KeyValue(pair) if !pair.key.is_computed() && is_closed(&pair.value))
      }
      PropOrSpread::Spread(_) => false,
    }),
    _ => false,
  }
}

/// The function with this address in a literal.
fn function_body(expr: &Expr, address: usize) -> Option<FunctionBody<'_>> {
  match expr.unwrap_parens() {
    Expr::Array(array) => {
      let mut elements = array.elems.iter().flatten();
      elements.find_map(|element| function_body(&element.expr, address))
    }
    Expr::Arrow(arrow) => Some(FunctionBody::Arrow(arrow)).filter(|body| body.address() == address),
    Expr::Object(object) => object.props.iter().find_map(|prop| match prop {
      PropOrSpread::Prop(prop) => match &**prop {
        Prop::KeyValue(pair) => function_body(&pair.value, address),
        _ => None,
      },
      PropOrSpread::Spread(_) => None,
    }),
    _ => None,
  }
}

fn readonly_list(replay: &mut Replay, list: NodeId) -> Option<NodeId> {
  match replay.nodes[list].clone() {
    Node::Array { element, .. } => Some(replay.array(element, true)),
    Node::Tuple { elements, .. } => Some(replay.add(Node::Tuple {
      elements,
      is_literal: false,
      is_readonly: true,
    })),
    _ => None,
  }
}

impl Replay {
  fn map_object(
    &mut self,
    object: NodeId,
    keys: MappedKeys,
    (optional, readonly): (Option<bool>, Option<bool>),
  ) -> Option<NodeId> {
    match self.nodes[object] {
      Node::Mapped(_) | Node::NoInfer(_) | Node::Parameter(_) => Some(self.add(Node::Mapped(MappedNode {
        keys,
        object,
        optional,
        readonly,
      }))),
      _ => None,
    }
  }
}
