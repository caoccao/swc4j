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
//! Types that depend on type parameters, e.g. `T extends string ? T : never`. TypeScript keeps such a type as it is, with a
//! constraint that tells which values it can have, and compares it with other types by its parts and by this constraint.
//!
//! Two questions are about these types only: the metadata of a decorator, for which TypeScript asks to which primitive types
//! the declaration of an alias belongs, and the direction in which it compares the arguments of a generic type. All others
//! are about the types with the type arguments.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use swc_atoms::Atom;
use swc_common::EqIgnoreSpan;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::annotations::without_parens;
use super::calls::{InferredNames, uses_any};
use super::declarations::{Comparison, Field, MappedKeys, Property, Relation, Shape, TypeName};
use super::metadata::RuntimeType;
use super::narrowing::FINAL;
use super::relations::{all, any};
use super::signatures::SignatureKind;
use super::substitution::{Depths, WaitingType, WaitingValue};
use super::templates::StringCase;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// More combinations of the members of an intersection count as an object.
const MAX_COMBINATIONS: usize = 25;

/// The steps for all comparisons of a declaration.
const MAX_WORK: usize = 20_000;

/// TypeScript gives up on a condition in itself at this depth.
const MAX_CONDITIONS: usize = 10;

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

/// What a comparison tells about the direction in which TypeScript compares the arguments of a type. See `variances`.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Marks {
  /// Whether only the same argument tells that the types are the same.
  pub is_unmeasurable: bool,
  /// Whether the members also count.
  pub is_unreliable: bool,
}

impl Marks {
  fn add(&mut self, is_unmeasurable: bool) {
    self.is_unmeasurable |= is_unmeasurable;
    self.is_unreliable |= !is_unmeasurable;
  }

  pub fn or(self, other: Self) -> Self {
    Self {
      is_unmeasurable: self.is_unmeasurable || other.is_unmeasurable,
      is_unreliable: self.is_unreliable || other.is_unreliable,
    }
  }
}

/// The types for a type parameter whose variance is not known yet. `Narrow` belongs to `Wide`, and `Other` to nothing.
#[derive(Clone, Copy)]
pub(super) enum Marker {
  Narrow,
  Other,
  Wide,
}

impl Marker {
  const NARROW: &'static str = "\0narrow";
  const WIDE: &'static str = "\0wide";

  fn id(self) -> Id {
    let name = match self {
      Self::Narrow => Self::NARROW,
      Self::Other => "\0other",
      Self::Wide => Self::WIDE,
    };
    (name.into(), Default::default())
  }

  pub fn ty(self) -> Type {
    Type::Parameter(self.id())
  }

  fn is_one(id: &Id) -> bool {
    id.0.starts_with('\0')
  }
}

/// A scope with the types of the type parameters in it.
type ScopeKey = (usize, Vec<(Id, Option<Type>)>);

/// The state of the comparisons of types with type parameters.
#[derive(Default)]
pub(crate) struct OpenComparisons<'a> {
  /// The conditions that are being compared, by their addresses.
  conditions: Vec<usize>,
  /// What the finished comparisons of the current declaration tell.
  compared: HashMap<ComparedNodes, (Option<bool>, Marks)>,
  /// Whether types with type parameters keep them. Otherwise, they are unknown until the type parameters are known.
  pub is_active: bool,
  /// Whether the current comparison has reached the limit for conditions in themselves.
  is_limited: bool,
  /// Whether the current comparison depends on a declaration that is being measured.
  pub is_provisional: bool,
  /// The type parameters that have another type, too, in the first branches of conditions with these scopes.
  implied: HashMap<usize, (Id, Type)>,
  /// The names of the keys in mapped types, with their constraints.
  keys: HashMap<Id, Node<'a>>,
  /// The types of a declaration for one of the markers.
  pub markers: HashSet<Type>,
  /// The marks of the finished comparisons.
  pub marked: HashMap<(Comparison, Relation), Marks>,
  pub marks: Marks,
  /// The numbers of the keys in mapped types without a name for them.
  numbered_keys: HashMap<NodeKey, usize>,
  /// The scope in which the type parameters of the current declaration stand for themselves.
  root: usize,
  /// The scopes for the names after `infer`, by the scope and the address of their condition and the checked type.
  inferred: HashMap<(usize, usize, Option<Type>), usize>,
  /// What the types that the program writes are.
  forms: HashMap<NodeKey, Form<'a>>,
  /// The scopes by the scopes around them and the types of their type parameters.
  scopes: HashMap<ScopeKey, usize>,
  /// How many steps are left.
  work: usize,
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
  Keys(Rc<Node<'a>>),
  Known(Type),
  Mapped(Rc<Mapped<'a>>),
  /// The first type, whose values also belong to the other ones.
  Narrowed(Vec<Node<'a>>),
  /// Nothing tells more about the type.
  Opaque,
  /// An intersection that is not simpler.
  Reduced(Vec<Node<'a>>),
  Written(Place<'a>),
}

/// The same key for the same type, although the types that conditions select are made again and again.
#[derive(Clone, Eq, Hash, PartialEq)]
enum NodeKey {
  Known(Type),
  /// A number that is a part of a type.
  Number(usize),
  /// The kind of the type and its parts.
  Parts(u8, Vec<NodeKey>),
  /// The scope and the address of a type, and the conditions around it.
  Written(usize, usize, Option<Box<NodeKey>>),
}

/// Two types that a comparison is about. The result also depends on the relation, and whether the target is a part of an
/// intersection.
type ComparedNodes = (NodeKey, NodeKey, Relation, bool);

impl Place<'_> {
  fn key(&self) -> NodeKey {
    let implied = self.implied.as_ref().map(|implied| Box::new(implied.key()));
    NodeKey::Written(self.block, super::flow::address(self.ty), implied)
  }
}

impl Implied<'_> {
  fn key(&self) -> NodeKey {
    let check = NodeKey::Number(super::flow::address(self.check));
    let mut parts = vec![check, self.extends.key()];
    parts.extend(self.outer.as_ref().map(|outer| outer.key()));
    NodeKey::Parts(17, parts)
  }
}

impl<'a> Node<'a> {
  fn key(&self) -> NodeKey {
    let list = |nodes: &[Self]| nodes.iter().map(Self::key).collect();
    match self {
      Self::Access(parts) => NodeKey::Parts(0, list(&**parts)),
      Self::Both(nodes) => NodeKey::Parts(1, list(nodes)),
      Self::Condition(condition) => match &**condition {
        Condition::Awaited(check) => NodeKey::Parts(2, vec![check.key()]),
        Condition::Flat(check, depth) => {
          NodeKey::Parts(3, vec![check.key(), NodeKey::Number(depth.unsigned_abs().into())])
        }
        Condition::Result(check, SignatureKind::Call) => NodeKey::Parts(4, vec![check.key()]),
        Condition::Result(check, SignatureKind::Construct) => NodeKey::Parts(5, vec![check.key()]),
        Condition::Selected {
          check,
          extends,
          is_extract,
        } => NodeKey::Parts(6 + u8::from(*is_extract), vec![check.key(), extends.key()]),
        Condition::Written(place, _) => NodeKey::Parts(8, vec![place.key()]),
      },
      Self::Either(nodes) => NodeKey::Parts(9, list(nodes)),
      Self::Keys(node) => NodeKey::Parts(10, vec![node.key()]),
      Self::Known(ty) => NodeKey::Known(ty.clone()),
      Self::Mapped(mapped) => {
        let flags = usize::from(mapped.is_renamed) * 3 + mapped.is_optional.map_or(0, |flag| 1 + usize::from(flag));
        let mut parts = vec![NodeKey::Number(flags), mapped.keys.key()];
        parts.push(match &mapped.value {
          MappedValue::Member(node) => NodeKey::Parts(12, vec![node.key()]),
          MappedValue::Same(node) => NodeKey::Parts(13, vec![node.key()]),
          MappedValue::Written(block, ty) => NodeKey::Written(*block, super::flow::address(*ty), None),
        });
        parts.extend(mapped.source.as_ref().map(Self::key));
        NodeKey::Parts(11, parts)
      }
      Self::Narrowed(nodes) => NodeKey::Parts(14, list(nodes)),
      Self::Opaque => NodeKey::Parts(15, vec![]),
      Self::Reduced(nodes) => NodeKey::Parts(16, list(nodes)),
      Self::Written(place) => place.key(),
    }
  }
}

#[derive(Clone)]
enum Condition<'a> {
  /// `Awaited<T>`.
  Awaited(Node<'a>),
  /// `FlatArray<T, D>` for a depth that takes elements of the array.
  Flat(Node<'a>, i8),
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
#[derive(Clone)]
enum Form<'a> {
  Access(Node<'a>, Node<'a>),
  /// `Uppercase<T>` and the like.
  Case(StringCase, Node<'a>),
  Both(Vec<Node<'a>>),
  Condition(Rc<Condition<'a>>),
  Either(Vec<Node<'a>>),
  /// The type `keyof T`.
  Keys(Node<'a>),
  /// It does not depend on a type parameter, or only its parts do.
  Known(Type),
  /// The type `{ [P in K]: V }` with unknown keys.
  Mapped(Rc<Mapped<'a>>),
  /// A type in the branch of a condition about it, which has all of these types. The first one is the type itself.
  Narrowed(Vec<Node<'a>>),
  Opaque,
  Parameter(Id),
  /// A string with texts around the ones of other types.
  Text(Vec<Atom>, Vec<Node<'a>>),
}

/// The type `{ [P in K]: V }`, e.g. of `Partial<T>`.
struct Mapped<'a> {
  /// Whether the names of the members are not only some of the keys.
  is_renamed: bool,
  /// Whether the members are optional. The result is none if they are like the ones of the source.
  is_optional: Option<bool>,
  keys: Node<'a>,
  /// The type whose members this one copies.
  source: Option<Node<'a>>,
  value: MappedValue<'a>,
}

#[derive(Clone)]
enum MappedValue<'a> {
  /// The member of another type with the same key.
  Member(Node<'a>),
  /// The same type for each key.
  Same(Node<'a>),
  Written(usize, &'a TsMappedType),
}

/// What the branches of a condition know about the names after `infer`.
#[derive(Clone, Copy)]
enum Inferred<'t> {
  /// They stand for themselves, or for the names of another condition in the same order.
  Names(Option<&'t [Id]>),
  /// The checked type tells what they are, if it is known.
  Types(Option<&'t Type>),
}

/// Whether one of several rules applies. Without one, an unknown rule still could.
#[derive(Default)]
struct Answer {
  is_unknown: bool,
}

impl Answer {
  fn is_accepted(&mut self, result: Option<bool>) -> bool {
    self.is_unknown |= result.is_none();
    result == Some(true)
  }

  fn rejected(self) -> Option<bool> {
    (!self.is_unknown).then_some(false)
  }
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

  /// Compare types that depend on type parameters. `root` is the scope in which these stand for themselves.
  pub(super) fn with_open_types<T>(&mut self, root: usize, compare: impl FnOnce(&mut Self) -> T) -> T {
    let open = &mut self.inference.open;
    if !open.is_active {
      open.compared.clear();
      open.forms.clear();
      open.work = MAX_WORK;
    }
    let outer = (
      std::mem::replace(&mut open.is_active, true),
      std::mem::replace(&mut open.root, root),
    );
    let result = compare(self);
    (self.inference.open.is_active, self.inference.open.root) = outer;
    result
  }

  /// Whether a type depends on a type parameter, and not only its parts.
  pub(super) fn is_open(&mut self, ty: &Type) -> bool {
    ty.members().iter().any(|ty| match ty {
      Type::Mapping(mapping) => self.is_open(&mapping.1),
      Type::Limited(..) | Type::Parameter(_) | Type::Spread(_) | Type::Waiting(_) => true,
      Type::Branded(ty, _) | Type::Opaque(ty) => self.is_open(ty),
      Type::Template(template) => template.1.iter().any(|ty| self.is_open(ty)),
      _ => false,
    })
  }

  /// Whether a value of the first type is one of the second type, if one of them depends on a type parameter.
  pub(super) fn compare_open_types(&mut self, source: &Type, target: &Type) -> Option<bool> {
    let [source_node, target_node] = [source, target].map(|ty| Node::Known(ty.clone()));
    if let (Type::Waiting(first), Type::Waiting(second)) = (source, target) {
      let is_part = self.inference.is_target_part;
      return self.compared(Comparison::Waiting(*first, *second, is_part), |symbols| {
        OpenTypes { symbols }.related(&source_node, &target_node)
      });
    }
    OpenTypes { symbols: self }.related(&source_node, &target_node)
  }

  /// Remember that the arguments of the current declaration do not tell everything about a type.
  pub(super) fn mark(&mut self, ty: &Type, is_unmeasurable: bool) {
    if self.parameters_of(ty).iter().any(Marker::is_one) {
      self.inference.open.marks.add(is_unmeasurable);
    }
  }

  /// In the first branch of `T extends U ? X : Y`, each `T` in a part of `X` is also a `U`.
  pub(super) fn implied_type(&mut self, mut block: usize, ty: Type) -> Type {
    if self.inference.open.implied.is_empty() || !matches!(ty, Type::Parameter(_)) {
      return ty;
    }
    let mut limits = vec![];
    loop {
      if let Some((name, limit)) = self.inference.open.implied.get(&block)
        && ty.as_parameter() == Some(name)
      {
        limits.push(limit.clone());
      }
      match self.parent_block(block) {
        Some(parent) => block = parent,
        None => break,
      }
    }
    for limit in limits {
      if limit != Type::Unknown && !limit.is_any() {
        return self.waiting_value(WaitingValue::Intersection(ty, limit));
      }
    }
    ty
  }

  /// The type of all values that belong to several types, one of which depends on a type parameter.
  pub(super) fn open_intersection(&mut self, types: Vec<Type>) -> Option<Type> {
    let nodes = types.into_iter().map(Node::Known).collect();
    let mut types = OpenTypes { symbols: self };
    let form = types.intersect(nodes);
    types.type_of_form(&form)
  }

  /// The type of an annotation with its type parameters, also in intersections such as `T & { a: 1 }`. There is no result if
  /// another part depends on them.
  pub(super) fn open_target(&mut self, scope: usize, annotation: &'a TsType) -> Option<Type> {
    let ty = self.open_type(scope, annotation)?;
    self.is_matchable(&ty).then_some(ty)
  }

  /// The type of an annotation, in which each part that depends on type parameters stands for itself.
  pub(super) fn open_type(&mut self, scope: usize, annotation: &'a TsType) -> Option<Type> {
    // The parts of the type are unknown in the scope itself.
    let key = (scope, vec![(("\0open".into(), Default::default()), None)]);
    let block = match self.inference.open.scopes.get(&key) {
      Some(block) => *block,
      None => {
        let block = self.type_scope(scope);
        self.inference.open.scopes.insert(key, block);
        block
      }
    };
    self.with_open_types(scope, |symbols| symbols.type_of(block, annotation))
  }

  fn is_matchable(&mut self, ty: &Type) -> bool {
    ty.members().iter().all(|ty| match self.waited_value(ty) {
      Some(WaitingValue::Both(types)) => types.iter().all(|ty| self.is_matchable(ty)),
      Some(WaitingValue::Awaited(ty)) => self.is_matchable(&ty),
      Some(WaitingValue::Uninferred(_)) => true,
      Some(_) => false,
      None => !matches!(ty, Type::Waiting(_)) || self.is_member_of_parameter(ty),
    })
  }

  /// Whether a type is a member of a type parameter, e.g. `T[0]`. Its value tells nothing about the type parameter.
  pub(super) fn is_member_of_parameter(&mut self, ty: &Type) -> bool {
    let Type::Waiting(index) = ty else { return false };
    let WaitingType::Annotation(block, TsType::TsIndexedAccessType(access)) = self.inference.waiting[*index] else {
      return false;
    };
    matches!(self.type_of(block, &access.obj_type), Some(Type::Parameter(_)))
      && self.parameters_in(block, &*access.index_type).is_empty()
  }

  /// The type of the place for an argument. Next to other types, a type parameter asks for nothing. `has_parameters` tells that
  /// the result has it, too.
  pub(super) fn place_type(&mut self, scope: usize, annotation: &'a TsType, has_parameters: bool) -> Option<Type> {
    if let Some(ty) = self.type_of(scope, annotation) {
      return Some(ty);
    }
    let target = self.open_target(scope, annotation)?;
    let members = target.members().iter().map(|ty| match self.waited_value(ty) {
      Some(WaitingValue::Both(types)) => {
        let types = types.into_iter().map(|ty| self.without_barrier(ty));
        let (mut names, others): (Vec<_>, Vec<_>) = types.partition(|ty| matches!(ty, Type::Parameter(_)));
        // `T & NoInfer<T>` is the same place as `T`.
        names.dedup();
        if others.is_empty() && names.len() == 1 {
          return names.pop();
        }
        let limit = self.intersection(others.into_iter().map(Some))?;
        let is_object = matches!(
          limit,
          Type::Function(_) | Type::Library(_) | Type::NonPrimitive | Type::Object(_)
        );
        match names.as_slice() {
          [name] if has_parameters && is_object => Some(Type::Branded(name.clone().into(), self.object_of(&limit)?)),
          _ => Some(limit),
        }
      }
      _ => Some(ty.clone()),
    });
    Type::union(members.collect::<Vec<_>>())
  }

  /// The type of all values that a type can have, whatever its type parameters are.
  pub(super) fn base_constraint(&mut self, ty: &Type) -> Option<Type> {
    let node = Node::Known(ty.clone());
    let root = self.inference.open.root;
    self.with_open_types(root, |symbols| OpenTypes { symbols }.base(&node))
  }

  /// The constructor of a type that depends on type parameters. Only a primitive type counts.
  pub(super) fn generic_runtime_type(&mut self, block: usize, ty: &'a TsType) -> Option<RuntimeType> {
    self.request(|symbols| {
      // The parts of the type are unknown in the scope itself.
      let block = symbols.type_scope(block);
      symbols.with_open_types(block, |symbols| {
        let mut types = OpenTypes { symbols };
        let node = types.written(block, ty);
        let node = types.settled(node);
        if types.is_top(&node) {
          return Some(RuntimeType::Object);
        }
        let mut targets = TARGETS.iter();
        let is_member =
          |types: &mut OpenTypes<'_, 'a>, target: Target| types.related(&node, &Node::Known(target.ty())) == Some(true);
        if let Some((_, ty)) = targets.find(|(target, _)| is_member(&mut types, *target)) {
          return Some(*ty);
        }
        // Only the parts of a type such as `T[]` depend on the type parameters.
        let known = match types.form(&node)? {
          Form::Known(ty) => types.symbols.runtime_members(&ty)?,
          _ => return None,
        };
        Some(super::metadata::common(known)).filter(|ty| !ty.is_primitive())
      })
    })
  }
}

/// Reads types with type parameters. The ones without a type argument stand for themselves.
struct OpenTypes<'s, 'a> {
  symbols: &'s mut Symbols<'a>,
}

impl<'a> OpenTypes<'_, 'a> {
  fn written(&self, block: usize, ty: &'a TsType) -> Node<'a> {
    let implied = None;
    Node::Written(Place { block, implied, ty })
  }

  /// Count a step. A type that is too complex is unknown.
  fn spend(&mut self) -> Option<()> {
    let work = &mut self.symbols.inference.open.work;
    *work = work.checked_sub(1)?;
    Some(())
  }

  fn form(&mut self, node: &Node<'a>) -> Option<Form<'a>> {
    self
      .symbols
      .nested(|symbols| Some(OpenTypes { symbols }.nested_form(node)))
  }

  fn nested_form(&mut self, node: &Node<'a>) -> Form<'a> {
    match node {
      Node::Access(parts) => Form::Access(parts[0].clone(), parts[1].clone()),
      Node::Both(nodes) => self.known_form(node, |types| types.intersect(nodes.clone())),
      Node::Condition(condition) => Form::Condition(condition.clone()),
      Node::Either(nodes) => Form::Either(nodes.clone()),
      Node::Keys(object) => self.known_form(node, |types| types.keys_of(object)),
      Node::Known(ty) => self.form_of_type(ty),
      Node::Mapped(mapped) => Form::Mapped(mapped.clone()),
      Node::Narrowed(nodes) => Form::Narrowed(nodes.clone()),
      Node::Opaque => Form::Opaque,
      Node::Reduced(nodes) => Form::Both(nodes.clone()),
      Node::Written(place) => self.known_form(node, |types| types.form_of_place(place).unwrap_or(Form::Opaque)),
    }
  }

  /// The form of a type that takes some work. It is the same for all comparisons.
  fn known_form(&mut self, node: &Node<'a>, read: impl FnOnce(&mut Self) -> Form<'a>) -> Form<'a> {
    let key = node.key();
    if let Some(form) = self.symbols.inference.open.forms.get(&key) {
      return form.clone();
    }
    if self.spend().is_none() {
      return Form::Opaque;
    }
    let relation = std::mem::take(&mut self.symbols.inference.relation);
    let form = read(self);
    self.symbols.inference.relation = relation;
    let is_complete = self.symbols.inference.open.work > 0 && !self.symbols.inference.has_limits();
    if is_complete && !matches!(form, Form::Opaque) {
      self.symbols.inference.open.forms.insert(key, form.clone());
    }
    form
  }

  /// The type without another one that waits for the same annotation.
  fn form_of_annotation(&mut self, block: usize, ty: &'a TsType) -> Option<Form<'a>> {
    let known = self.symbols.type_of(block, ty)?;
    let is_same = |waiting: &WaitingType| matches!(waiting, WaitingType::Annotation(scope, other) if *scope == block && std::ptr::eq(*other, ty));
    match &known {
      Type::Waiting(index) if is_same(&self.symbols.inference.waiting[*index]) => None,
      known => Some(self.form_of_type(known)),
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
      Type::Limited(id, literal) => {
        // The values that are left also belong to `{}`, or to the other nullish type.
        let other = if *literal == Literal::Null {
          Literal::Undefined
        } else {
          Literal::Null
        };
        let empty = Type::Object(self.symbols.empty_object());
        match Type::union([Some(empty), Some(Type::fixed(other))]) {
          Some(ty) => self.intersect(vec![Node::Known(Type::Parameter(id.clone())), Node::Known(ty)]),
          None => Form::Opaque,
        }
      }
      Type::Opaque(ty) => self.form_of_type(ty),
      Type::Parameter(id) => Form::Parameter(id.clone()),
      Type::Template(template) if !self.symbols.parameters_of(ty).is_empty() => Form::Text(
        template.0.clone(),
        template.1.iter().cloned().map(Node::Known).collect(),
      ),
      Type::Union(_) if !self.symbols.is_open(ty) => Form::Known(ty.clone()),
      Type::Union(types) => Form::Either(types.iter().cloned().map(Node::Known).collect()),
      Type::Waiting(index) => match self.symbols.inference.waiting[*index].clone() {
        WaitingType::Annotation(block, annotation) => {
          let node = self.written(block, annotation);
          self.form(&node).unwrap_or(Form::Opaque)
        }
        WaitingType::Value(WaitingValue::Accessed(object, key)) => Form::Access(Node::Known(object), Node::Known(key)),
        WaitingType::Value(WaitingValue::Awaited(ty)) => Form::Condition(Condition::Awaited(Node::Known(ty)).into()),
        WaitingType::Value(WaitingValue::Intersection(first, second)) => {
          Form::Narrowed(vec![Node::Known(first), Node::Known(second)])
        }
        WaitingType::Value(WaitingValue::Both(types)) => self.intersect(types.into_iter().map(Node::Known).collect()),
        WaitingType::Value(WaitingValue::Uninferred(ty)) => {
          Form::Narrowed(vec![Node::Known(ty), Node::Known(Type::Unknown)])
        }
        WaitingType::Value(WaitingValue::Keys(ty)) => self.keys_of(&Node::Known(ty)),
        WaitingType::Value(WaitingValue::Flat(ty, Depths::Known(depths))) => self.flat(&Node::Known(ty), &depths),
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
      let limit = match limits.len() {
        1 => limits.remove(0),
        _ => Node::Both(limits),
      };
      return Some(self.narrowed(&own, &limit));
    }
    let block = place.block;
    if !self.symbols.is_symbolic(block, ty) {
      return self.form_of_annotation(block, ty);
    }
    let part = |ty: &'a TsType| Node::Written(Place { ty, ..place.clone() });
    match ty {
      TsType::TsConditionalType(conditional) => {
        let place = Place { ty, ..place.clone() };
        Some(self.resolved(Condition::Written(place, conditional)))
      }
      TsType::TsIndexedAccessType(access) => {
        let (object, key) = (part(&access.obj_type), part(&access.index_type));
        if !self.is_generic(&object) && !self.is_generic(&key) {
          let (object, key) = (self.known(&object)?, self.known(&key)?);
          let ty = self.symbols.accessed_type(&object, &key)?;
          return Some(self.form_of_type(&ty));
        }
        Some(Form::Access(object, key))
      }
      TsType::TsLitType(TsLitType {
        lit: TsLit::Tpl(template),
        ..
      }) => {
        let nodes: Vec<_> = template.types.iter().map(|ty| part(ty)).collect();
        let is_never = nodes.iter().any(|node| self.is_never(node));
        let texts = template
          .quasis
          .iter()
          .map(|text| Some(text.cooked.as_ref()?.as_str()?.into()));
        let texts = texts.collect::<Option<Vec<_>>>()?;
        Some(if is_never {
          Form::Known(Type::never())
        } else {
          Form::Text(texts, nodes)
        })
      }
      TsType::TsMappedType(mapped) => {
        let place = Place { ty, ..place.clone() };
        self.mapped(&place, mapped)
      }
      TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::KeyOf => {
        Some(self.keys_of(&part(&operator.type_ann)))
      }
      TsType::TsTypeRef(reference) => self.form_of_reference(place, reference),
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(intersection)) => {
        Some(self.intersect(intersection.types.iter().map(|ty| part(ty)).collect()))
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        Some(Form::Either(union.types.iter().map(|ty| part(ty)).collect()))
      }
      ty => self.form_of_annotation(block, ty),
    }
  }

  /// The type in the true branch of a condition about it. TypeScript remembers both types of a type parameter.
  fn narrowed(&mut self, own: &Node<'a>, limit: &Node<'a>) -> Form<'a> {
    let is_variable = matches!(self.form(own), Some(Form::Access(..) | Form::Parameter(_)));
    if !(is_variable && self.is_generic(limit))
      && (self.is_top(limit) || self.related_as(Relation::Restrictive, own, limit) == Some(true))
    {
      return self.form(own).unwrap_or(Form::Opaque);
    }
    let nodes = vec![own.clone(), limit.clone()];
    if is_variable {
      Form::Narrowed(nodes)
    } else {
      self.intersect(nodes)
    }
  }

  /// The type `keyof T`. A key of a union belongs to each member, and one of an intersection to any of them.
  fn keys_of(&mut self, node: &Node<'a>) -> Form<'a> {
    let keys = |types: &mut Self, node: &Node<'a>| {
      let form = types.keys_of(node);
      types.node_of(form)
    };
    match self.form(node) {
      Some(Form::Both(nodes)) if !nodes.iter().any(|node| self.is_empty(node)) => {
        let nodes = nodes.iter().map(|node| keys(self, node)).collect();
        self.unite(nodes)
      }
      Some(Form::Either(nodes)) => {
        let nodes = nodes.iter().map(|node| keys(self, node)).collect();
        self.intersect(nodes)
      }
      Some(Form::Known(ty)) => match self.symbols.keys_type(&ty) {
        Some(ty) => self.form_of_type(&ty),
        None => Form::Opaque,
      },
      Some(Form::Mapped(mapped)) if !mapped.is_renamed => self.form(&mapped.keys).unwrap_or(Form::Opaque),
      Some(Form::Narrowed(nodes)) if self.is_top(&nodes[1]) => self.keys_of(&nodes[0]),
      None | Some(Form::Opaque) => Form::Opaque,
      _ => Form::Keys(node.clone()),
    }
  }

  /// The union of some types, of which one can depend on type parameters.
  fn unite(&mut self, nodes: Vec<Node<'a>>) -> Form<'a> {
    let mut members: Vec<Node<'a>> = vec![];
    for node in nodes.iter().flat_map(|node| self.members(node)).collect::<Vec<_>>() {
      if !members.iter().any(|member| self.is_same(member, &node) == Some(true)) {
        members.push(node);
      }
    }
    let nodes = members;
    for top in [Type::Any, Type::Unknown] {
      if nodes.iter().any(|node| matches!(node, Node::Known(ty) if *ty == top)) {
        return Form::Known(top);
      }
    }
    let known = nodes.iter().map(|node| match node {
      Node::Known(ty) if !self.symbols.is_open(ty) => Some(ty.clone()),
      _ => None,
    });
    match Type::union(known.collect::<Vec<_>>()) {
      Some(ty) => Form::Known(ty),
      None if nodes.len() == 1 => self.form(&nodes[0]).unwrap_or(Form::Opaque),
      None => Form::Either(nodes),
    }
  }

  fn is_empty(&mut self, node: &Node<'a>) -> bool {
    matches!(self.form(node), Some(Form::Known(Type::Object(scope))) if self.symbols.is_anonymous_empty_object(scope))
  }

  /// The type `{ [P in K]: V }`.
  fn mapped(&mut self, place: &Place<'a>, mapped: &'a TsMappedType) -> Option<Form<'a>> {
    let constraint = without_parens(mapped.type_param.constraint.as_deref()?);
    let part = |ty: &'a TsType| Node::Written(Place { ty, ..place.clone() });
    let keys = part(constraint);
    let source = match constraint {
      TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::KeyOf => Some(part(&operator.type_ann)),
      _ => match self.form(&keys) {
        Some(Form::Parameter(_)) => self.constraint(&keys).and_then(|node| match self.form(&node) {
          Some(Form::Keys(source)) => Some(source),
          _ => None,
        }),
        _ => None,
      },
    };
    let name = mapped.type_param.name.to_id();
    // `as P` changes nothing.
    let is_renamed = mapped
      .name_type
      .as_deref()
      .is_some_and(|ty| super::annotations::type_name(without_parens(ty)) != Some(name));
    let form = Mapped {
      is_optional: mapped.optional.map(|optional| optional != TruePlusMinus::Minus),
      is_renamed,
      keys,
      source,
      value: MappedValue::Written(place.block, mapped),
    };
    Some(Form::Mapped(form.into()))
  }

  /// The type of a mapped type for a key.
  fn mapped_member(&mut self, mapped: &Mapped<'a>, key: &Node<'a>) -> Option<Node<'a>> {
    let value = match &mapped.value {
      MappedValue::Member(object) => Node::Access(Rc::new([object.clone(), key.clone()])),
      MappedValue::Same(ty) => ty.clone(),
      MappedValue::Written(block, mapped) => return self.mapped_value(*block, mapped, key),
    };
    Some(if mapped.is_optional == Some(true) {
      Node::Either(vec![value, Node::Known(Type::fixed(Literal::Undefined))])
    } else {
      value
    })
  }

  /// The object that a mapped type is, if its keys are known. The ones of a type parameter are the ones of its constraint.
  fn mapped_object(&mut self, mapped: &Mapped<'a>) -> Option<Type> {
    if mapped.is_renamed {
      return None;
    }
    // Nothing tells which members a type without a constraint has.
    let base = |source: &Node<'a>| (source.clone(), self.base(source).unwrap_or(Type::Unknown));
    let source = mapped.source.as_ref().map(base);
    let keys = match &source {
      Some((_, base)) if self.is_generic(&mapped.keys) => self.symbols.keys_type(base)?,
      _ => self.known(&mapped.keys)?,
    };
    let mut shape = Shape {
      mapped: Some(MappedKeys::Known(keys.clone())),
      ..Shape::object()
    };
    for key in self.symbols.expand(&keys) {
      let ty = self.mapped_member(mapped, &Node::Known(key.clone()))?;
      let mut ty = self.type_of_node(&ty)?;
      let mut is_optional = mapped.is_optional == Some(true);
      if let (None, Some((_, Type::Object(scope))), Type::Literal(value, _)) = (mapped.is_optional, &source, &key)
        && let Some(name) = value.name()
      {
        is_optional = self.symbols.is_optional(*scope, &name);
      }
      if is_optional {
        ty = Type::optional(Some(ty))?;
      }
      if let Some(name) = shape.insert_key(&key, Field::Known(Some(ty)))?
        && is_optional
      {
        shape.optionals.insert(name);
      }
    }
    Some(self.symbols.shape(shape))
  }

  /// A type that depends on no type parameter itself.
  fn known(&mut self, node: &Node<'a>) -> Option<Type> {
    match self.form(node)? {
      Form::Known(ty) => Some(ty),
      Form::Mapped(mapped) => self.mapped_object(&mapped),
      form => {
        let ty = self.type_of_form(&form)?;
        (!self.symbols.is_open(&ty)).then_some(ty)
      }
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
        scope = self.scope_of_alias(parent, params, args);
      }
      let node = self.written(scope, &alias.type_ann);
      return self.form(&node);
    }
    let name = reference.type_name.as_ident()?;
    if !self.symbols.is_unresolved(name) || !self.symbols.is_global_type(block, &name.sym) {
      return self.form_of_annotation(block, without_parens(place.ty));
    }
    let args: Vec<_> = args.into_iter().map(Node::Written).collect();
    let copy = |source: &Node<'a>, is_optional: Option<bool>| {
      Some(Form::Mapped(Rc::new(Mapped {
        is_optional,
        is_renamed: false,
        keys: Node::Keys(source.clone().into()),
        source: Some(source.clone()),
        value: MappedValue::Member(source.clone()),
      })))
    };
    let picked = |source: &Node<'a>, keys: Node<'a>| {
      Some(Form::Mapped(Rc::new(Mapped {
        is_optional: None,
        is_renamed: false,
        keys,
        source: Some(source.clone()),
        value: MappedValue::Member(source.clone()),
      })))
    };
    match (name.sym.as_str(), args.as_slice()) {
      ("Awaited", [ty]) => Some(self.resolved(Condition::Awaited(ty.clone()))),
      (name @ ("Capitalize" | "Lowercase" | "Uncapitalize" | "Uppercase"), [ty]) => {
        let is_never = self.is_never(ty);
        Some(if is_never {
          Form::Known(Type::never())
        } else {
          Form::Case(StringCase::new(name)?, ty.clone())
        })
      }
      ("Exclude" | "Extract", [check, extends]) => {
        let condition = Condition::Selected {
          check: check.clone(),
          extends: extends.clone(),
          is_extract: name.sym == "Extract",
        };
        Some(self.resolved(condition))
      }
      ("FlatArray", [ty, depth]) => {
        let depth = self.known(depth)?;
        Some(self.flat(ty, &super::library::depths(&depth)?))
      }
      ("InstanceType", [ty]) => {
        let condition = Condition::Result(ty.clone(), SignatureKind::Construct);
        Some(self.resolved(condition))
      }
      ("NoInfer", [ty]) => Some(Form::Narrowed(vec![ty.clone(), Node::Known(Type::Unknown)])),
      ("NonNullable", [ty]) => {
        let empty = Type::Object(self.symbols.empty_object());
        Some(self.intersect(vec![ty.clone(), Node::Known(empty)]))
      }
      ("ReturnType", [ty]) => {
        let condition = Condition::Result(ty.clone(), SignatureKind::Call);
        Some(self.resolved(condition))
      }
      ("Omit", [ty, excluded]) => {
        let condition = Condition::Selected {
          check: Node::Keys(ty.clone().into()),
          extends: excluded.clone(),
          is_extract: false,
        };
        picked(ty, Node::Condition(condition.into()))
      }
      ("Partial", [ty]) => copy(ty, Some(true)),
      ("Pick", [ty, keys]) => picked(ty, keys.clone()),
      ("Readonly", [ty]) => copy(ty, None),
      ("Record", [keys, ty]) => Some(Form::Mapped(Rc::new(Mapped {
        is_optional: None,
        is_renamed: false,
        keys: keys.clone(),
        source: None,
        value: MappedValue::Same(ty.clone()),
      }))),
      ("Required", [ty]) => copy(ty, Some(false)),
      _ => self.form_of_annotation(block, without_parens(place.ty)),
    }
  }

  /// The type `FlatArray<T, D>` for the possible depths.
  fn flat(&mut self, node: &Node<'a>, depths: &[i8]) -> Form<'a> {
    let nodes = depths.iter().map(|depth| match depth {
      0.. => Node::Condition(Condition::Flat(node.clone(), *depth).into()),
      _ => node.clone(),
    });
    let nodes = nodes.collect();
    self.unite(nodes)
  }

  /// The type for the scope of an alias. A part that depends on a type parameter stays what the program writes.
  fn type_of_node(&mut self, node: &Node<'a>) -> Option<Type> {
    match node {
      Node::Known(ty) => Some(ty.clone()),
      Node::Written(place) => {
        if place.implied.is_some() {
          let form = self.form(node);
          if let Some(form @ (Form::Both(_) | Form::Narrowed(_) | Form::Known(_))) = &form {
            return self.type_of_form(form);
          }
        }
        self.symbols.annotated_type(place.block, place.ty)
      }
      node => {
        let form = self.form(node)?;
        self.type_of_form(&form)
      }
    }
  }

  /// The type of the values that belong to all of these types. TypeScript only keeps it as an intersection if a type
  /// parameter is left whose constraint tells nothing about the other types.
  fn intersect(&mut self, nodes: Vec<Node<'a>>) -> Form<'a> {
    self.intersection(nodes, false)
  }

  /// `is_constraint` tells that the constraints of type parameters do not simplify the result.
  fn intersection(&mut self, nodes: Vec<Node<'a>>, is_constraint: bool) -> Form<'a> {
    // The constraints count for the type itself, whatever compares it.
    let relation = std::mem::take(&mut self.symbols.inference.relation);
    let form = self.all_of(nodes, is_constraint);
    self.symbols.inference.relation = relation;
    form
  }

  fn all_of(&mut self, nodes: Vec<Node<'a>>, is_constraint: bool) -> Form<'a> {
    // Each combination of the members of unions is a type of its own.
    let mut combinations: Vec<Vec<Node<'a>>> = vec![vec![]];
    for node in nodes {
      let (node, form) = match self.form(&node) {
        // An intersection keeps `NoInfer<T>`.
        Some(Form::Narrowed(nodes)) if !self.is_top(&nodes[1]) => {
          let form = self.intersect(nodes);
          (self.node_of(form.clone()), Some(form))
        }
        form => (node, form),
      };
      let members = match form {
        Some(Form::Both(nodes)) => {
          combinations
            .iter_mut()
            .for_each(|combination| combination.extend(nodes.clone()));
          continue;
        }
        Some(Form::Either(_) | Form::Known(_)) => self.members(&node),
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
      1 => self.reduced_intersection(combinations.remove(0), is_constraint),
      _ => {
        let nodes = combinations.into_iter().map(|combination| {
          let form = self.reduced_intersection(combination, is_constraint);
          self.node_of(form)
        });
        let nodes = nodes.collect();
        self.unite(nodes)
      }
    }
  }

  fn node_of(&self, form: Form<'a>) -> Node<'a> {
    match form {
      Form::Access(object, key) => Node::Access(Rc::new([object, key])),
      Form::Both(nodes) => Node::Reduced(nodes),
      Form::Narrowed(nodes) => Node::Narrowed(nodes),
      Form::Condition(condition) => Node::Condition(condition),
      Form::Either(nodes) => Node::Either(nodes),
      Form::Keys(node) => Node::Keys(node.into()),
      Form::Known(ty) => Node::Known(ty),
      Form::Mapped(mapped) => Node::Mapped(mapped),
      Form::Parameter(id) => Node::Known(Type::Parameter(id)),
      _ => Node::Opaque,
    }
  }

  /// The type for the rest of the program, if it can have one.
  fn type_of_form(&mut self, form: &Form<'a>) -> Option<Type> {
    match form {
      Form::Access(object, key) => {
        let (object, key) = (self.type_of_node(object)?, self.type_of_node(key)?);
        Some(self.symbols.waiting_value(WaitingValue::Accessed(object, key)))
      }
      Form::Narrowed(nodes) if self.is_top(&nodes[1]) => {
        let ty = self.type_of_node(&nodes[0])?;
        Some(self.symbols.waiting_value(WaitingValue::Uninferred(ty)))
      }
      Form::Both(nodes) | Form::Narrowed(nodes) => {
        let types = nodes.iter().map(|node| self.type_of_node(node));
        let types = types.collect::<Option<Vec<_>>>()?;
        Some(self.symbols.waiting_value(match (form, types.as_slice()) {
          (Form::Narrowed(_), [ty, limit]) => WaitingValue::Intersection(ty.clone(), limit.clone()),
          _ => WaitingValue::Both(types),
        }))
      }
      Form::Condition(condition) => match &**condition {
        Condition::Written(place, _) => self.type_of_node(&Node::Written(place.clone())),
        _ => None,
      },
      Form::Either(nodes) => {
        let types: Vec<_> = nodes.iter().map(|node| self.type_of_node(node)).collect();
        Type::union(types)
      }
      Form::Keys(node) => {
        let ty = self.type_of_node(node)?;
        Some(self.symbols.waiting_value(WaitingValue::Keys(ty)))
      }
      Form::Known(ty) => Some(ty.clone()),
      Form::Parameter(id) => Some(Type::Parameter(id.clone())),
      Form::Case(..) | Form::Mapped(_) | Form::Opaque | Form::Text(..) => None,
    }
  }

  fn reduced_intersection(&mut self, nodes: Vec<Node<'a>>, is_constraint: bool) -> Form<'a> {
    let mut known = vec![];
    let mut generic: Vec<Node<'a>> = vec![];
    for node in nodes {
      match self.form(&node) {
        Some(Form::Known(Type::Unknown)) => {}
        Some(Form::Known(ty)) => known.push(Some(ty)),
        _ => {
          if !generic.iter().any(|other| self.is_same(other, &node) == Some(true)) {
            generic.push(node);
          }
        }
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
      && !is_constraint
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
      Some(Form::Mapped(mapped)) => self.is_generic(&mapped.keys),
      Some(Form::Case(_, node)) => self.is_generic(&node),
      Some(Form::Text(_, nodes)) => nodes.iter().any(|node| self.is_generic(node)),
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
      Form::Access(object, key) => self.constraint_of_access(&object, &key),
      Form::Condition(condition) => match self.selected(&condition) {
        Some(nodes) => Some(Node::Either(nodes)),
        None => Some(self.default(&condition)),
      },
      Form::Parameter(_) if self.symbols.inference.relation == Relation::Restrictive => None,
      Form::Parameter(id) if id == Marker::Narrow.id() => Some(Node::Known(Marker::Wide.ty())),
      Form::Parameter(id) => {
        // As a constraint, `any` is the same as `unknown`.
        let node = self.declared_constraint(&id)?;
        let is_any = self.is_any(&node);
        Some(if is_any { Node::Known(Type::Unknown) } else { node })
      }
      _ => self.base(node).map(Node::Known),
    }
  }

  /// The constraint of a type parameter.
  fn declared_constraint(&self, id: &Id) -> Option<Node<'a>> {
    let inference = &self.symbols.inference;
    if let Some(known) = inference.open.keys.get(id) {
      return Some(known.clone());
    }
    let (block, constraint) = match self.symbols.declared_constraint(id) {
      Some((block, constraint)) => (block, constraint?),
      // The type parameters of an alias only have a scope while something reads its declaration.
      None => (inference.open.root, *inference.constraints.get(id)?),
    };
    Some(self.written(block, constraint))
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
      Form::Keys(_) => Type::union([Type::String, Type::Number, Type::Symbol].map(Some)),
      Form::Known(ty) => Some(ty),
      Form::Mapped(mapped) => match self.list_constraint(&mapped) {
        // The members of a mapped array are the ones for the constraint, not for the type parameter.
        Some((id, list)) => {
          let ty = self.type_of_node(node)?;
          let ty = self.symbols.without_parameters(&ty, |_, name| {
            Some(if *name == id {
              list.clone()
            } else {
              Type::Parameter(name.clone())
            })
          })?;
          if self.symbols.is_open(&ty) {
            self.base(&Node::Known(ty))
          } else {
            Some(ty)
          }
        }
        None => self.mapped_object(&mapped),
      },
      Form::Opaque => None,
      Form::Case(case, node) => {
        let ty = self.base(&node)?;
        let types = self.symbols.expand(&ty);
        Type::union(types.iter().map(|ty| Some(case.apply(ty.plain()))))
      }
      Form::Text(_, nodes) => {
        let is_empty = nodes.iter().any(|node| self.base(node).is_some_and(|ty| ty.is_never()));
        Some(if is_empty { Type::never() } else { Type::String })
      }
      Form::Access(object, key)
        if let Some(Form::Mapped(mapped)) = self.form(&object)
          && !mapped.is_renamed =>
      {
        let member = self.mapped_member(&mapped, &key)?;
        self.base(&member)
      }
      Form::Access(..) | Form::Condition(_) | Form::Parameter(_) => {
        let constraint = self.constraint(node)?;
        self.base(&constraint)
      }
    }
  }

  /// The type parameter whose members a mapped type copies, and its constraint, if that is an array or a tuple.
  fn list_constraint(&mut self, mapped: &Mapped<'a>) -> Option<(Id, Type)> {
    let source = mapped.source.as_ref().filter(|_| !mapped.is_renamed)?;
    let id = self.variable(source)?;
    let list = self.base(source)?;
    self.is_list(&list).then_some((id, list))
  }

  /// The type of a member if an object has any of these keys.
  fn member(&mut self, object: &Type, key: &Type) -> Option<Type> {
    let scope = match object {
      Type::Branded(_, scope) | Type::Object(scope) => scope,
      Type::Union(types) => {
        let types: Vec<_> = types.iter().map(|ty| self.member(ty, key)).collect();
        return Type::union(types);
      }
      _ => {
        let ty = self.symbols.accessed_type(object, key);
        return ty.filter(|ty| *ty != Type::Other);
      }
    };
    let object = &Type::Object(*scope);
    if let Type::Literal(value, _) = key
      && let Some(name) = value.name()
      && matches!(self.symbols.find_property(*scope, &name), Property::Missing)
    {
      return None;
    }
    if !key.has(&Type::String) {
      let ty = self.symbols.accessed_type(object, key);
      if ty.is_some() || *key != Type::Symbol {
        return ty;
      }
    }
    // Only an index signature for all strings also has the other keys.
    match self.symbols.index_type(*scope, &Type::String) {
      Property::Known(ty) => Some(ty),
      _ => None,
    }
  }

  fn constraint_of_access(&mut self, object: &Node<'a>, key: &Node<'a>) -> Option<Node<'a>> {
    if let Some(Form::Mapped(mapped)) = self.form(object) {
      if mapped.is_renamed {
        return None;
      }
      if !self.is_generic(&mapped.keys) {
        return self.mapped_member(&mapped, key);
      }
      // Nothing tells yet which member this is.
      let limit = if self.is_generic(key) {
        self.constraint(key)
      } else {
        None
      };
      return limit.map(|limit| Node::Access(Rc::new([object.clone(), limit])));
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
    let scope = self.scope_with(block, vec![(name, key)]);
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
      Condition::Awaited(check)
      | Condition::Flat(check, _)
      | Condition::Result(check, _)
      | Condition::Selected { check, .. } => check.clone(),
      Condition::Written(place, conditional) => self.written(place.block, &conditional.check_type),
    }
  }

  fn extends(&self, condition: &Condition<'a>) -> Node<'a> {
    match condition {
      Condition::Awaited(_) | Condition::Flat(..) | Condition::Result(..) => Node::Opaque,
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
      Condition::Awaited(_) => Condition::Awaited(check),
      Condition::Flat(_, depth) => Condition::Flat(check, *depth),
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
        let scope = self.scope_with(place.block, vec![(name, Some(ty))]);
        let place = Place {
          block: scope,
          ..place.clone()
        };
        Condition::Written(place, conditional)
      }
    })
  }

  /// The branches of a condition.
  fn branches(&mut self, condition: &Condition<'a>, inferred: Inferred) -> [Node<'a>; 2] {
    let check = match inferred {
      Inferred::Names(_) => None,
      Inferred::Types(check) => check,
    };
    match condition {
      // The names after `infer` tell nothing, so that the type itself is left.
      Condition::Awaited(check) => [check.clone(), check.clone()],
      Condition::Flat(check, _) => [Node::Known(Type::Unknown), check.clone()],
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
          let truthy = self.narrowed(check, extends);
          [self.node_of(truthy), Node::Known(Type::never())]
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
          match inferred {
            Inferred::Names(others) => self.scope_of_names(place.block, &names.names, others),
            Inferred::Types(check) => {
              let key = (place.block, super::flow::address(*conditional), check.cloned());
              match self.symbols.inference.open.inferred.get(&key) {
                Some(scope) => *scope,
                None => {
                  let (scope, _) = self.symbols.inferred_scope(place.block, conditional, check, names);
                  self.symbols.inference.open.inferred.insert(key, scope);
                  scope
                }
              }
            }
          }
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
          // The name of a type parameter tells it on its own, whatever its type argument is.
          Some(Form::Parameter(id)) if super::annotations::type_name(own).is_none() => Some(id),
          _ => None,
        };
        // The parts of the branch have a scope that tells the same.
        let marker = format!("\0{}", super::flow::address(*conditional));
        let branch = self.scope_with(block, vec![((marker.into(), Default::default()), None)]);
        if !self.symbols.inference.open.implied.contains_key(&branch)
          && let Some(name) = self.variable(&self.written(place.block, own))
          && let Some(limit) = self.symbols.annotated_type(block, limit)
        {
          self.symbols.inference.open.implied.insert(branch, (name, limit));
        }
        let block = branch;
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
    let [truthy, falsy] = self.branches(condition, Inferred::Types(None));
    if self.is_any(&truthy) {
      falsy
    } else if self.is_any(&falsy) {
      truthy
    } else {
      let form = self.unite(vec![truthy, falsy]);
      self.node_of(form)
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
    let constraint = self.simpler_type(&check)?;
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
    self.spend()?;
    let check = self.check(&condition);
    let extends = self.extends(&condition);
    let is_closed = matches!(
      condition,
      Condition::Awaited(_) | Condition::Flat(..) | Condition::Result(..)
    );
    if self.is_generic(&check) || !is_closed && self.has_open_type(&condition) {
      nodes.push(Node::Condition(condition.into()));
      return Some(());
    }
    let check = self.known(&check)?;
    match &condition {
      Condition::Awaited(_) => {
        nodes.push(Node::Known(self.symbols.awaited_type(&check)?));
        return Some(());
      }
      Condition::Flat(_, depth) => {
        nodes.push(Node::Known(self.symbols.flat_type(&check, &[*depth])?));
        return Some(());
      }
      _ => {}
    }
    let [truthy, falsy] = self.branches(&condition, Inferred::Types(Some(&check)));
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
    let [loose, target] = [&check, &expected].map(|ty| self.with_arguments(ty, &Type::Wildcard));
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
    if is_top || self.symbols.is_related(Relation::Restrictive, &check, &expected) == Some(true) {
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

  /// The type that a condition selects, or the condition itself if it depends on a type parameter. TypeScript decides this as
  /// soon as it reads the type.
  fn resolved(&mut self, condition: Condition<'a>) -> Form<'a> {
    let condition = Rc::new(condition);
    let check = self.check(&condition);
    let is_open = matches!(
      self.form(&check),
      None
        | Some(
          Form::Access(..) | Form::Condition(_) | Form::Keys(_) | Form::Narrowed(_) | Form::Opaque | Form::Parameter(_)
        )
    );
    if is_open {
      return Form::Condition(condition);
    }
    let node = self.settled(Node::Condition(condition.clone()));
    match node {
      Node::Condition(_) => Form::Condition(condition),
      Node::Either(nodes) => self.unite(nodes),
      node => self.form(&node).unwrap_or(Form::Opaque),
    }
  }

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
          Some(params) => self.scope_of_alias(parent, params, args),
          None => parent,
        };
        let node = self.written(scope, &alias.type_ann);
        self
          .symbols
          .nested(|symbols| OpenTypes { symbols }.written_condition(&node))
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

  /// Whether two types are the same one for TypeScript.
  fn is_same(&mut self, first: &Node<'a>, second: &Node<'a>) -> Option<bool> {
    if first.key() == second.key() && !matches!(first, Node::Opaque) {
      return Some(true);
    }
    self.spend()?;
    let (first_form, second_form) = (self.form(first)?, self.form(second)?);
    let mut pairs = |firsts: &[Node<'a>], seconds: &[Node<'a>]| {
      if firsts.len() != seconds.len() {
        return Some(false);
      }
      let pairs = firsts.iter().zip(seconds);
      let results = pairs.map(|(first, second)| self.is_same(first, second));
      all(results.collect::<Vec<_>>())
    };
    match (&first_form, &second_form) {
      (Form::Parameter(first), Form::Parameter(second)) => Some(first == second),
      (Form::Known(Type::Branded(first, object)), Form::Known(Type::Branded(second, other))) => {
        let is_same = self.symbols.is_identical(first, second)?;
        let objects = [*object, *other].map(|scope| self.symbols.parts(scope));
        if !is_same || objects[0].len() != objects[1].len() {
          return Some(false);
        }
        let pairs = objects[0].iter().zip(&objects[1]);
        let results =
          pairs.map(|(first, second)| self.symbols.is_identical(&Type::Object(*first), &Type::Object(*second)));
        all(results.collect::<Vec<_>>())
      }
      (Form::Known(first), Form::Known(second)) => self.symbols.is_identical(first, second),
      (Form::Access(object, key), Form::Access(other, other_key)) => {
        pairs(&[object.clone(), key.clone()], &[other.clone(), other_key.clone()])
      }
      (Form::Case(first, node), Form::Case(second, other)) => Some(first == second && self.is_same(node, other)?),
      (Form::Keys(first), Form::Keys(second)) => self.is_same(first, second),
      (Form::Both(firsts), Form::Both(seconds)) | (Form::Either(firsts), Form::Either(seconds)) => {
        if firsts.len() != seconds.len() {
          return Some(false);
        }
        let mut results = vec![];
        for first in firsts {
          let found: Vec<_> = seconds.iter().map(|second| self.is_same(first, second)).collect();
          results.push(any(found));
        }
        all(results)
      }
      (Form::Narrowed(firsts), Form::Narrowed(seconds)) => pairs(firsts, seconds),
      (Form::Condition(first), Form::Condition(second)) => {
        let is_same_kind = match (&**first, &**second) {
          (Condition::Written(..), Condition::Written(..)) => None,
          (Condition::Awaited(_), Condition::Awaited(_)) => Some(true),
          (Condition::Flat(_, depth), Condition::Flat(_, other)) => Some(depth == other),
          (Condition::Result(_, kind), Condition::Result(_, other)) => Some(kind == other),
          (Condition::Selected { is_extract, .. }, Condition::Selected { is_extract: other, .. }) => {
            Some(is_extract == other && self.is_same(&self.extends(first), &self.extends(second))?)
          }
          _ => Some(false),
        };
        if let Some(is_same_kind) = is_same_kind {
          return Some(is_same_kind && self.is_same(&self.check(first), &self.check(second))?);
        }
        if self.is_distributive(first) != self.is_distributive(second) {
          return Some(false);
        }
        let types = [first, second].map(|condition| {
          let [truthy, falsy] = self.branches(condition, Inferred::Names(None));
          [self.check(condition), self.extends(condition), truthy, falsy]
        });
        let results = types[0]
          .iter()
          .zip(&types[1])
          .map(|(first, second)| self.is_same(first, second));
        all(results.collect::<Vec<_>>())
      }
      (Form::Mapped(first), Form::Mapped(second)) => {
        if first.is_optional != second.is_optional || first.is_renamed || second.is_renamed {
          return Some(false);
        }
        let (first, second) = (first.clone(), second.clone());
        let is_same = self.is_same(&first.keys, &second.keys)?;
        let types = [&first, &second].map(|mapped| self.mapped_member(mapped, &first.keys));
        let [Some(first), Some(second)] = types else {
          return None;
        };
        Some(is_same && self.is_same(&first, &second)?)
      }
      (Form::Text(..), Form::Text(..)) => match [first, second].map(|node| self.type_of_node(node)) {
        [Some(first), Some(second)] => Some(first == second),
        _ => None,
      },
      (Form::Opaque, _) | (_, Form::Opaque) => None,
      _ => Some(false),
    }
  }

  /// The type that TypeScript compares instead of another one. `is_target` tells that the type accepts a value.
  fn normalized(&mut self, node: &Node<'a>, is_target: bool) -> Option<Node<'a>> {
    self.spend()?;
    let next = match self.form(node)? {
      Form::Access(object, key) => self.simplified_access(&object, &key, is_target)?,
      Form::Both(nodes) => {
        if self.has_conflict(&nodes) {
          return Some(Node::Known(Type::never()));
        }
        let is_nullish = |types: &mut Self, node: &Node<'a>| {
          types.is_empty(node) || matches!(types.form(node), Some(Form::Known(ty)) if ty.is_nullish())
        };
        if !nodes.iter().any(|node| is_nullish(self, node)) {
          return Some(node.clone());
        }
        let parts = nodes.iter().map(|node| self.normalized(node, is_target));
        let parts = parts.collect::<Option<Vec<_>>>()?;
        let form = self.intersect(parts);
        return Some(self.node_of(form));
      }
      Form::Condition(condition) => self.simplified_condition(&condition)?,
      Form::Narrowed(nodes) if is_target => Some(nodes[0].clone()),
      Form::Narrowed(nodes) => {
        // TypeScript does this again for a type parameter without its constraint.
        let form = self.all_of(nodes, false);
        Some(self.node_of(form))
      }
      _ => None,
    };
    match next {
      Some(next) => self.normalized(&next, is_target),
      None => Some(node.clone()),
    }
  }

  /// Whether no object can have all of several types because of one of its properties. A type parameter has the ones of its
  /// constraint.
  fn has_conflict(&mut self, nodes: &[Node<'a>]) -> bool {
    let mut scopes = vec![];
    for node in nodes {
      match self.base(node) {
        Some(Type::Object(scope)) => scopes.extend(self.symbols.parts(scope)),
        Some(Type::Branded(_, scope)) => scopes.push(scope),
        _ => {}
      }
    }
    scopes.dedup();
    scopes.len() > 1 && self.symbols.has_conflict(&scopes) == Some(true)
  }

  /// The members of `T[K]` for each part of `K` and of `T`. The result is none if nothing is simpler.
  #[allow(clippy::option_option)]
  fn simplified_access(&mut self, object: &Node<'a>, key: &Node<'a>, is_target: bool) -> Option<Option<Node<'a>>> {
    let object = self.simplified(object, is_target)?;
    let key = self.simplified(key, is_target)?;
    let combine = |nodes: Vec<Node<'a>>, is_all: bool| if is_all { Node::Both(nodes) } else { Node::Either(nodes) };
    let access = |object: &Node<'a>, key: &Node<'a>| Node::Access(Rc::new([object.clone(), key.clone()]));
    let keys = self.members(&key);
    if keys.len() > 1 {
      let nodes = keys.iter().map(|key| access(&object, key)).collect();
      return Some(Some(combine(nodes, is_target)));
    }
    if !self.is_generic(&key) {
      match self.form(&object)? {
        Form::Both(nodes) if !nodes.iter().any(|node| self.is_empty(node)) => {
          // Only some of the objects have to have the property.
          let key = self.known(&key)?;
          let mut types = vec![];
          for node in &nodes {
            if self.is_generic(node) {
              types.push(access(node, &Node::Known(key.clone())));
            } else if let Some(object) = self.known(node)
              && let Some(ty) = self.member(&object, &key)
            {
              types.push(Node::Known(ty));
            }
          }
          return Some((!types.is_empty()).then(|| combine(types, true)));
        }
        Form::Either(nodes) => {
          let nodes = nodes.iter().map(|object| access(object, &key)).collect();
          return Some(Some(combine(nodes, is_target)));
        }
        Form::Known(object) => {
          let key = self.known(&key)?;
          return Some(self.symbols.accessed_type(&object, &key).map(Node::Known));
        }
        _ => {}
      }
    }
    Some(match self.form(&object)? {
      Form::Mapped(mapped) if !mapped.is_renamed => self.mapped_member(&mapped, &key),
      _ => None,
    })
  }

  fn simplified(&mut self, node: &Node<'a>, is_target: bool) -> Option<Node<'a>> {
    let next = match self.form(node)? {
      Form::Access(object, key) => self.simplified_access(&object, &key, is_target)?,
      Form::Condition(condition) => self.simplified_condition(&condition)?,
      _ => None,
    };
    Some(next.unwrap_or_else(|| node.clone()))
  }

  /// The simplified type, or the constraint of a type that is already simple.
  fn simpler_type(&mut self, node: &Node<'a>) -> Option<Node<'a>> {
    match self.simplified(node, false) {
      Some(simple) if self.is_same(&simple, node) != Some(true) => Some(simple),
      _ => self.constraint(node),
    }
  }

  /// `T extends U ? T : never` is `T` if each `T` is a `U`, and `never` if none is. The result is none if this is open.
  #[allow(clippy::option_option)]
  fn simplified_condition(&mut self, condition: &Condition<'a>) -> Option<Option<Node<'a>>> {
    let (check, extends) = (self.check(condition), self.extends(condition));
    let [truthy, falsy] = self.branches(condition, Inferred::Names(None));
    let is_truthy = if self.is_never(&falsy) && self.is_checked_type(condition, &truthy) {
      true
    } else if self.is_never(&truthy) && self.is_checked_type(condition, &falsy) {
      false
    } else {
      return Some(None);
    };
    let never = Node::Known(Type::never());
    if self.is_any(&check) {
      return Some(Some(if is_truthy { truthy } else { falsy }));
    }
    let is_always = self.related_as(Relation::Restrictive, &check, &extends) == Some(true);
    if is_always {
      return Some(Some(if is_truthy { truthy } else { never }));
    }
    let both = self.intersect(vec![check, extends]);
    let is_impossible = matches!(both, Form::Known(ty) if ty.is_never());
    Some(is_impossible.then_some(if is_truthy { never } else { falsy }))
  }

  fn related_as(&mut self, relation: Relation, source: &Node<'a>, target: &Node<'a>) -> Option<bool> {
    let parent = std::mem::replace(&mut self.symbols.inference.relation, relation);
    let result = self.related(source, target);
    self.symbols.inference.relation = parent;
    result
  }

  /// Whether a value of the first type is one of the second type for all type parameters.
  fn related(&mut self, source: &Node<'a>, target: &Node<'a>) -> Option<bool> {
    self.spend()?;
    let inference = &mut self.symbols.inference;
    let key = (source.key(), target.key(), inference.relation, inference.is_target_part);
    if let Some((result, marks)) = inference.open.compared.get(&key) {
      inference.open.marks = inference.open.marks.or(*marks);
      return *result;
    }
    let outer = std::mem::take(&mut inference.open.marks);
    let is_limited = std::mem::take(&mut inference.open.is_limited);
    let is_provisional = std::mem::take(&mut inference.open.is_provisional);
    let assumed = std::mem::replace(&mut inference.assumed, FINAL);
    let result = self
      .symbols
      .nested(|symbols| OpenTypes { symbols }.nested_related(source, target));
    let inference = &mut self.symbols.inference;
    let is_final = inference.assumed == FINAL && !inference.has_limits();
    let open = &mut inference.open;
    // A result that relies on an unfinished comparison can still change.
    if is_final && !open.is_limited && !open.is_provisional && open.work > 0 {
      open.compared.insert(key, (result, open.marks));
    }
    open.marks = open.marks.or(outer);
    open.is_limited |= is_limited;
    open.is_provisional |= is_provisional;
    inference.assumed = inference.assumed.min(assumed);
    result
  }

  fn nested_related(&mut self, source: &Node<'a>, target: &Node<'a>) -> Option<bool> {
    let (source, target) = (self.normalized(source, false)?, self.normalized(target, true)?);
    let (from, to) = (self.form(&source)?, self.form(&target)?);
    let relation = self.symbols.inference.relation;
    match (&from, &to) {
      (Form::Known(source), Form::Known(target)) => return self.symbols.is_assignable(source, target),
      (_, Form::Known(Type::Any | Type::Unknown)) => return Some(true),
      (Form::Known(ty), _) if ty.is_never() => return Some(true),
      (Form::Known(ty), _) if ty.is_any() => return Some(!relation.is_subtype()),
      (Form::Opaque, _) | (_, Form::Opaque) => return None,
      _ => {}
    }
    if self.is_same(&source, &target) == Some(true) {
      return Some(true);
    }
    let mut answer = Answer::default();
    if answer.is_accepted(self.related_structure(&source, &from, &target, &to)) {
      return Some(true);
    }
    // The constraints of all types together can tell more than each of them.
    let is_union = |form: &Form| match form {
      Form::Either(_) => true,
      Form::Known(ty) => ty.members().len() > 1,
      _ => false,
    };
    let nodes = match &from {
      Form::Both(nodes) => nodes.clone(),
      Form::Parameter(_) if is_union(&to) => vec![source.clone()],
      _ => return answer.rejected(),
    };
    if let Some(constraint) = self.effective_constraint(&nodes, is_union(&to))
      && !self
        .members(&constraint)
        .iter()
        .any(|member| self.is_same(member, &source) == Some(true))
      && answer.is_accepted(self.related(&constraint, &target))
    {
      return Some(true);
    }
    answer.rejected()
  }

  /// What the constraints of the type parameters in an intersection tell about its values. They only count together with a
  /// type that excludes other ones, or for a union.
  fn effective_constraint(&mut self, nodes: &[Node<'a>], is_union: bool) -> Option<Node<'a>> {
    let mut constraints = vec![];
    let mut limits = vec![];
    for node in nodes {
      match self.form(node) {
        Some(Form::Known(ty)) => {
          if self.is_limit(&ty) {
            limits.push(node.clone());
          }
        }
        Some(Form::Mapped(_)) | None => {}
        _ => {
          let mut constraint = self.constraint(node);
          for _ in 0..MAX_CONDITIONS {
            let Some(next) = &constraint else { break };
            if !matches!(
              self.form(next),
              Some(Form::Condition(_) | Form::Keys(_) | Form::Parameter(_))
            ) {
              break;
            }
            constraint = self.constraint(next);
          }
          if let Some(constraint) = constraint {
            constraints.push(constraint);
            if is_union {
              constraints.push(node.clone());
            }
          }
        }
      }
    }
    if constraints.is_empty() || !is_union && limits.is_empty() {
      return None;
    }
    constraints.extend(limits);
    let form = self.intersection(constraints, true);
    Some(self.node_of(form))
  }

  fn related_structure(
    &mut self,
    source: &Node<'a>,
    from: &Form<'a>,
    target: &Node<'a>,
    to: &Form<'a>,
  ) -> Option<bool> {
    let relation = self.symbols.inference.relation;
    let mut answer = Answer::default();
    // Unions and intersections.
    let source_members = match from {
      Form::Either(nodes) => Some(nodes.clone()),
      Form::Known(ty) if ty.members().len() > 1 || matches!(ty, Type::Enum(_)) => Some(self.members(source)),
      _ => None,
    };
    if let Some(members) = source_members {
      let results = members.iter().map(|member| self.related(member, target));
      let results: Vec<_> = results.collect();
      return if relation == Relation::Comparable {
        any(results)
      } else {
        all(results)
      };
    }
    let is_variable = !matches!(from, Form::Both(_) | Form::Known(_) | Form::Mapped(_));
    let target_members = match to {
      Form::Either(nodes) => Some(nodes.clone()),
      Form::Known(ty) if ty.members().len() > 1 || matches!(ty, Type::Enum(_)) => Some(self.members(target)),
      _ => None,
    };
    if let Some(members) = target_members {
      let results = members.iter().map(|member| self.related(source, member));
      if answer.is_accepted(any(results.collect::<Vec<_>>())) {
        return Some(true);
      }
      if matches!(from, Form::Known(_)) {
        return answer.rejected();
      }
    } else if let Form::Both(nodes) = to {
      let results = self.symbols.with_target_part(|symbols| {
        let mut types = OpenTypes { symbols };
        let results = nodes.iter().map(|node| types.related(source, node));
        all(results.collect::<Vec<_>>())
      });
      if answer.is_accepted(results) {
        return Some(true);
      }
      if !is_variable {
        return answer.rejected();
      }
    } else if let Form::Both(nodes) = from {
      let results = nodes.iter().map(|node| self.related(node, target));
      if answer.is_accepted(any(results.collect::<Vec<_>>())) {
        return Some(true);
      }
    }
    // The arguments of the same alias.
    if matches!(from, Form::Condition(_) | Form::Mapped(_)) {
      if let Some(result) = self.related_aliases(source, target) {
        return result;
      }
      if let Some(result) = self.related_utilities(from, to) {
        return result;
      }
    }
    if self.related_target(source, from, target, to, &mut answer)
      || self.related_source(source, from, target, to, &mut answer)
    {
      return Some(true);
    }
    answer.rejected()
  }

  /// Compares the arguments of the same alias, if they decide.
  #[allow(clippy::option_option)]
  fn related_aliases(&mut self, source: &Node<'a>, target: &Node<'a>) -> Option<Option<bool>> {
    let types = [source, target].map(|node| self.type_of_node(node));
    let [Some(source), Some(target)] = types else {
      return None;
    };
    if [&source, &target]
      .iter()
      .any(|ty| self.symbols.inference.open.markers.contains(*ty))
    {
      return None;
    }
    let origins = [&source, &target].map(|ty| self.symbols.inference.other_origins.get(ty).cloned());
    self.symbols.compare_open_aliases(origins)
  }

  /// The same for the generic types of the library.
  #[allow(clippy::option_option)]
  fn related_utilities(&mut self, from: &Form<'a>, to: &Form<'a>) -> Option<Option<bool>> {
    let (first, second) = match (from, to) {
      (Form::Condition(first), Form::Condition(second)) => (first, second),
      (Form::Mapped(first), Form::Mapped(second)) => {
        let (MappedValue::Member(source), MappedValue::Member(target)) = (&first.value, &second.value) else {
          return None;
        };
        // The members decide if the arguments do not.
        let has_same_keys = match (&first.keys, &second.keys) {
          (Node::Keys(_), Node::Keys(_)) => true,
          (Node::Keys(_), _) | (_, Node::Keys(_)) => false,
          _ => first.source.is_some() && second.source.is_some(),
        };
        let is_same = first.is_optional == second.is_optional && first.is_optional != Some(false);
        let is_related = has_same_keys
          && is_same
          && self.related(source, target) == Some(true)
          && (matches!(first.keys, Node::Keys(_)) || self.related(&second.keys, &first.keys) == Some(true));
        return is_related.then_some(Some(true));
      }
      _ => return None,
    };
    Some(match (&**first, &**second) {
      (Condition::Awaited(source), Condition::Awaited(target))
      | (Condition::Flat(source, _), Condition::Flat(target, _)) => self.related(source, target),
      (Condition::Result(source, kind), Condition::Result(target, other)) if kind == other => {
        any([self.related(target, source), self.related(source, target)])
      }
      (Condition::Selected { is_extract, .. }, Condition::Selected { is_extract: other, .. })
        if is_extract == other =>
      {
        let checks = [first, second].map(|condition| self.check(condition));
        let limits = [first, second].map(|condition| self.extends(condition));
        all([
          self.related(&checks[0], &checks[1]),
          self.related(&limits[0], &limits[1]),
          self.related(&limits[1], &limits[0]),
        ])
      }
      _ => return None,
    })
  }

  /// The rules for the type that accepts the value.
  fn related_target(
    &mut self,
    source: &Node<'a>,
    from: &Form<'a>,
    target: &Node<'a>,
    to: &Form<'a>,
    answer: &mut Answer,
  ) -> bool {
    let relation = self.symbols.inference.relation;
    let is_loose = matches!(
      relation,
      Relation::Assignable | Relation::Comparable | Relation::Restrictive
    );
    match to {
      Form::Parameter(_) => match from {
        // `{ [P in keyof T]: T[P] }` is a `T`.
        Form::Mapped(mapped) if !mapped.is_renamed && mapped.is_optional != Some(true) => {
          let form = self.keys_of(target);
          let keys = self.node_of(form);
          if self.related(&keys, &mapped.keys) != Some(true) {
            return false;
          }
          match &mapped.value {
            MappedValue::Member(object) => answer.is_accepted(self.related(object, target)),
            _ => {
              let member = Node::Access(Rc::new([target.clone(), mapped.keys.clone()]));
              let value = self.mapped_member(mapped, &mapped.keys);
              answer.is_accepted(value.and_then(|value| self.related(&value, &member)))
            }
          }
        }
        _ => false,
      },
      Form::Keys(object) => {
        if let Form::Keys(other) = from
          && answer.is_accepted(self.related(object, other))
        {
          return true;
        }
        let keys = match (self.simpler_type(object), self.form(object)) {
          (Some(constraint), _) => {
            let form = self.keys_of(&constraint);
            self.node_of(form)
          }
          (None, Some(Form::Mapped(mapped))) if !mapped.is_renamed => mapped.keys.clone(),
          _ => return false,
        };
        answer.is_accepted(self.related(source, &keys))
      }
      Form::Access(object, key) => {
        if let Form::Access(other, other_key) = from {
          let results = [self.related(other, object), self.related(other_key, key)];
          if answer.is_accepted(all(results)) {
            return true;
          }
        }
        if !is_loose {
          return false;
        }
        let [object, key] = [object, key].map(|node| self.base(node));
        let (Some(object), Some(key)) = (object, key) else {
          return false;
        };
        // A value has to fit each of the members.
        let types: Vec<_> = self
          .symbols
          .expand(&key)
          .iter()
          .map(|key| self.member(&object, key))
          .collect();
        match self.symbols.intersection(types) {
          Some(ty) => answer.is_accepted(self.related(source, &Node::Known(ty))),
          None => false,
        }
      }
      Form::Mapped(mapped) if self.is_generic(&mapped.keys) => self.related_mapped(source, from, mapped, answer),
      Form::Mapped(mapped) => match self.mapped_object(mapped) {
        Some(ty) => answer.is_accepted(self.related(source, &Node::Known(ty))),
        None => {
          answer.is_unknown = true;
          false
        }
      },
      Form::Condition(condition) => {
        let is_same_root = matches!((from, &**condition), (Form::Condition(other), Condition::Written(_, own)) if matches!(&**other, Condition::Written(_, other) if std::ptr::eq(*own, *other)));
        if is_same_root || self.has_names(condition) || self.is_distribution_dependent(condition) {
          return false;
        }
        let (check, extends) = (self.check(condition), self.extends(condition));
        // Another type argument could be anything.
        let skips_true = !self.is_generic(&check) && !self.is_generic(&extends) && {
          let types = [&check, &extends].map(|node| {
            let ty = self.type_of_node(node)?;
            self.with_arguments(&ty, &Type::Wildcard)
          });
          let [Some(loose), Some(expected)] = types else {
            answer.is_unknown = true;
            return false;
          };
          self.symbols.is_related(Relation::Assignable, &loose, &expected) == Some(false)
        };
        let skips_false = !skips_true && self.related_as(Relation::Restrictive, &check, &extends) == Some(true);
        let [truthy, falsy] = self.branches(condition, Inferred::Names(None));
        let results = [
          if skips_true {
            Some(true)
          } else {
            self.related(source, &truthy)
          },
          if skips_false {
            Some(true)
          } else {
            self.related(source, &falsy)
          },
        ];
        answer.is_accepted(all(results))
      }
      Form::Case(case, node) => match from {
        Form::Case(other, source) => case == other && answer.is_accepted(self.related(source, node)),
        Form::Known(ty) if ty.is_unit() => {
          // Nothing tells whether the text is one of them.
          answer.is_unknown = true;
          false
        }
        _ => false,
      },
      Form::Text(..) => {
        if matches!(from, Form::Text(..)) {
          self.mark(source, false);
        }
        if let (Form::Text(texts, nodes), Form::Text(others, limits)) = (from, to)
          && texts == others
        {
          let results = nodes.iter().zip(limits).map(|(node, limit)| self.has_text(node, limit));
          return answer.is_accepted(all(results.collect::<Vec<_>>()));
        }
        let types = [source, target].map(|node| self.type_of_node(node));
        if let [Some(Type::Template(source)), Some(Type::Template(target))] = &types {
          let result = super::templates::is_part_of(source, target);
          return answer.is_accepted(result);
        }
        let constraint = matches!(from, Form::Known(_)).then_some(());
        answer.is_unknown |= constraint.is_some();
        false
      }
      _ => false,
    }
  }

  /// Whether the names after `infer` occur in a condition.
  fn has_names(&self, condition: &Condition<'a>) -> bool {
    match condition {
      Condition::Awaited(_) | Condition::Flat(..) | Condition::Result(..) => true,
      Condition::Selected { .. } | Condition::Written(..) => !self.names_of(condition).is_empty(),
    }
  }

  /// A scope in which some type parameters stand for other types. The same types share it, so that each part is read once.
  fn scope_with(&mut self, block: usize, types: Vec<(Id, Option<Type>)>) -> usize {
    let key = (block, types);
    if let Some(scope) = self.symbols.inference.open.scopes.get(&key) {
      return *scope;
    }
    let scope = self.symbols.type_scope(block);
    for (name, ty) in &key.1 {
      self.symbols.bind_type(scope, name.clone(), ty.clone());
    }
    self.symbols.inference.open.scopes.insert(key, scope);
    scope
  }

  /// The scope for the declaration of a generic alias.
  fn scope_of_alias(&mut self, block: usize, params: &'a TsTypeParamDecl, args: Vec<Option<Type>>) -> usize {
    if args.len() < params.params.len() {
      return self.symbols.apply(block, params, &args);
    }
    for param in &params.params {
      if let Some(constraint) = &param.constraint {
        self
          .symbols
          .inference
          .constraints
          .insert(param.name.to_id(), constraint);
      }
    }
    let types = params.params.iter().zip(args);
    let types = types.map(|(param, ty)| (param.name.to_id(), ty));
    self.scope_with(block, types.collect())
  }

  /// The names after `infer` in a condition.
  fn names_of(&self, condition: &Condition<'a>) -> Vec<Id> {
    let mut names = InferredNames::default();
    if let Condition::Written(_, conditional) = condition {
      names.visit_ts_type(&conditional.extends_type);
    }
    names.names
  }

  /// A scope in which some names stand for themselves, or for other ones in the same order.
  fn scope_of_names(&mut self, block: usize, names: &[Id], others: Option<&[Id]>) -> usize {
    let others = others.filter(|others| others.len() == names.len()).unwrap_or(names);
    let types = names.iter().zip(others);
    let types = types.map(|(name, other)| (name.clone(), Some(Type::Parameter(other.clone()))));
    self.scope_with(block, types.collect())
  }

  /// Whether the branches of a condition use the type parameter that it applies to one after the other.
  fn is_distribution_dependent(&mut self, condition: &Condition<'a>) -> bool {
    let Condition::Written(_, conditional) = condition else {
      return true;
    };
    match self.parameter(condition) {
      // TypeScript also counts a condition with the type parameter around a branch.
      Some(name) => [
        &conditional.extends_type,
        &conditional.true_type,
        &conditional.false_type,
      ]
      .into_iter()
      .any(|ty| uses_any(ty, std::slice::from_ref(&name))),
      None => false,
    }
  }

  /// Whether a type between the texts of a template accepts another one.
  fn has_text(&mut self, node: &Node<'a>, limit: &Node<'a>) -> Option<bool> {
    match self.form(limit)? {
      Form::Both(limits) => {
        let limits: Vec<_> = limits.into_iter().filter(|limit| !self.is_empty(limit)).collect();
        all(
          limits
            .iter()
            .map(|limit| self.has_text(node, limit))
            .collect::<Vec<_>>(),
        )
      }
      Form::Known(Type::String) => Some(true),
      _ => self.related(node, limit),
    }
  }

  /// Compares a type with `{ [P in K]: V }` with unknown keys.
  fn related_mapped(&mut self, source: &Node<'a>, from: &Form<'a>, mapped: &Mapped<'a>, answer: &mut Answer) -> bool {
    if let Form::Mapped(own) = from
      && self.is_generic(&own.keys)
    {
      let rank = |mapped: &Mapped| match mapped.is_optional {
        Some(false) => 0,
        None => 1,
        Some(true) => 2,
      };
      if own.is_renamed != mapped.is_renamed
        || rank(own) > rank(mapped) && self.symbols.inference.relation != Relation::Comparable
      {
        return false;
      }
      self.mark(&own.keys, own.is_optional == Some(false));
      if !answer.is_accepted(self.related(&mapped.keys, &own.keys)) {
        return false;
      }
      if let (MappedValue::Member(own), MappedValue::Member(other)) = (&own.value, &mapped.value) {
        // The constraint of the other object can also tell enough about its members.
        let key = self.unnamed_key(&mapped.keys);
        let member = |object: &Node<'a>| Node::Access(Rc::new([object.clone(), key.clone()]));
        return answer.is_accepted(self.related(own, other))
          || answer.is_accepted(self.related(&member(own), &member(other)));
      }
      // The key is the same one in both types.
      let key = match (&mapped.value, &own.value) {
        (MappedValue::Written(block, ty), _) | (_, MappedValue::Written(block, ty)) => self.key_of(*block, ty),
        _ => Some(mapped.keys.clone()),
      };
      let values = key.and_then(|key| Some([self.mapped_member(own, &key)?, self.mapped_member(mapped, &key)?]));
      if own.is_renamed {
        answer.is_unknown = true;
        return false;
      }
      return answer.is_accepted(values.and_then(|[own, other]| self.related(&own, &other)));
    }
    if mapped.is_optional == Some(false) || mapped.is_renamed {
      answer.is_unknown |= mapped.is_renamed;
      return false;
    }
    let form = self.keys_of(source);
    let keys = self.node_of(form);
    let has_keys = if mapped.is_optional == Some(true) {
      let both = self.intersect(vec![mapped.keys.clone(), keys]);
      Some(!matches!(both, Form::Known(ty) if ty.is_never()))
    } else {
      self.related(&mapped.keys, &keys)
    };
    if !answer.is_accepted(has_keys) {
      return false;
    }
    match &mapped.value {
      MappedValue::Member(object) => answer.is_accepted(self.related(source, object)),
      _ => {
        let member = Node::Access(Rc::new([source.clone(), mapped.keys.clone()]));
        let value = self.mapped_member(mapped, &mapped.keys);
        answer.is_accepted(value.and_then(|value| self.related(&member, &value)))
      }
    }
  }

  /// The name of the key of a mapped type as a type parameter.
  fn key_of(&mut self, block: usize, mapped: &'a TsMappedType) -> Option<Node<'a>> {
    let name = mapped.type_param.name.to_id();
    let constraint = self.written(block, mapped.type_param.constraint.as_deref()?);
    self.symbols.inference.open.keys.insert(name.clone(), constraint);
    Some(Node::Known(Type::Parameter(name)))
  }

  /// A type parameter for the key of a mapped type of the library.
  fn unnamed_key(&mut self, keys: &Node<'a>) -> Node<'a> {
    let open = &mut self.symbols.inference.open;
    let count = open.numbered_keys.len();
    let number = open.numbered_keys.entry(keys.key()).or_insert(count);
    // No name in a program has a space.
    let name: Id = (format!("key {number}").into(), Default::default());
    open.keys.insert(name.clone(), keys.clone());
    Node::Known(Type::Parameter(name))
  }

  /// The rules for the type of the value.
  fn related_source(
    &mut self,
    source: &Node<'a>,
    from: &Form<'a>,
    target: &Node<'a>,
    to: &Form<'a>,
    answer: &mut Answer,
  ) -> bool {
    match from {
      Form::Access(..) if matches!(to, Form::Access(..)) => false,
      Form::Access(..) | Form::Parameter(_) => {
        let constraint = self.constraint(source).unwrap_or(Node::Known(Type::Unknown));
        answer.is_accepted(self.related(&constraint, target))
      }
      Form::Keys(object) => {
        let all_keys = Type::union([Type::String, Type::Number, Type::Symbol].map(Some)).map(Node::Known);
        if answer.is_accepted(all_keys.and_then(|keys| self.related(&keys, target))) {
          return true;
        }
        match self.form(object) {
          Some(Form::Mapped(mapped)) if !mapped.is_renamed => answer.is_accepted(self.related(&mapped.keys, target)),
          _ => false,
        }
      }
      Form::Case(..) if matches!(to, Form::Case(..)) => false,
      Form::Case(..) | Form::Text(..) if !matches!(to, Form::Text(..)) => {
        let constraint = self.base(source).map(Node::Known);
        answer.is_accepted(constraint.and_then(|constraint| self.related(&constraint, target)))
      }
      Form::Condition(condition) => {
        let address = match &**condition {
          Condition::Written(_, conditional) => super::flow::address(*conditional),
          _ => 0,
        };
        let conditions = &self.symbols.inference.open.conditions;
        if conditions.iter().filter(|other| **other == address).count() >= MAX_CONDITIONS {
          self.symbols.inference.open.is_limited = true;
          return true;
        }
        self.symbols.inference.open.conditions.push(address);
        let is_related = self.related_condition(condition, target, to, answer);
        self.symbols.inference.open.conditions.pop();
        is_related
      }
      Form::Mapped(mapped) => {
        let is_object = |ty: &Type| matches!(ty, Type::Branded(..) | Type::NonPrimitive | Type::Object(_));
        if matches!(to, Form::Mapped(_) | Form::Parameter(_))
          || matches!(to, Form::Known(ty) if ty.members().len() == 1 && !is_object(ty))
        {
          return false;
        }
        match self.mapped_object(mapped) {
          Some(ty) => answer.is_accepted(self.related(&Node::Known(ty), target)),
          None => {
            answer.is_unknown = true;
            false
          }
        }
      }
      _ => false,
    }
  }

  fn related_condition(
    &mut self,
    condition: &Condition<'a>,
    target: &Node<'a>,
    to: &Form<'a>,
    answer: &mut Answer,
  ) -> bool {
    if let Form::Condition(other) = to {
      // The names after `infer` can stand for the same types.
      let names = self.names_of(other);
      let types = [condition, other].map(|condition| match condition {
        Condition::Written(place, conditional) => {
          let own = self.names_of(condition);
          let block = self.scope_of_names(place.block, &own, Some(&names));
          self.written(block, &conditional.extends_type)
        }
        condition => self.extends(condition),
      });
      let is_same = self.is_same(&types[0], &types[1]);
      if answer.is_accepted(is_same) {
        let checks = [self.check(condition), self.check(other)];
        let results = [
          self.related(&checks[0], &checks[1]),
          self.related(&checks[1], &checks[0]),
        ];
        if answer.is_accepted(any(results)) {
          let own = self.branches(condition, Inferred::Names(Some(&names)));
          let other = self.branches(other, Inferred::Names(None));
          let results = [self.related(&own[0], &other[0]), self.related(&own[1], &other[1])];
          if answer.is_accepted(all(results)) {
            return true;
          }
        }
      }
    }
    let default = self.default(condition);
    if answer.is_accepted(self.related(&default, target)) {
      return true;
    }
    if matches!(to, Form::Condition(_)) {
      return false;
    }
    match self.selected(condition) {
      Some(nodes) => {
        let form = self.unite(nodes);
        let constraint = self.node_of(form);
        answer.is_accepted(self.related(&constraint, target))
      }
      None => false,
    }
  }

  /// Remember that the arguments of the current declaration do not tell everything about a type.
  fn mark(&mut self, node: &Node<'a>, is_unmeasurable: bool) {
    if self.has_marker(node) {
      self.symbols.inference.open.marks.add(is_unmeasurable);
    }
  }

  /// Whether a type depends on the type parameter whose variance is not known yet.
  fn has_marker(&mut self, node: &Node<'a>) -> bool {
    if let Some(ty) = self.type_of_node(node) {
      return self.symbols.parameters_of(&ty).iter().any(Marker::is_one);
    }
    let parts = match self.form(node) {
      Some(Form::Access(object, key)) => vec![object, key],
      Some(Form::Both(nodes) | Form::Either(nodes) | Form::Narrowed(nodes) | Form::Text(_, nodes)) => nodes,
      Some(Form::Case(_, node) | Form::Keys(node)) => vec![node],
      Some(Form::Condition(condition)) => {
        let branches = self.branches(&condition, Inferred::Names(None));
        let parts = [self.check(&condition), self.extends(&condition)];
        parts.into_iter().chain(branches).collect()
      }
      Some(Form::Mapped(mapped)) => {
        let value = match &mapped.value {
          MappedValue::Member(node) | MappedValue::Same(node) => Some(node.clone()),
          MappedValue::Written(..) => None,
        };
        [mapped.keys.clone()].into_iter().chain(value).collect()
      }
      Some(Form::Known(_) | Form::Opaque | Form::Parameter(_)) | None => vec![],
    };
    parts.iter().any(|node| {
      self
        .symbols
        .nested(|symbols| OpenTypes { symbols }.has_marker(node).then_some(()))
        .is_some()
    })
  }

  /// The type with another one for all of its type parameters.
  fn with_arguments(&mut self, ty: &Type, argument: &Type) -> Option<Type> {
    self.symbols.without_parameters(ty, |_, _| Some(argument.clone()))
  }

  /// The type parameter that a type is, also in the true branch of a condition about it.
  fn variable(&mut self, node: &Node<'a>) -> Option<Id> {
    match self.form(node)? {
      Form::Narrowed(nodes) => self.variable(&nodes[0]),
      Form::Parameter(id) => Some(id),
      _ => None,
    }
  }

  /// Whether a branch is the checked type itself, or in the first branch also the other one.
  fn is_checked_type(&mut self, condition: &Condition<'a>, node: &Node<'a>) -> bool {
    match (condition, node) {
      (Condition::Written(own, conditional), Node::Written(place)) => {
        let check = without_parens(&conditional.check_type);
        let ty = without_parens(place.ty);
        let variables =
          [(own.block, check), (place.block, ty)].map(|(block, ty)| self.variable(&self.written(block, ty)));
        let is_same = matches!(&variables, [Some(first), Some(second)] if first == second);
        is_same || ty.eq_ignore_span(check) && !makes_type(ty)
      }
      // Next to a condition, the limit for the selected type makes another type of it.
      (
        Condition::Selected {
          check,
          extends,
          is_extract,
        },
        _,
      ) => {
        !is_extract
          || matches!(self.form(check), Some(Form::Access(..) | Form::Parameter(_)))
          || self.related_as(Relation::Restrictive, check, extends) == Some(true)
      }
      _ => false,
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
