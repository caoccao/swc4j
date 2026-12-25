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
//! The metadata of a generic type. TypeScript only looks at the declaration, in which the type parameters stand for themselves,
//! and asks which primitive types it is assignable to. A condition about a type parameter stays open for that: its value
//! belongs to one of the branches, or to the ones that the constraint of the type parameter selects.

use std::rc::Rc;

use swc_common::EqIgnoreSpan;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::annotations::without_parens;
use super::calls::InferredNames;
use super::declarations::{Property, Relation, TypeName};
use super::metadata::RuntimeType;
use super::signatures::SignatureKind;
use super::substitution::{WaitingType, WaitingValue};
use super::types::{Literal, Type, UniqueSymbol};
use crate::symbols::Symbols;

/// More combinations of the members of an intersection count as an object.
const MAX_COMBINATIONS: usize = 25;

/// The primitive types that accept all values of a type, one bit for each of `TARGETS`.
#[derive(Clone, Copy, PartialEq)]
struct Kinds(u16);

/// The primitive types in the order in which TypeScript asks for them, with their constructors.
const TARGETS: [(Target, RuntimeType); 9] = [
  (Target::Void, RuntimeType::Void),
  (Target::Never, RuntimeType::Void),
  (Target::Null, RuntimeType::Void),
  (Target::Undefined, RuntimeType::Void),
  (Target::Boolean, RuntimeType::Boolean),
  (Target::Number, RuntimeType::Number),
  (Target::BigInt, RuntimeType::BigInt),
  (Target::String, RuntimeType::String),
  (Target::Symbol, RuntimeType::Symbol),
];

#[derive(Clone, Copy)]
enum Target {
  BigInt,
  Boolean,
  Never,
  Null,
  Number,
  String,
  Symbol,
  Undefined,
  Void,
}

impl Target {
  fn ty(self) -> Type {
    match self {
      Self::BigInt => Type::BigInt,
      Self::Boolean => Type::boolean(),
      Self::Never => Type::never(),
      Self::Null => Type::fixed(Literal::Null),
      Self::Number => Type::Number,
      Self::String => Type::String,
      Self::Symbol => Type::Symbol,
      Self::Undefined => Type::fixed(Literal::Undefined),
      Self::Void => Type::fixed(Literal::Void),
    }
  }
}

impl Kinds {
  /// The type `never` belongs to each type.
  const ALL: Self = Self((1 << TARGETS.len()) - 1);
  const NONE: Self = Self(0);

  fn and(self, other: Self) -> Self {
    Self(self.0 & other.0)
  }

  fn or(self, other: Self) -> Self {
    Self(self.0 | other.0)
  }

  fn runtime_type(self) -> Option<RuntimeType> {
    let mut targets = TARGETS.iter().enumerate();
    let first = targets.find(|(index, _)| self.0 & (1 << index) != 0);
    first.map(|(_, (_, ty))| *ty)
  }
}

/// A type that the program writes in a scope.
#[derive(Clone)]
struct Place<'a> {
  block: usize,
  /// The conditions around the type that hold for it.
  implied: Option<Rc<Implied<'a>>>,
  ty: &'a TsType,
}

/// In the first branch of `T extends U ? X : Y`, the type `T` is also a `U`.
struct Implied<'a> {
  check: &'a TsType,
  extends: Node<'a>,
  outer: Option<Rc<Implied<'a>>>,
  /// The type parameter that the checked type is, e.g. for `NonNullable<T>` if `T` is never nullish.
  parameter: Option<Id>,
}

impl Implied<'_> {
  /// Whether the condition is about this type. TypeScript makes another type for each `{ .. }` in the program.
  fn is_about(&self, ty: &TsType) -> bool {
    let id = match ty {
      TsType::TsTypeRef(TsTypeRef {
        type_name: TsEntityName::Ident(id),
        type_params: None,
        ..
      }) => Some(id.to_id()),
      _ => None,
    };
    id.is_some() && id == self.parameter || ty.eq_ignore_span(self.check) && !makes_type(ty)
  }
}

/// A type that can depend on type parameters.
#[derive(Clone)]
enum Node<'a> {
  /// The type of a member, from the object and the key.
  Access(Rc<[Node<'a>; 2]>),
  Both(Vec<Node<'a>>),
  Condition(Rc<Condition<'a>>),
  Either(Vec<Node<'a>>),
  Known(Type),
  /// Nothing tells more about the type.
  Opaque,
  Written(Place<'a>),
}

#[derive(Clone)]
enum Condition<'a> {
  /// `ReturnType<F>` and `InstanceType<F>`.
  Result(Node<'a>, SignatureKind),
  /// `Extract<T, U>`, or `Exclude<T, U>`.
  Selected {
    check: Node<'a>,
    extends: Node<'a>,
    is_extract: bool,
  },
  Written(Place<'a>, &'a TsConditionalType),
}

/// What a type is, apart from the names for it.
enum Form<'a> {
  Access(Node<'a>, Node<'a>, Option<(usize, &'a TsMappedType)>),
  Both(Vec<Node<'a>>),
  Condition(Rc<Condition<'a>>),
  Either(Vec<Node<'a>>),
  /// The type `keyof T`.
  Keys,
  /// It does not depend on a type parameter, or only its parts do.
  Known(Type),
  /// A type in the branch of a condition about it, which has all of these types.
  Narrowed(Vec<Node<'a>>),
  Opaque,
  Parameter(Id),
  /// A string with the texts of other types.
  Text(Vec<Node<'a>>),
}

/// The names of the types in a type.
struct Names(Vec<Id>);

impl Visit for Names {
  fn visit_ts_type_ref(&mut self, reference: &TsTypeRef) {
    if let TsEntityName::Ident(id) = &reference.type_name {
      self.0.push(id.to_id());
    }
    reference.visit_children_with(self);
  }
}

impl<'a> Symbols<'a> {
  /// Whether a type depends on a type parameter, or on something that is not known.
  pub(super) fn is_symbolic(&mut self, block: usize, ty: &TsType) -> bool {
    let mut names = Names(vec![]);
    ty.visit_with(&mut names);
    names.0.into_iter().any(|name| match self.type_argument(block, &name) {
      Some(Some(ty)) => !self.parameters_of(&ty).is_empty(),
      Some(None) => true,
      None => matches!(self.inference.type_names.get(&name), Some(TypeName::Parameter(..))),
    })
  }

  /// The constructor of a type that depends on type parameters. Only a primitive type counts.
  pub(super) fn generic_runtime_type(&mut self, block: usize, ty: &'a TsType) -> Option<RuntimeType> {
    self.request(|symbols| {
      let mut types = GenericTypes { root: block, symbols };
      let node = types.written(block, ty);
      let node = types.settled(node);
      if types.is_top(&node) {
        return Some(RuntimeType::Object);
      }
      types.kinds(&node).runtime_type()
    })
  }
}

/// Reads generic types. The type parameters without a type argument stand for themselves.
struct GenericTypes<'s, 'a> {
  /// The scope of the declaration, which has the constraints of its type parameters.
  root: usize,
  symbols: &'s mut Symbols<'a>,
}

impl<'a> GenericTypes<'_, 'a> {
  fn written(&self, block: usize, ty: &'a TsType) -> Node<'a> {
    let implied = None;
    Node::Written(Place { block, implied, ty })
  }

  fn form(&mut self, node: &Node<'a>) -> Option<Form<'a>> {
    self.symbols.inference.spend()?;
    let root = self.root;
    self
      .symbols
      .nested(|symbols| Some(GenericTypes { root, symbols }.nested_form(node)))
  }

  fn nested_form(&mut self, node: &Node<'a>) -> Form<'a> {
    match node {
      Node::Access(parts) => Form::Access(parts[0].clone(), parts[1].clone(), None),
      Node::Both(nodes) => self.intersect(nodes.clone()),
      Node::Condition(condition) => Form::Condition(condition.clone()),
      Node::Either(nodes) => Form::Either(nodes.clone()),
      Node::Known(ty) => self.form_of_type(ty),
      Node::Opaque => Form::Opaque,
      Node::Written(place) => self.form_of_place(place).unwrap_or(Form::Opaque),
    }
  }

  fn form_of_type(&mut self, ty: &Type) -> Form<'a> {
    match ty {
      Type::Branded(plain, scope) if plain.as_parameter().is_some() => {
        self.intersect(vec![Node::Known((**plain).clone()), Node::Known(Type::Object(*scope))])
      }
      Type::Deferred(deferred) => match &deferred.limit {
        Some(limit) => self.form_of_type(&limit.clone()),
        None => Form::Opaque,
      },
      Type::Opaque(ty) => self.form_of_type(ty),
      Type::Parameter(id) => Form::Parameter(id.clone()),
      Type::Union(types) if types.iter().any(|ty| !self.symbols.parameters_of(ty).is_empty()) => {
        Form::Either(types.iter().cloned().map(Node::Known).collect())
      }
      Type::Waiting(index) => match self.symbols.inference.waiting[*index].clone() {
        WaitingType::Annotation(block, annotation) => {
          let node = self.written(block, annotation);
          self.form(&node).unwrap_or(Form::Opaque)
        }
        WaitingType::Value(WaitingValue::Accessed(object, key)) => {
          Form::Access(Node::Known(object), Node::Known(key), None)
        }
        WaitingType::Value(WaitingValue::Awaited(ty)) => self.awaited(&Node::Known(ty)),
        WaitingType::Value(WaitingValue::Intersection(first, second)) => {
          Form::Narrowed(vec![Node::Known(first), Node::Known(second)])
        }
        WaitingType::Value(WaitingValue::Uninferred(ty)) => self.form_of_type(&ty),
        WaitingType::Value(WaitingValue::Keys(_)) => Form::Keys,
        WaitingType::Value(WaitingValue::Flat(..)) => Form::Opaque,
      },
      ty => Form::Known(ty.clone()),
    }
  }

  fn form_of_place(&mut self, place: &Place<'a>) -> Option<Form<'a>> {
    let mut ty = without_parens(place.ty);
    while let TsType::TsTypeOperator(TsTypeOperator {
      op: TsTypeOperatorOp::ReadOnly,
      type_ann,
      ..
    }) = ty
    {
      ty = without_parens(type_ann);
    }
    let mut limits = vec![];
    let mut implied = place.implied.as_ref();
    while let Some(condition) = implied {
      if condition.is_about(ty) && !self.is_top(&condition.extends) {
        limits.push(condition.extends.clone());
      }
      implied = condition.outer.as_ref();
    }
    if !limits.is_empty() {
      let own = self.written(place.block, ty);
      let is_generic = self.is_generic(&own);
      limits.insert(0, own);
      return Some(if is_generic {
        Form::Narrowed(limits)
      } else {
        self.intersect(limits)
      });
    }
    let block = place.block;
    if !self.symbols.is_symbolic(block, ty) {
      return Some(Form::Known(self.symbols.type_of(block, ty)?));
    }
    let part = |ty: &'a TsType| Node::Written(Place { ty, ..place.clone() });
    match ty {
      TsType::TsConditionalType(conditional) => {
        let place = Place { ty, ..place.clone() };
        Some(Form::Condition(Condition::Written(place, conditional).into()))
      }
      TsType::TsIndexedAccessType(access) => {
        let mapped = match without_parens(&access.obj_type) {
          TsType::TsMappedType(mapped) => Some((block, mapped)),
          _ => None,
        };
        let (object, key) = (part(&access.obj_type), part(&access.index_type));
        if mapped.is_none() && !self.is_generic(&object) && !self.is_generic(&key) {
          let (object, key) = (self.base(&object)?, self.base(&key)?);
          let ty = self.symbols.accessed_type(&object, &key)?;
          return Some(self.form_of_type(&ty));
        }
        if let Some(node) = self.library_member(&object, &key) {
          return self.form(&node);
        }
        Some(Form::Access(object, key, mapped))
      }
      TsType::TsLitType(TsLitType {
        lit: TsLit::Tpl(template),
        ..
      }) => Some(Form::Text(template.types.iter().map(|ty| part(ty)).collect())),
      TsType::TsMappedType(_) => Some(Form::Opaque),
      TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::KeyOf => {
        if self.is_generic(&part(&operator.type_ann)) {
          Some(Form::Keys)
        } else {
          Some(Form::Known(self.symbols.type_of(block, ty)?))
        }
      }
      TsType::TsTypeRef(reference) => self.form_of_reference(place, reference),
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(intersection)) => {
        Some(self.intersect(intersection.types.iter().map(|ty| part(ty)).collect()))
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        Some(Form::Either(union.types.iter().map(|ty| part(ty)).collect()))
      }
      ty => Some(Form::Known(self.symbols.type_of(block, ty)?)),
    }
  }

  fn form_of_reference(&mut self, place: &Place<'a>, reference: &'a TsTypeRef) -> Option<Form<'a>> {
    let block = place.block;
    if let TsEntityName::Ident(id) = &reference.type_name
      && let Some(ty) = self.symbols.type_argument(block, &id.to_id())
    {
      return Some(self.form_of_type(&ty?));
    }
    if let TsEntityName::Ident(id) = &reference.type_name
      && let Some(TypeName::Parameter(..)) = self.symbols.inference.type_names.get(&id.to_id())
    {
      return Some(Form::Parameter(id.to_id()));
    }
    let args = reference.type_params.as_deref().map_or(&[][..], |args| &args.params);
    let args: Vec<_> = args.iter().map(|ty| Place { ty, ..place.clone() }).collect();
    if let Some((parent, alias)) = self.symbols.type_alias(block, &reference.type_name) {
      let mut scope = parent;
      if let Some(params) = &alias.type_params {
        let args: Vec<_> = args
          .into_iter()
          .map(|arg| self.type_of_node(&Node::Written(arg)))
          .collect();
        scope = self.symbols.apply(parent, params, &args);
      }
      let node = self.written(scope, &alias.type_ann);
      return self.form(&node);
    }
    let name = reference.type_name.as_ident()?;
    if !self.symbols.is_unresolved(name) || !self.symbols.is_global_type(block, &name.sym) {
      return Some(Form::Known(self.symbols.type_of(block, without_parens(place.ty))?));
    }
    let args: Vec<_> = args.into_iter().map(Node::Written).collect();
    match (name.sym.as_str(), args.as_slice()) {
      ("Awaited", [ty]) => Some(self.awaited(ty)),
      ("Capitalize" | "Lowercase" | "Uncapitalize" | "Uppercase", [_]) => Some(Form::Text(args)),
      ("Exclude" | "Extract", [check, extends]) => {
        let condition = Condition::Selected {
          check: check.clone(),
          extends: extends.clone(),
          is_extract: name.sym == "Extract",
        };
        Some(Form::Condition(condition.into()))
      }
      ("InstanceType", [ty]) => {
        let condition = Condition::Result(ty.clone(), SignatureKind::Construct);
        Some(Form::Condition(condition.into()))
      }
      ("NoInfer", [ty]) => self.form(ty),
      ("NonNullable", [ty]) => {
        let empty = Type::Object(self.symbols.empty_object());
        Some(self.intersect(vec![ty.clone(), Node::Known(empty)]))
      }
      ("ReturnType", [ty]) => {
        let condition = Condition::Result(ty.clone(), SignatureKind::Call);
        Some(Form::Condition(condition.into()))
      }
      _ => Some(Form::Known(self.symbols.type_of(block, without_parens(place.ty))?)),
    }
  }

  /// The type `Awaited<T>`. Only the constraint of a type parameter tells what its value is.
  fn awaited(&mut self, node: &Node<'a>) -> Form<'a> {
    let ty = self.base(node).and_then(|ty| self.symbols.awaited_type(&ty));
    ty.map_or(Form::Opaque, |ty| self.form_of_type(&ty))
  }

  /// The type of a member of `Pick<T, K>` and the like, which are mapped types of the library.
  fn library_member(&mut self, object: &Node<'a>, key: &Node<'a>) -> Option<Node<'a>> {
    let Node::Written(place) = object else { return None };
    let TsType::TsTypeRef(TsTypeRef {
      type_name: TsEntityName::Ident(name),
      type_params: Some(args),
      ..
    }) = without_parens(place.ty)
    else {
      return None;
    };
    if !self.symbols.is_unresolved(name) || !self.symbols.is_global_type(place.block, &name.sym) {
      return None;
    }
    let part = |ty: &'a TsType| Node::Written(Place { ty, ..place.clone() });
    let member = |owner: Node<'a>| Node::Access(Rc::new([owner, key.clone()]));
    match (name.sym.as_str(), args.params.as_slice()) {
      ("Partial", [ty]) => Some(Node::Either(vec![
        member(part(ty)),
        Node::Known(Type::fixed(Literal::Undefined)),
      ])),
      ("Pick", [ty, _]) | ("Readonly" | "Required", [ty]) => Some(member(part(ty))),
      ("Record", [_, ty]) => Some(part(ty)),
      _ => None,
    }
  }

  /// The type for the scope of an alias. A part that depends on a type parameter stays what the program writes.
  fn type_of_node(&mut self, node: &Node<'a>) -> Option<Type> {
    match node {
      Node::Known(ty) => Some(ty.clone()),
      Node::Written(place) => {
        let form = if place.implied.is_some() { self.form(node) } else { None };
        match form {
          Some(Form::Both(nodes) | Form::Narrowed(nodes)) => self.type_of_node(&Node::Both(nodes)),
          Some(Form::Known(ty)) => Some(ty),
          _ => self.symbols.annotated_type(place.block, place.ty),
        }
      }
      Node::Both(nodes) => match nodes.as_slice() {
        [first, second] => {
          let (first, second) = (self.type_of_node(first)?, self.type_of_node(second)?);
          if first.as_parameter().is_none() && second.as_parameter().is_some() {
            return self.symbols.shared_type(&second, &first);
          }
          self.symbols.shared_type(&first, &second)
        }
        _ => None,
      },
      Node::Either(nodes) => {
        let types: Vec<_> = nodes.iter().map(|node| self.type_of_node(node)).collect();
        Type::union(types)
      }
      _ => None,
    }
  }

  /// The type of the values that belong to all of these types. TypeScript only keeps it as an intersection if a type
  /// parameter is left whose constraint tells nothing about the other types.
  fn intersect(&mut self, nodes: Vec<Node<'a>>) -> Form<'a> {
    // Each combination of the members of unions is a type of its own.
    let mut combinations: Vec<Vec<Node<'a>>> = vec![vec![]];
    for node in nodes {
      let members = match self.form(&node) {
        Some(Form::Narrowed(nodes)) => {
          let form = self.intersect(nodes);
          vec![self.node_of(form)]
        }
        Some(Form::Both(nodes)) => {
          combinations
            .iter_mut()
            .for_each(|combination| combination.extend(nodes.clone()));
          continue;
        }
        Some(Form::Either(nodes)) => nodes,
        Some(Form::Known(ty)) => {
          let members = self.symbols.expand(&ty);
          members.into_iter().map(Node::Known).collect()
        }
        _ => vec![node],
      };
      let extended = combinations.iter().flat_map(|combination| {
        members.iter().map(|member| {
          let mut combination = combination.clone();
          combination.push(member.clone());
          combination
        })
      });
      combinations = extended.collect();
      if combinations.len() > MAX_COMBINATIONS {
        return Form::Opaque;
      }
    }
    match combinations.len() {
      0 => Form::Known(Type::never()),
      1 => self.reduced_intersection(combinations.remove(0)),
      _ => {
        let nodes = combinations.into_iter().map(|combination| {
          let form = self.reduced_intersection(combination);
          self.node_of(form)
        });
        let nodes: Vec<_> = nodes.collect();
        let known = nodes.iter().map(|node| match node {
          Node::Known(ty) if ty.as_parameter().is_none() => Some(ty.clone()),
          _ => None,
        });
        match Type::union(known.collect::<Vec<_>>()) {
          Some(ty) => Form::Known(ty),
          None => Form::Either(nodes),
        }
      }
    }
  }

  fn node_of(&self, form: Form<'a>) -> Node<'a> {
    match form {
      Form::Access(object, key, None) => Node::Access(Rc::new([object, key])),
      Form::Both(nodes) => Node::Both(nodes),
      Form::Condition(condition) => Node::Condition(condition),
      Form::Either(nodes) => Node::Either(nodes),
      Form::Known(ty) => Node::Known(ty),
      Form::Parameter(id) => Node::Known(Type::Parameter(id)),
      _ => Node::Opaque,
    }
  }

  fn reduced_intersection(&mut self, nodes: Vec<Node<'a>>) -> Form<'a> {
    let mut known = vec![];
    let mut generic: Vec<Node<'a>> = vec![];
    for node in nodes {
      match self.form(&node) {
        Some(Form::Known(Type::Unknown)) => {}
        Some(Form::Known(ty)) => known.push(Some(ty)),
        Some(Form::Parameter(id)) => {
          let is_same = |node: &Node| matches!(node, Node::Known(Type::Parameter(other)) if *other == id);
          if !generic.iter().any(is_same) {
            generic.push(Node::Known(Type::Parameter(id)));
          }
        }
        _ => generic.push(node),
      }
    }
    let is_empty = |types: &Self, ty: &Option<Type>| matches!(ty, Some(Type::Object(scope)) if types.symbols.is_empty_object(*scope));
    if known
      .iter()
      .flatten()
      .any(|ty| self.is_limit(ty) && !ty.is_nullish() && !matches!(ty, Type::Object(_)))
    {
      // Any other type of values already belongs to `{}`.
      known.retain(|ty| !is_empty(self, ty));
    }
    let known = if known.is_empty() {
      None
    } else {
      match self.symbols.intersection(known) {
        Some(ty) => Some(ty),
        None => return Form::Opaque,
      }
    };
    let Some(known) = known else {
      return match generic.len() {
        0 => Form::Known(Type::Unknown),
        1 => self.form(&generic[0]).unwrap_or(Form::Opaque),
        _ => Form::Both(generic),
      };
    };
    if generic.is_empty() || known.is_never() || known.is_any() {
      return Form::Known(known);
    }
    if let [variable] = generic.as_slice()
      && self.is_limit(&known)
      && let Some(form @ (Form::Parameter(_) | Form::Access(..))) = self.form(variable)
      && let Some(constraint) = self.base(variable)
      && let members = self.symbols.expand(&constraint)
      && members.iter().all(|ty| self.is_limit(ty))
    {
      let is_subtype = |types: &mut Self, source: &Type, target: &Type| {
        types.symbols.is_related(Relation::StrictSubtype, source, target) == Some(true) || source.is_same(target)
      };
      if members.iter().all(|ty| is_subtype(self, ty, &known)) {
        return form;
      }
      if !members.iter().any(|ty| is_subtype(self, ty, &known)) && !is_subtype(self, &known, &constraint) {
        return Form::Known(Type::never());
      }
    }
    generic.push(Node::Known(known));
    Form::Both(generic)
  }

  /// Whether a type excludes other ones, so that it tells something about a type parameter.
  fn is_limit(&self, ty: &Type) -> bool {
    match ty {
      Type::Object(scope) => self.symbols.is_empty_object(*scope),
      Type::BigInt
      | Type::Enum(_)
      | Type::Literal(..)
      | Type::NonPrimitive
      | Type::Number
      | Type::String
      | Type::Symbol
      | Type::Template(_)
      | Type::Unique(_) => true,
      _ => false,
    }
  }

  /// Whether TypeScript leaves a condition about a type open.
  fn is_generic(&mut self, node: &Node<'a>) -> bool {
    match self.form(node) {
      Some(Form::Both(nodes) | Form::Either(nodes)) => nodes.iter().any(|node| self.is_generic(node)),
      Some(Form::Known(_)) => false,
      Some(Form::Text(nodes)) => nodes.iter().any(|node| self.is_generic(node)),
      _ => true,
    }
  }

  fn is_never(&mut self, node: &Node<'a>) -> bool {
    matches!(self.form(node), Some(Form::Known(ty)) if ty.is_never())
  }

  fn is_top(&mut self, node: &Node<'a>) -> bool {
    matches!(self.form(node), Some(Form::Known(Type::Any | Type::Unknown)))
  }

  fn is_any(&mut self, node: &Node<'a>) -> bool {
    matches!(self.form(node), Some(Form::Known(Type::Any)))
  }

  /// What the declaration tells about the values of a type.
  fn constraint(&mut self, node: &Node<'a>) -> Option<Node<'a>> {
    match self.form(node)? {
      Form::Access(object, key, mapped) => self.constraint_of_access(&object, &key, mapped),
      Form::Condition(condition) => match self.selected(&condition) {
        Some(nodes) => Some(Node::Either(nodes)),
        None => Some(self.default(&condition)),
      },
      Form::Parameter(id) => {
        let constraint = *self.symbols.inference.constraints.get(&id)?;
        // As a constraint, `any` is the same as `unknown`.
        let node = self.written(self.root, constraint);
        let is_any = self.is_any(&node);
        Some(if is_any { Node::Known(Type::Unknown) } else { node })
      }
      _ => self.base(node).map(Node::Known),
    }
  }

  /// The type of all values that a type can have, without type parameters.
  fn base(&mut self, node: &Node<'a>) -> Option<Type> {
    match self.form(node)? {
      Form::Both(nodes) | Form::Narrowed(nodes) => {
        let types: Vec<_> = nodes.iter().filter_map(|node| self.base(node)).collect();
        if types.is_empty() {
          return None;
        }
        self.symbols.intersection(types.into_iter().map(Some))
      }
      Form::Either(nodes) => {
        let types: Vec<_> = nodes.iter().map(|node| self.base(node)).collect();
        Type::union(types)
      }
      Form::Keys => Type::union([Type::String, Type::Number, Type::Symbol].map(Some)),
      Form::Known(ty) => Some(ty),
      Form::Opaque => None,
      Form::Text(nodes) => {
        let is_empty = nodes.iter().any(|node| self.base(node).is_some_and(|ty| ty.is_never()));
        Some(if is_empty { Type::never() } else { Type::String })
      }
      Form::Access(..) | Form::Condition(_) | Form::Parameter(_) => {
        let constraint = self.constraint(node)?;
        self.base(&constraint)
      }
    }
  }

  /// The type of a member if an object has any of these keys.
  fn member(&mut self, object: &Type, key: &Type) -> Option<Type> {
    let scope = match object {
      Type::Branded(_, scope) | Type::Object(scope) => scope,
      Type::Union(types) => {
        let types: Vec<_> = types.iter().map(|ty| self.member(ty, key)).collect();
        return Type::union(types);
      }
      _ => return self.symbols.accessed_type(object, key),
    };
    let object = &Type::Object(*scope);
    if let Type::Literal(value, _) = key
      && let Some(name) = value.name()
      && matches!(self.symbols.find_property(*scope, &name), Property::Missing)
    {
      return None;
    }
    if !key.has(&Type::String) {
      return self.symbols.accessed_type(object, key);
    }
    // Only an index signature for all strings also has the other keys.
    match self.symbols.index_type(*scope, &Type::String) {
      Property::Known(ty) => Some(ty),
      _ => None,
    }
  }

  fn constraint_of_access(
    &mut self,
    object: &Node<'a>,
    key: &Node<'a>,
    mapped: Option<(usize, &'a TsMappedType)>,
  ) -> Option<Node<'a>> {
    if let Some((block, mapped)) = mapped {
      return self.mapped_value(block, mapped, key);
    }
    if self.is_generic(key)
      && let Some(limit) = self.constraint(key)
    {
      if self.is_generic(object) {
        return Some(Node::Access(Rc::new([object.clone(), limit])));
      }
      if let (Some(object), Some(key)) = (self.base(object), self.base(&limit))
        && let Some(ty) = self.member(&object, &key)
      {
        return Some(Node::Known(ty));
      }
    }
    if !self.is_generic(object) {
      return None;
    }
    let limit = self.constraint(object)?;
    if self.is_generic(&limit) || self.is_generic(key) {
      return Some(Node::Access(Rc::new([limit, key.clone()])));
    }
    let (object, key) = (self.base(&limit)?, self.base(key)?);
    self.member(&object, &key).map(Node::Known)
  }

  /// The type of `{ [K in C]: V }[X]`, which is `V` for the key `X`.
  fn mapped_value(&mut self, block: usize, mapped: &'a TsMappedType, key: &Node<'a>) -> Option<Node<'a>> {
    if mapped.name_type.is_some() {
      return None;
    }
    let value = without_parens(mapped.type_ann.as_deref()?);
    let name = mapped.type_param.name.to_id();
    let mut key = self.type_of_node(key);
    // The copy of an array only has its elements.
    if let TsType::TsTypeOperator(TsTypeOperator {
      op: TsTypeOperatorOp::KeyOf,
      type_ann,
      ..
    }) = without_parens(mapped.type_param.constraint.as_deref()?)
    {
      let owner = self.written(block, type_ann);
      let constraint = match self.form(&owner) {
        Some(Form::Parameter(_)) => self.constraint(&owner).and_then(|node| self.base(&node)),
        _ => None,
      };
      if constraint.is_some_and(|ty| self.is_list(&ty)) {
        if uses_key(value, &name) {
          return None;
        }
        key = Some(Type::Number);
      }
    }
    let scope = self.symbols.type_scope(block);
    self.symbols.bind_type(scope, name, key);
    let value = self.written(scope, value);
    Some(match mapped.optional {
      Some(TruePlusMinus::Plus | TruePlusMinus::True) => {
        Node::Either(vec![value, Node::Known(Type::fixed(Literal::Undefined))])
      }
      Some(TruePlusMinus::Minus) | None => value,
    })
  }

  fn is_list(&self, ty: &Type) -> bool {
    let is_list = |ty: &Type| match ty.plain() {
      Type::Object(scope) => {
        let shape = self.symbols.inference.shapes.get(scope);
        shape.is_some_and(|shape| shape.is_list())
      }
      _ => false,
    };
    !ty.is_never() && ty.members().iter().all(is_list)
  }

  fn check(&self, condition: &Condition<'a>) -> Node<'a> {
    match condition {
      Condition::Result(check, _) | Condition::Selected { check, .. } => check.clone(),
      Condition::Written(place, conditional) => self.written(place.block, &conditional.check_type),
    }
  }

  fn extends(&self, condition: &Condition<'a>) -> Node<'a> {
    match condition {
      Condition::Result(..) => Node::Opaque,
      Condition::Selected { extends, .. } => extends.clone(),
      Condition::Written(place, conditional) => Node::Written(Place {
        ty: &conditional.extends_type,
        ..place.clone()
      }),
    }
  }

  /// The type parameter whose members a condition applies to, one after the other. In the first branch of another condition
  /// about it, it is a different type, so that this one applies to the whole type.
  fn parameter(&mut self, condition: &Condition<'a>) -> Option<Id> {
    let Condition::Written(place, conditional) = condition else {
      return None;
    };
    let check = without_parens(&conditional.check_type);
    let mut implied = place.implied.as_ref();
    while let Some(condition) = implied {
      if condition.is_about(check) && !self.is_top(&condition.extends) {
        return None;
      }
      implied = condition.outer.as_ref();
    }
    if let TsType::TsTypeRef(TsTypeRef {
      type_name: TsEntityName::Ident(id),
      type_params: None,
      ..
    }) = check
      && self.symbols.type_argument(place.block, &id.to_id()).is_some()
    {
      return Some(id.to_id());
    }
    // A type such as `NonNullable<T>` can be the type parameter itself.
    match self.form(&self.written(place.block, check)) {
      Some(Form::Parameter(id)) => Some(id),
      _ => None,
    }
  }

  fn is_distributive(&mut self, condition: &Condition<'a>) -> bool {
    !matches!(condition, Condition::Written(..)) || self.parameter(condition).is_some()
  }

  /// The condition about another type.
  fn with_check(&mut self, condition: &Condition<'a>, check: Node<'a>) -> Option<Condition<'a>> {
    Some(match condition {
      Condition::Result(_, kind) => Condition::Result(check, *kind),
      Condition::Selected {
        extends, is_extract, ..
      } => Condition::Selected {
        check,
        extends: extends.clone(),
        is_extract: *is_extract,
      },
      Condition::Written(place, conditional) => {
        let name = self.parameter(condition)?;
        let ty = self.type_of_node(&check)?;
        let scope = self.symbols.type_scope(place.block);
        self.symbols.bind_type(scope, name, Some(ty));
        let place = Place {
          block: scope,
          ..place.clone()
        };
        Condition::Written(place, conditional)
      }
    })
  }

  /// The branches of a condition. `check` is the type after `infer` matches, if there is one.
  fn branches(&mut self, condition: &Condition<'a>, check: Option<&Type>) -> [Node<'a>; 2] {
    match condition {
      Condition::Result(_, kind) => {
        let result = match check {
          Some(Type::Branded(_, scope)) => {
            let ty = self.symbols.result_type(&Type::Object(*scope), *kind);
            ty.map_or(Node::Opaque, Node::Known)
          }
          Some(ty) => self.symbols.result_type(ty, *kind).map_or(Node::Opaque, Node::Known),
          None => Node::Known(Type::Unknown),
        };
        [result, Node::Known(Type::Any)]
      }
      Condition::Selected {
        check,
        extends,
        is_extract,
      } => {
        if *is_extract {
          let truthy = if self.is_top(extends) {
            check.clone()
          } else {
            Node::Both(vec![check.clone(), extends.clone()])
          };
          [truthy, Node::Known(Type::never())]
        } else {
          [Node::Known(Type::never()), check.clone()]
        }
      }
      Condition::Written(place, conditional) => {
        let mut names = InferredNames::default();
        names.visit_ts_type(&conditional.extends_type);
        let block = if names.names.is_empty() {
          place.block
        } else {
          self.symbols.inferred_scope(place.block, conditional, check, names).0
        };
        // `[T] extends [U]` tells the same about `T`.
        let (own, limit) = match (
          without_parens(&conditional.check_type),
          without_parens(&conditional.extends_type),
        ) {
          (TsType::TsTupleType(own), TsType::TsTupleType(limit))
            if own.elem_types.len() == 1 && limit.elem_types.len() == 1 =>
          {
            (&*own.elem_types[0].ty, &*limit.elem_types[0].ty)
          }
          types => types,
        };
        let own = without_parens(own);
        let parameter = match self.form(&self.written(place.block, own)) {
          Some(Form::Parameter(id)) => Some(id),
          _ => None,
        };
        let implied = Implied {
          check: own,
          extends: self.written(block, limit),
          outer: place.implied.clone(),
          parameter,
        };
        let truthy = Place {
          block,
          implied: Some(implied.into()),
          ty: &conditional.true_type,
        };
        let falsy = Place {
          ty: &conditional.false_type,
          ..place.clone()
        };
        [Node::Written(truthy), Node::Written(falsy)]
      }
    }
  }

  /// The type of either branch of a condition that stays open. A branch with `any` tells nothing.
  fn default(&mut self, condition: &Condition<'a>) -> Node<'a> {
    let [truthy, falsy] = self.branches(condition, None);
    if self.is_any(&truthy) {
      falsy
    } else if self.is_any(&falsy) {
      truthy
    } else {
      Node::Either(vec![truthy, falsy])
    }
  }

  /// The branches that the constraint of the type parameter selects. There is no result if they have no value.
  fn selected(&mut self, condition: &Condition<'a>) -> Option<Vec<Node<'a>>> {
    if !self.is_distributive(condition) {
      return None;
    }
    let check = self.check(condition);
    if !self.is_generic(&check) {
      return None;
    }
    let constraint = self.constraint(&check)?;
    let mut nodes = vec![];
    self.distribute(condition, &constraint, true, &mut nodes)?;
    let has_value = nodes.iter().any(|node| !self.is_never(node));
    has_value.then_some(nodes)
  }

  /// The members of a union, to each of which a condition applies on its own.
  fn members(&mut self, node: &Node<'a>) -> Vec<Node<'a>> {
    match self.form(node) {
      Some(Form::Either(nodes)) => nodes.iter().flat_map(|node| self.members(node)).collect(),
      Some(Form::Known(ty)) => self.symbols.expand(&ty).into_iter().map(Node::Known).collect(),
      _ => vec![node.clone()],
    }
  }

  /// Apply a condition to each member of a type.
  fn distribute(
    &mut self,
    condition: &Condition<'a>,
    check: &Node<'a>,
    is_constraint: bool,
    nodes: &mut Vec<Node<'a>>,
  ) -> Option<()> {
    for member in self.members(check) {
      let condition = self.with_check(condition, member)?;
      self.decide(condition, is_constraint, nodes)?;
    }
    Some(())
  }

  /// Follow a condition to the types that it selects. For a constraint, a branch that some of its values select also counts.
  fn decide(&mut self, condition: Condition<'a>, is_constraint: bool, nodes: &mut Vec<Node<'a>>) -> Option<()> {
    self.symbols.inference.spend()?;
    let check = self.check(&condition);
    let extends = self.extends(&condition);
    if self.is_generic(&check) || !matches!(condition, Condition::Result(..)) && self.has_open_type(&condition) {
      nodes.push(Node::Condition(condition.into()));
      return Some(());
    }
    let check = self.base(&check)?;
    let [truthy, falsy] = self.branches(&condition, Some(&check));
    let expected = match (&condition, &truthy) {
      (Condition::Result(_, kind), _) => {
        let object = match &check {
          Type::Branded(_, scope) => Type::Object(*scope),
          ty => ty.clone(),
        };
        let signatures = self.symbols.signatures_of(&object, *kind)?;
        nodes.push(if signatures.is_empty() { falsy } else { truthy });
        return Some(());
      }
      (Condition::Written(_, conditional), Node::Written(place)) => {
        self.symbols.type_of(place.block, &conditional.extends_type)?
      }
      _ => self.base(&extends)?,
    };
    let is_top = expected.is_any() || expected == Type::Unknown;
    let [loose, target] = [&check, &expected].map(|ty| self.with_arguments(ty, &Type::Any));
    let (loose, target) = (loose?, target?);
    if !is_top && (check.is_any() || !self.symbols.is_assignable(&loose, &target)?) {
      let mut has_both = check.is_any();
      if is_constraint && !expected.is_never() {
        for member in self.symbols.expand(&target) {
          has_both = has_both || self.symbols.is_assignable(&member, &loose) == Some(true);
        }
      }
      if has_both {
        self.follow(truthy, false, nodes)?;
      }
      return self.follow(falsy, is_constraint, nodes);
    }
    if is_top || self.is_always_assignable(&check, &expected) {
      return self.follow(truthy, is_constraint, nodes);
    }
    nodes.push(Node::Condition(condition.into()));
    Some(())
  }

  /// Whether the type after `extends` depends on a type parameter itself. For tuples, their elements also count.
  fn has_open_type(&mut self, condition: &Condition<'a>) -> bool {
    let Condition::Written(place, conditional) = condition else {
      let extends = self.extends(condition);
      return self.is_generic(&extends);
    };
    let types = [&conditional.check_type, &conditional.extends_type].map(|ty| without_parens(ty));
    if let [TsType::TsTupleType(check), TsType::TsTupleType(extends)] = types
      && check.elem_types.len() == extends.elem_types.len()
    {
      let elements = check.elem_types.iter().chain(&extends.elem_types);
      return elements
        .collect::<Vec<_>>()
        .into_iter()
        .any(|element| self.is_generic(&self.written(place.block, &element.ty)));
    }
    let mut names = InferredNames::default();
    names.visit_ts_type(types[1]);
    if !names.names.is_empty() {
      // The names after `infer` get a type.
      return false;
    }
    self.is_generic(&self.written(place.block, types[1]))
  }

  /// The type that a condition selects, if it does not depend on a type parameter.
  fn settled(&mut self, node: Node<'a>) -> Node<'a> {
    let Some(Form::Condition(condition)) = self.form(&node) else {
      return node;
    };
    let mut nodes = vec![];
    let check = self.check(&condition);
    let is_decided = if self.is_distributive(&condition) && self.members(&check).len() != 1 {
      self.distribute(&condition, &check, false, &mut nodes)
    } else {
      self.decide((*condition).clone(), false, &mut nodes)
    };
    match (is_decided, nodes.as_slice()) {
      (None, _) | (_, [Node::Condition(_)]) => node,
      _ if nodes.iter().any(|node| self.is_any(node)) => Node::Known(Type::Any),
      _ => Node::Either(nodes),
    }
  }

  /// The condition that a type is, also if its result is already known.
  fn written_condition(&mut self, node: &Node<'a>) -> Option<Rc<Condition<'a>>> {
    if let Some(Form::Condition(condition)) = self.form(node) {
      return Some(condition);
    }
    let Node::Written(place) = node else { return None };
    match without_parens(place.ty) {
      TsType::TsConditionalType(conditional) => Some(Condition::Written(place.clone(), conditional).into()),
      TsType::TsTypeRef(reference) => {
        let (parent, alias) = self.symbols.type_alias(place.block, &reference.type_name)?;
        let args = reference.type_params.as_deref().map_or(&[][..], |args| &args.params);
        let args = args.iter().map(|ty| Node::Written(Place { ty, ..place.clone() }));
        let args: Vec<_> = args.map(|arg| self.type_of_node(&arg)).collect();
        let scope = match &alias.type_params {
          Some(params) => self.symbols.apply(parent, params, &args),
          None => parent,
        };
        let node = self.written(scope, &alias.type_ann);
        let root = self.root;
        self
          .symbols
          .nested(|symbols| GenericTypes { root, symbols }.written_condition(&node))
      }
      _ => None,
    }
  }

  /// A condition in a branch belongs to the same decision.
  fn follow(&mut self, node: Node<'a>, is_constraint: bool, nodes: &mut Vec<Node<'a>>) -> Option<()> {
    if let Some(condition) = self.written_condition(&node) {
      let check = self.check(&condition);
      if self.is_distributive(&condition) && self.members(&check).len() != 1 {
        return self.distribute(&condition, &check, false, nodes);
      }
      return self.decide((*condition).clone(), is_constraint, nodes);
    }
    nodes.push(node);
    Some(())
  }

  /// The type with another one for all of its type parameters.
  fn with_arguments(&mut self, ty: &Type, argument: &Type) -> Option<Type> {
    self.symbols.without_parameters(ty, |_, _| Some(argument.clone()))
  }

  /// The same for types with parts that TypeScript leaves open.
  fn always_belongs(&mut self, source: &Node<'a>, target: &Node<'a>) -> bool {
    if self.symbols.inference.spend().is_none() {
      return false;
    }
    match self.form(target) {
      Some(Form::Known(Type::Any | Type::Unknown)) => return true,
      Some(Form::Either(nodes)) => {
        return nodes.iter().any(|node| self.always_belongs(source, node));
      }
      _ => {}
    }
    if let Node::Both(nodes) = source {
      // Without its constraint, a type parameter does not hide the other types.
      return nodes.iter().any(|node| self.always_belongs(node, target));
    }
    match self.form(source) {
      Some(Form::Both(nodes) | Form::Narrowed(nodes)) => nodes.iter().any(|node| self.always_belongs(node, target)),
      Some(Form::Condition(condition)) => {
        let node = self.default(&condition);
        self.always_belongs(&node, target)
      }
      Some(Form::Either(nodes)) => nodes.iter().all(|node| self.always_belongs(node, target)),
      Some(Form::Known(ty)) => match self.type_of_node(target) {
        Some(target) => self.is_always_assignable(&ty, &target),
        None => false,
      },
      Some(Form::Parameter(id)) => match self.form(target) {
        Some(Form::Parameter(other)) => id == other,
        Some(Form::Known(ty)) => self.is_always_assignable(&Type::Parameter(id), &ty),
        _ => false,
      },
      _ => false,
    }
  }

  /// Whether a type belongs to another one for all types of their type parameters.
  fn is_always_assignable(&mut self, source: &Type, target: &Type) -> bool {
    let mut names: Vec<Id> = vec![];
    for ty in [source, target] {
      names.extend(self.symbols.parameters_of(ty));
    }
    if names.is_empty() {
      return self.symbols.is_assignable(source, target) == Some(true);
    }
    let is_waiting = |ty: &Type| ty.members().iter().any(|ty| matches!(ty, Type::Waiting(_)));
    if is_waiting(source) || is_waiting(target) {
      // Nothing tells what such a type is.
      return target.has(source) || matches!(target, Type::Any | Type::Unknown);
    }
    // Something without any property in common with other types, everything, and nothing.
    let own = |name: &Id| {
      let position = names.iter().position(|other| other == name).unwrap_or_default();
      Type::Unique(UniqueSymbol::Declared(position + 1))
    };
    let arguments: [&dyn Fn(&Id) -> Type; 3] = [&own, &|_| Type::Unknown, &|_| Type::never()];
    arguments.into_iter().all(|argument| {
      let types = [source, target].map(|ty| self.symbols.without_parameters(ty, |_, name| Some(argument(name))));
      let [Some(source), Some(target)] = types else {
        return false;
      };
      self.symbols.is_assignable(&source, &target) == Some(true)
    })
  }

  /// Whether a branch is the checked type itself, or in the first branch also the other one.
  fn is_checked_type(&mut self, condition: &Condition<'a>, node: &Node<'a>) -> bool {
    match (condition, node) {
      (Condition::Written(own, conditional), Node::Written(place)) => {
        let check = without_parens(&conditional.check_type);
        let ty = without_parens(place.ty);
        let forms = [(own.block, check), (place.block, ty)].map(|(block, ty)| self.form(&self.written(block, ty)));
        let is_same =
          matches!(&forms, [Some(Form::Parameter(first)), Some(Form::Parameter(second))] if first == second);
        is_same || ty.eq_ignore_span(check) && !makes_type(ty)
      }
      (Condition::Selected { .. }, _) => true,
      _ => false,
    }
  }

  /// Whether no value belongs to both types of a condition, as far as their known parts tell.
  fn is_impossible(&mut self, check: &Node<'a>, extends: &Node<'a>) -> bool {
    let mut left = vec![check.clone(), extends.clone()];
    let mut types = vec![];
    while let Some(node) = left.pop() {
      match self.form(&node) {
        Some(Form::Both(nodes) | Form::Narrowed(nodes)) => left.extend(nodes),
        Some(Form::Known(ty)) => types.push(Some(ty)),
        _ => {}
      }
    }
    !types.is_empty() && self.symbols.intersection(types).is_some_and(|ty| ty.is_never())
  }

  fn kinds(&mut self, node: &Node<'a>) -> Kinds {
    if self.symbols.inference.spend().is_none() {
      return Kinds::NONE;
    }
    let root = self.root;
    let kinds = self.symbols.nested(|symbols| {
      let mut types = GenericTypes { root, symbols };
      Some(types.nested_kinds(node))
    });
    kinds.unwrap_or(Kinds::NONE)
  }

  fn nested_kinds(&mut self, node: &Node<'a>) -> Kinds {
    match self.form(node) {
      Some(Form::Access(..) | Form::Parameter(_)) => match self.constraint(node) {
        Some(constraint) => self.kinds(&constraint),
        None => Kinds::NONE,
      },
      Some(Form::Both(nodes)) => self.kinds_of_intersection(&nodes),
      Some(Form::Condition(condition)) => self.kinds_of_condition(&condition),
      Some(Form::Narrowed(nodes)) => self.kinds(&Node::Both(nodes)),
      Some(Form::Either(nodes)) if nodes.iter().any(|node| self.is_any(node)) => self.kinds_of_type(&Type::Any),
      Some(Form::Either(nodes)) => {
        let kinds = nodes.iter().map(|node| self.kinds(node));
        kinds.fold(Kinds::ALL, Kinds::and)
      }
      Some(Form::Known(ty)) => self.kinds_of_type(&ty),
      Some(Form::Text(_)) => match self.base(node) {
        Some(ty) => self.kinds_of_type(&ty),
        None => Kinds::NONE,
      },
      Some(Form::Keys | Form::Opaque) | None => Kinds::NONE,
    }
  }

  fn kinds_of_type(&mut self, ty: &Type) -> Kinds {
    let mut kinds = 0;
    for (index, (target, _)) in TARGETS.iter().enumerate() {
      if self.symbols.is_assignable(ty, &target.ty()) == Some(true) {
        kinds |= 1 << index;
      }
    }
    Kinds(kinds)
  }

  fn kinds_of_condition(&mut self, condition: &Condition<'a>) -> Kinds {
    let settled = self.settled(Node::Condition(Rc::new(condition.clone())));
    if !matches!(settled, Node::Condition(_)) {
      return self.kinds(&settled);
    }
    let check = self.check(condition);
    let extends = self.extends(condition);
    let [truthy, falsy] = self.branches(condition, None);
    let is_always = |types: &mut Self| types.always_belongs(&check, &extends);
    if self.is_never(&falsy) && self.is_checked_type(condition, &truthy) {
      if is_always(self) {
        return self.kinds(&check);
      }
      if self.is_impossible(&check, &extends) {
        return Kinds::ALL;
      }
    } else if self.is_never(&truthy) && self.is_checked_type(condition, &falsy) {
      if is_always(self) {
        return Kinds::ALL;
      }
      if self.is_impossible(&check, &extends) {
        return self.kinds(&falsy);
      }
    }
    let default = self.default(condition);
    let kinds = self.kinds(&default);
    match self.selected(condition) {
      Some(nodes) => kinds.or(self.kinds(&Node::Either(nodes))),
      None => kinds,
    }
  }

  fn kinds_of_intersection(&mut self, nodes: &[Node<'a>]) -> Kinds {
    let mut known = vec![];
    let mut generic = vec![];
    for node in nodes {
      match self.form(node) {
        Some(Form::Known(ty)) => known.push(ty),
        _ => generic.push(node),
      }
    }
    let own = if known.is_empty() {
      None
    } else {
      self.symbols.intersection(known.iter().cloned().map(Some))
    };
    // One of the types is enough.
    let mut kinds = own.map_or(Kinds::NONE, |ty| self.kinds_of_type(&ty));
    for node in &generic {
      kinds = kinds.or(self.kinds(node));
    }
    // The constraints only count together with a type that excludes other ones.
    known.retain(|ty| self.is_limit(ty));
    if known.is_empty() || generic.is_empty() {
      return kinds;
    }
    let mut types = vec![];
    for node in generic {
      let constraint = self.constraint(node).and_then(|node| self.base(&node));
      types.extend(constraint);
    }
    if types.is_empty() {
      return kinds;
    }
    types.extend(known);
    match self.symbols.intersection(types.into_iter().map(Some)) {
      Some(ty) => kinds.or(self.kinds_of_type(&ty)),
      None => kinds,
    }
  }
}

/// Whether TypeScript makes a new type for each type that a program writes like this.
fn makes_type(ty: &TsType) -> bool {
  match without_parens(ty) {
    TsType::TsConditionalType(_)
    | TsType::TsFnOrConstructorType(_)
    | TsType::TsMappedType(_)
    | TsType::TsTypeLit(_) => true,
    TsType::TsArrayType(ty) => makes_type(&ty.elem_type),
    TsType::TsTupleType(ty) => ty.elem_types.iter().any(|element| makes_type(&element.ty)),
    _ => false,
  }
}

/// Whether a type uses a key for something else than the type of a member.
fn uses_key(ty: &TsType, name: &Id) -> bool {
  struct Uses<'n>(&'n Id, bool);

  impl Visit for Uses<'_> {
    fn visit_ts_indexed_access_type(&mut self, access: &TsIndexedAccessType) {
      access.obj_type.visit_with(self);
    }

    fn visit_ts_type_ref(&mut self, reference: &TsTypeRef) {
      self.1 |= reference.type_name.as_ident().is_some_and(|id| id.to_id() == *self.0);
      reference.visit_children_with(self);
    }
  }

  let mut uses = Uses(name, false);
  ty.visit_with(&mut uses);
  uses.1
}
