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

//! The declarations of a program and the objects that they describe.
//!
//! Each declaration is only read when a name needs it, and once. Reading one
//! inside of another nests, and generic types can use each other several
//! times, so both have limits. A type beyond them is unknown. What a limit
//! interrupts is read again later, so that the result does not depend on
//! which other declarations a file has.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use swc_atoms::{Atom, Wtf8Atom, wtf8::Wtf8Buf};
use swc_common::Spanned;
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_utils::number::JsNumber;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::builder::{Declaration, is_empty_array};
use super::contexts::ResultContext;
use super::flow::{Assigned, Node, Targets, UNREACHABLE, address};
use super::indexes::Indexes;
use super::library::returns_list;
use super::lists::Tail;
use super::narrowing::FINAL;
use super::references::{PatternPart, pattern_id};
use super::signatures::{Callback, SignatureKind};
use super::substitution::{WaitingType, WaitingValue};
use super::types::{Literal, MAX_TYPES, Origin, Type, UniqueSymbol, is_numeric, name_type};
use super::variances::Variances;
use crate::symbols::{Key, MemberName, Symbols, computed_name, enum_member_name, member_name};

/// Longer text cannot be the name of a type, and repeated concatenation grows exponentially.
pub(super) const MAX_KEY_LENGTH: usize = 1000;
/// References to later declarations nest. Earlier ones are already known.
const MAX_DEPTH: usize = 20;
/// An expression that nests deeper has an unknown type, so that the stack does not overflow.
const MAX_NESTING: usize = 100;
/// The number of generic types and computed objects that one declaration can use.
const MAX_WORK: usize = 1000;

/// A declared name.
pub(crate) enum Binding<'a> {
  Alias(usize, &'a TsEntityName),
  /// The scope of a namespace, a class, an enum or a function.
  Object(usize),
  Variable(usize),
}

pub(crate) enum TypeName<'a> {
  Alias(usize, &'a TsTypeAliasDecl),
  Interface(usize),
  /// The type parameter of a function whose body is read, and its constraint.
  Parameter(usize, Option<&'a TsType>),
}

/// Where a variable gets its type from.
#[derive(Clone, Copy)]
pub(crate) enum Value<'a> {
  /// The elements of an array in `for...of`, or in `for await`.
  Element(&'a Expr, bool),
  Expr(&'a Expr),
  /// The keys of an object in `for...in`.
  Key,
  None,
  /// A parameter. The function can get its type from the code around it. Its address and the index of the parameter tell
  /// where, if a program does not call the function at once.
  Parameter {
    is_contextual: bool,
    place: Option<(usize, usize)>,
  },
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum VariableKind {
  Const,
  /// A parameter or a private `let`, whose value a function can rely on after the last assignment.
  Local,
  Other,
}

#[derive(Clone, Copy)]
pub(crate) struct Variable<'a> {
  pub block: usize,
  pub pat: &'a Pat,
  pub value: Value<'a>,
  pub kind: VariableKind,
}

/// The code of a function.
#[derive(Clone, Copy)]
pub(crate) enum FunctionBody<'a> {
  Arrow(&'a ArrowExpr),
  /// Its parameters do not include the ones that declare a property.
  Constructor(&'a Constructor),
  Function(&'a Function),
}

impl<'a> FunctionBody<'a> {
  pub fn address(self) -> usize {
    match self {
      Self::Arrow(arrow) => address(arrow),
      Self::Constructor(constructor) => address(constructor),
      Self::Function(function) => address(function),
    }
  }

  fn has_body(self) -> bool {
    match self {
      Self::Arrow(_) => true,
      Self::Constructor(constructor) => constructor.body.is_some(),
      Self::Function(function) => function.body.is_some(),
    }
  }

  pub fn is_async(self) -> bool {
    match self {
      Self::Arrow(arrow) => arrow.is_async,
      Self::Constructor(_) => false,
      Self::Function(function) => function.is_async,
    }
  }

  pub fn is_generator(self) -> bool {
    matches!(self, Self::Function(function) if function.is_generator)
  }

  pub fn params(self) -> Vec<&'a Pat> {
    match self {
      Self::Arrow(arrow) => arrow.params.iter().collect(),
      Self::Constructor(constructor) => {
        let params = constructor.params.iter().filter_map(ParamOrTsParamProp::as_param);
        params.map(|param| &param.pat).collect()
      }
      Self::Function(function) => function.params.iter().map(|param| &param.pat).collect(),
    }
  }

  /// The type of `this` that a function declares. See `Signature`.
  pub fn receiver(self) -> Option<Option<&'a TsType>> {
    let Self::Function(function) = self else { return None };
    let annotation = function.this_param.as_ref()?.type_ann.as_ref();
    Some(annotation.map(|annotation| &*annotation.type_ann))
  }

  pub fn return_type(self) -> Option<&'a TsType> {
    let annotation = match self {
      Self::Arrow(arrow) => &arrow.return_type,
      Self::Constructor(_) => return None,
      Self::Function(function) => &function.return_type,
    };
    annotation.as_ref().map(|annotation| &*annotation.type_ann)
  }

  pub fn type_params(self) -> Option<&'a TsTypeParamDecl> {
    match self {
      Self::Arrow(arrow) => arrow.type_params.as_deref(),
      Self::Constructor(_) => None,
      Self::Function(function) => function.type_params.as_deref(),
    }
  }
}

#[derive(Clone)]
pub(crate) struct Parameter<'a> {
  pub initializer: Option<&'a Expr>,
  pub pattern: Option<&'a Pat>,
  /// The type inferred from a constructor default or the rest tuple after partial application.
  pub inferred: Option<Type>,
  pub name: Option<&'a Ident>,
  pub annotation: Option<&'a TsType>,
  pub is_optional: bool,
  pub is_rest: bool,
}

impl<'a> Parameter<'a> {
  /// A parameter that no program writes, with a type that one could write.
  pub fn with_annotation(annotation: &'a TsType, is_optional: bool, is_rest: bool) -> Self {
    Self {
      initializer: None,
      pattern: None,
      inferred: None,
      name: None,
      annotation: Some(annotation),
      is_optional,
      is_rest,
    }
  }

  /// A parameter that no program writes.
  pub fn with_type(ty: Type, is_optional: bool) -> Self {
    Self {
      initializer: None,
      pattern: None,
      inferred: Some(ty),
      name: None,
      annotation: None,
      is_optional,
      is_rest: false,
    }
  }

  pub fn new(pat: &'a Pat) -> Self {
    let (name, is_optional) = match pat {
      Pat::Assign(assign) => (assign.left.as_ident(), true),
      Pat::Ident(id) => (Some(id), id.optional),
      _ => (None, false),
    };
    Self {
      name: name.map(|id| &id.id),
      pattern: Some(pat.as_assign().map_or(pat, |assign| &assign.left)).filter(|pat| pat.is_object() || pat.is_array()),
      annotation: pattern_annotation(pat),
      initializer: pat.as_assign().map(|assign| &*assign.right),
      inferred: None,
      is_optional,
      is_rest: pat.is_rest(),
    }
  }

  /// A parameter of a constructor, which can also declare a property.
  pub fn of_constructor(param: &'a ParamOrTsParamProp) -> Self {
    let (id, is_optional) = match param {
      ParamOrTsParamProp::Param(param) => return Self::new(&param.pat),
      ParamOrTsParamProp::TsParamProp(param) => match &param.param {
        TsParamPropParam::Assign(assign) => (assign.left.as_ident(), true),
        TsParamPropParam::Ident(id) => (Some(id), id.optional),
      },
    };
    let annotation = id.and_then(|id| id.type_ann.as_ref());
    Self {
      name: id.map(|id| &id.id),
      pattern: None,
      annotation: annotation.map(|annotation| &*annotation.type_ann),
      initializer: param
        .as_ts_param_prop()
        .and_then(|param| param.param.as_assign())
        .map(|assign| &*assign.right),
      inferred: None,
      is_optional,
      is_rest: false,
    }
  }

  pub fn of_type(param: &'a TsFnParam) -> Self {
    let (id, annotation) = match param {
      TsFnParam::Array(pat) => (None, &pat.type_ann),
      TsFnParam::Ident(id) => (Some(id), &id.type_ann),
      TsFnParam::Object(pat) => (None, &pat.type_ann),
      TsFnParam::Rest(pat) => (None, &pat.type_ann),
    };
    Self {
      name: id.map(|id| &id.id),
      pattern: None,
      annotation: annotation.as_ref().map(|annotation| &*annotation.type_ann),
      initializer: None,
      inferred: None,
      is_optional: match param {
        TsFnParam::Array(pat) => pat.optional,
        TsFnParam::Object(pat) => pat.optional,
        TsFnParam::Ident(id) => id.optional,
        TsFnParam::Rest(_) => false,
      },
      is_rest: param.is_rest(),
    }
  }
}

#[derive(Clone, Default)]
pub(crate) struct Signature<'a> {
  pub block: usize,
  /// A generic constructor returns an instance with the type arguments of the call.
  pub class: Option<usize>,
  /// An implicit constructor forwards to this base signature once its own type arguments are known.
  pub inherited: Option<usize>,
  pub annotation: Option<&'a TsType>,
  pub body: Option<FunctionBody<'a>>,
  pub declaration: SignatureOrigin,
  /// Whether only a class that extends the object can call it.
  pub is_abstract: bool,
  /// Whether it belongs to a method, whose parameters TypeScript compares in both directions.
  pub is_method: bool,
  /// The object of a method that the program reads, e.g. `b` in `const m = b.m`. The type `this` stands for it.
  pub object: Option<Type>,
  pub params: Vec<Parameter<'a>>,
  /// The type of `this`, which is no argument, if the signature declares it.
  pub receiver: Option<Option<&'a TsType>>,
  /// Whether the signature is the first one of its parts, and the other ones only tell their results.
  pub is_matched: bool,
  /// The number of parameters that a call needs, if they do not tell it themselves.
  pub required: Option<usize>,
  pub type_params: Option<&'a TsTypeParamDecl>,
  pub result: Option<Option<Type>>,
  /// The functions that make this signature, if the called value has one of several types. The result is the one of any of
  /// them.
  pub parts: Vec<usize>,
  /// The address of the function that this one comes from, with other type arguments.
  pub source: Option<usize>,
}

impl Signature<'_> {
  /// The address of the function in the program, or else the one of its result.
  pub fn identity(&self) -> Option<usize> {
    let body = self.body.map(|body| body.address());
    self.source.or(body).or(self.annotation.map(address))
  }
}

/// A type parameter of a call whose arguments are being read.
pub(super) struct OpenParameter {
  /// The number of open type parameters before the ones of the same call.
  pub call: usize,
  /// The type that the calls in the arguments see. The first one of them decides, even if later arguments tell more.
  pub context: Option<Option<Type>>,
  /// The type that the arguments so far tell.
  pub known: Option<Option<Type>>,
  pub name: Id,
  /// The type that the place for the result asks for.
  pub place: Option<Option<Type>>,
}

/// The declaration around a signature. Several ones can belong to the same interface or function, and TypeScript tries the
/// overloads of the last one first.
#[derive(Clone, Default)]
pub(crate) struct SignatureOrigin {
  /// The address of its members or statements.
  pub list: usize,
  /// The name that merged declarations share.
  pub name: Option<Atom>,
}

impl SignatureOrigin {
  /// `name` is the one of the interface, the class or the function.
  pub fn new(list: usize, name: Option<&Ident>) -> Self {
    Self {
      list,
      name: name.map(|name| name.sym.clone()),
    }
  }

  /// Whether two signatures belong to the same interface or function.
  pub fn is_merged_with(&self, other: &Self) -> bool {
    self.list == other.list || self.name.is_some() && self.name == other.name
  }
}

impl<'a> Signature<'a> {
  /// The same signature with the parameters of a type.
  pub fn with_params(mut self, params: &'a [TsFnParam]) -> Self {
    for param in params {
      let param = Parameter::of_type(param);
      if param.name.is_some_and(|name| name.sym == "this") {
        self.receiver = Some(param.annotation);
      } else {
        self.params.push(param);
      }
    }
    self
  }
}

/// A member of an object. Its type is inferred when it is needed.
#[derive(Clone)]
pub(crate) enum Field<'a> {
  Assigned(usize, &'a Expr),
  Binding(Id),
  Class(usize, &'a ClassMember),
  /// Any element of a list.
  Element(usize),
  /// The result of the getter with this index.
  Getter(usize),
  /// The property has all of these types.
  Intersection(Vec<Field<'a>>),
  Known(Option<Type>),
  /// A property of a mapped type, whose type can get `undefined` or lose it.
  Mapped(usize, Option<&'a TsType>, Option<bool>),
  /// The declarations of a method with several signatures.
  Overloads(Vec<Field<'a>>),
  Parameter(usize, &'a TsParamProp),
  /// A property of another object, which `Partial` or `Required` can change.
  Property(usize, Atom, Option<bool>),
  Signature(usize, &'a TsTypeElement),
  /// The property has one of these types.
  Union(Vec<Field<'a>>),
}

impl<'a> Field<'a> {
  /// A property with both types.
  pub(super) fn and(self, other: Self) -> Self {
    let mut fields = match self {
      Self::Intersection(fields) => fields,
      field => vec![field],
    };
    fields.push(other);
    Self::Intersection(fields)
  }

  /// A property with one of the types.
  pub(super) fn or(self, other: Self) -> Self {
    let mut fields = match self {
      Self::Union(fields) => fields,
      field => vec![field],
    };
    fields.push(other);
    Self::Union(fields)
  }

  /// The declared visibility, unless all code can use the member.
  fn visibility(&self) -> Option<Visibility> {
    let accessibility = match self {
      Self::Class(_, ClassMember::AutoAccessor(accessor)) => accessor.accessibility,
      Self::Class(_, ClassMember::ClassProp(prop)) => prop.accessibility,
      Self::Class(_, ClassMember::Method(method)) => method.accessibility,
      Self::Parameter(_, param) => param.accessibility,
      _ => None,
    };
    match accessibility? {
      Accessibility::Private => Some(Visibility::Private),
      Accessibility::Protected => Some(Visibility::Protected),
      Accessibility::Public => None,
    }
  }

  fn is_method(&self) -> bool {
    match self {
      Self::Class(_, ClassMember::Method(method)) => method.kind == MethodKind::Method,
      Self::Overloads(_) => true,
      Self::Signature(_, member) => member.is_ts_method_signature(),
      _ => false,
    }
  }

  /// Whether a class or an interface declares the member.
  fn is_declaration(&self) -> bool {
    matches!(
      self,
      Self::Class(..) | Self::Overloads(_) | Self::Parameter(..) | Self::Signature(..)
    )
  }

  /// Whether the declaration has a body or none, if it is a method of a class.
  fn has_body(&self) -> Option<bool> {
    match self {
      Self::Class(_, ClassMember::Method(method)) => Some(method.function.body.is_some()),
      _ => None,
    }
  }

  /// The declarations of a method.
  fn overloads(&self) -> Vec<Self> {
    match self {
      Self::Overloads(fields) => fields.clone(),
      field => vec![field.clone()],
    }
  }

  /// Whether the declaration has no type, so that calls of the member cannot end a path.
  fn is_inferred(&self) -> bool {
    match self {
      Self::Assigned(..) => true,
      Self::Class(_, ClassMember::AutoAccessor(_)) => true,
      Self::Class(_, ClassMember::ClassProp(prop)) => prop.type_ann.is_none(),
      Self::Class(_, ClassMember::Method(method)) => method.kind != MethodKind::Method,
      Self::Class(_, ClassMember::PrivateMethod(method)) => method.kind != MethodKind::Method,
      Self::Class(_, ClassMember::PrivateProp(prop)) => prop.type_ann.is_none(),
      Self::Parameter(_, param) => parameter_name(param).is_none_or(|id| id.type_ann.is_none()),
      Self::Signature(_, member) => member.is_ts_getter_signature() || member.is_ts_setter_signature(),
      _ => false,
    }
  }

  /// Whether a program can only assign the member when it creates the object.
  fn is_readonly(&self) -> bool {
    match self {
      Self::Class(_, ClassMember::ClassProp(prop)) => prop.readonly,
      Self::Class(_, ClassMember::Method(method)) => method.kind == MethodKind::Getter,
      Self::Class(_, ClassMember::PrivateMethod(method)) => method.kind == MethodKind::Getter,
      Self::Class(_, ClassMember::PrivateProp(prop)) => prop.readonly,
      Self::Parameter(_, param) => param.readonly,
      Self::Signature(_, TsTypeElement::TsGetterSignature(_)) => true,
      Self::Signature(_, TsTypeElement::TsPropertySignature(prop)) => prop.readonly,
      _ => false,
    }
  }

  /// Whether an object can be without the member.
  fn is_optional(&self) -> bool {
    match self {
      Self::Class(_, ClassMember::ClassProp(prop)) => prop.is_optional,
      Self::Class(_, ClassMember::Method(method)) => method.is_optional,
      Self::Parameter(_, param) => parameter_name(param).is_some_and(|id| id.optional),
      Self::Signature(_, TsTypeElement::TsMethodSignature(method)) => method.optional,
      Self::Signature(_, TsTypeElement::TsPropertySignature(prop)) => prop.optional,
      _ => false,
    }
  }

  /// Whether it is a method or an accessor of a class, which no object has itself.
  fn is_on_prototype(&self) -> bool {
    matches!(
      self,
      Self::Class(_, ClassMember::AutoAccessor(_) | ClassMember::Method(_))
    )
  }

  fn is_setter(&self) -> bool {
    match self {
      Self::Class(_, ClassMember::Method(method)) => method.kind == MethodKind::Setter,
      Self::Class(_, ClassMember::PrivateMethod(method)) => method.kind == MethodKind::Setter,
      Self::Signature(_, member) => member.is_ts_setter_signature(),
      _ => false,
    }
  }

  /// Read the types of a member of a class in another scope, which has the arguments of the class.
  pub(super) fn move_to(&mut self, scope: &mut impl FnMut(usize) -> usize) {
    match self {
      Self::Class(block, _) | Self::Mapped(block, ..) | Self::Parameter(block, _) => *block = scope(*block),
      Self::Overloads(fields) => fields.iter_mut().for_each(|field| field.move_to(scope)),
      _ => {}
    }
  }
}

/// Which code can use a member that is not public.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Visibility {
  Private,
  Protected,
}

/// Whether an expression is only a literal, also with a sign.
fn is_literal(expr: &Expr) -> bool {
  match expr.unwrap_parens() {
    Expr::Lit(_) => true,
    Expr::Unary(unary) => is_literal(&unary.arg),
    _ => false,
  }
}

/// Whether a value can only be one of several literals.
fn has_only_literals(expr: &Expr) -> bool {
  match expr.unwrap_parens() {
    Expr::Await(value) => has_only_literals(&value.arg),
    Expr::Seq(seq) => seq.exprs.last().is_some_and(|value| has_only_literals(value)),
    Expr::Cond(cond) => has_only_literals(&cond.cons) && has_only_literals(&cond.alt),
    expr => is_literal(expr),
  }
}

/// The name of a parameter that also declares a property.
pub(crate) fn parameter_name(param: &TsParamProp) -> Option<&BindingIdent> {
  match &param.param {
    TsParamPropParam::Ident(id) => Some(id),
    TsParamPropParam::Assign(assign) => assign.left.as_ident(),
  }
}

/// Where an object gets more members from.
#[derive(Clone, Copy)]
pub(crate) enum Base<'a> {
  Class(&'a Expr),
  /// The objects that a base class creates.
  Instance(&'a Expr, Option<&'a TsTypeParamInstantiation>),
  Interface(&'a TsExprWithTypeArgs),
  Object(usize),
  Unknown,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Kind {
  Array,
  #[default]
  Class,
  /// All bases describe the same object.
  Intersection,
  /// Its elements are pairs of keys and values.
  Map,
  /// An object literal, its type, or an interface.
  Object,
  Set,
  Tuple,
}

/// The type that `keyof` gives for a mapped type, which is the one of its keys.
#[derive(Clone)]
pub(crate) enum MappedKeys {
  /// The keys of another object.
  Of(usize),
  Known(Type),
}

/// The key of a property that is no plain string.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum KeyKind {
  /// A mapped type has the number and the string.
  Both,
  /// The member of the enum with this scope.
  Member {
    is_number: bool,
    owner: usize,
  },
  Number,
  /// The number becomes a string if a spread or a rest element changes whether the property is `readonly`.
  Unclear,
}

#[derive(Clone, Default)]
pub(crate) struct Shape<'a> {
  pub bases: Vec<(usize, Base<'a>)>,
  /// The signatures without a name, e.g. of `{ (): string }`.
  pub calls: Vec<usize>,
  /// The scope of the class that declares the members.
  pub class: Option<usize>,
  pub computed: Vec<(usize, &'a Expr, Field<'a>)>,
  /// The address of the type that declares an array or a tuple.
  pub declaration: Option<usize>,
  /// The signatures after `new`.
  pub constructs: Vec<usize>,
  /// The union of all elements of an array or a tuple.
  pub element: Option<Option<Type>>,
  /// The types of the members with other names.
  pub indexes: Indexes<'a>,
  /// The members whose types follow from their values, and the accessors.
  pub inferred: BTreeSet<Atom>,
  /// Whether the class has members such as `#a`. Only an object of this class has its type.
  pub has_private_names: bool,
  /// Whether it is an object literal with `...`.
  pub has_spread: bool,
  /// Whether it is a copy of `this` in a constructor.
  pub has_receiver: bool,
  /// Whether it is the type of the objects of a class.
  pub is_instance: bool,
  /// Whether it is a function or a class with type arguments, e.g. `f<"a">`. The signatures of its base do not count.
  pub is_instantiated: bool,
  /// Whether it is the type of an object literal that no variable, function or call has made wider yet.
  pub is_literal: bool,
  /// It can have members that are not known.
  pub is_open: bool,
  pub kind: Kind,
  /// Whether it belongs to an interface, which declares each of its members.
  pub is_interface: bool,
  /// Whether it is an intersection with the type `object`, which no primitive value has.
  pub is_nonprimitive: bool,
  /// Whether nothing can change the elements of an array or a tuple.
  pub is_readonly: bool,
  /// Whether it is a mapped type with `?`, which accepts an empty object.
  pub is_partial: bool,
  /// The keys, if it is a mapped type.
  pub mapped: Option<MappedKeys>,
  /// The members. The name of one with a symbol comes from `UniqueSymbol::name`.
  pub names: BTreeMap<Atom, Field<'a>>,
  /// The declarations of the members whose types are not known, e.g. because they wait for a type argument.
  pub(super) unread: HashMap<Atom, Field<'a>>,
  /// The members of a class that not all code can use.
  pub hidden: BTreeMap<Atom, Visibility>,
  /// The names that a number or the member of an enum declares. `keyof` has this type then, not the string.
  pub key_kinds: BTreeMap<Atom, KeyKind>,
  /// The properties that can be missing.
  pub optionals: BTreeSet<Atom>,
  /// The names of the members as the program declares them, unless something else made some of them.
  pub order: Vec<Atom>,
  /// The number of the last elements of a tuple that can be missing.
  pub optional: usize,
  /// The generic alias that made the type, e.g. of `Record<"a", 1>`.
  pub origin: Option<Rc<AliasOrigin>>,
  /// The methods and the accessors of a class, which its objects do not have themselves.
  pub inherited: BTreeSet<Atom>,
  /// The members such as `#a`, by names that no other member has.
  pub privates: BTreeMap<Atom, Field<'a>>,
  /// The properties that a program cannot change.
  pub readonly: BTreeSet<Atom>,
  /// The accessors without a getter. Their value is undefined.
  pub setters: BTreeSet<Atom>,
  /// The members of an object literal that come from `...`.
  pub spread: BTreeSet<Atom>,
  /// The elements of a tuple after the ones with a known position.
  pub tail: Option<Tail>,
  /// The address of the type `{ .. }` in the program.
  pub written: Option<usize>,
}

impl<'a> Shape<'a> {
  pub fn array(element: Option<Type>) -> Self {
    Self {
      element: Some(element),
      kind: Kind::Array,
      ..Default::default()
    }
  }

  pub fn is_list(&self) -> bool {
    matches!(self.kind, Kind::Array | Kind::Tuple)
  }

  /// An object that something can iterate, whose other members are not known.
  pub fn iterable(element: Option<Type>) -> Self {
    Self {
      element: Some(element),
      is_open: true,
      ..Default::default()
    }
  }

  pub fn literal() -> Self {
    Self {
      is_literal: true,
      ..Self::object()
    }
  }

  pub fn object() -> Self {
    Self {
      kind: Kind::Object,
      ..Default::default()
    }
  }

  pub fn set(element: Option<Type>) -> Self {
    Self {
      kind: Kind::Set,
      ..Self::iterable(element)
    }
  }

  pub fn tuple(elements: impl IntoIterator<Item = Option<Type>>) -> Self {
    let elements = elements.into_iter().enumerate();
    Self {
      kind: Kind::Tuple,
      names: elements
        .map(|(index, ty)| (index.to_string().into(), Field::Known(ty)))
        .collect(),
      ..Default::default()
    }
  }

  /// Adds the member of a mapped type for a key, which can also be an index signature. Returns the name of a property, or
  /// nothing if the key is not known.
  pub fn insert_key(&mut self, key: &Type, field: Field<'a>) -> Option<Option<Atom>> {
    let (name, number) = match key {
      // The object only has this property with another version of the library.
      key if key.is_recent() => return Some(None),
      Type::Literal(value, _) if let Some(name) = value.name() => (name, value.is_number().then_some(KeyKind::Number)),
      Type::Literal(value, _) if value.is_number() => {
        self.indexes.insert(&Type::Number, field);
        return Some(None);
      }
      Type::Unique(symbol) => (symbol.name(), None),
      Type::Any | Type::Number | Type::String | Type::Symbol | Type::Template(_) => {
        self.indexes.insert(key, field);
        return Some(None);
      }
      // TypeScript finds no name in such a type.
      Type::Literal(..) | Type::Opaque(_) => return Some(None),
      _ => return None,
    };
    let is_known = self.names.contains_key(&name);
    if is_known && self.key_kinds.contains_key(&name) != number.is_some() {
      self.declare_key(&name, Some(KeyKind::Both));
    } else if !is_known {
      self.declare_key(&name, number);
      self.order.push(name.clone());
    }
    self.names.insert(name.clone(), field);
    Some(Some(name))
  }

  /// Add a member such as `#a`. The setter of an accessor does not hide its getter.
  pub fn declare_private(&mut self, name: Atom, field: Field<'a>) {
    if field.is_inferred() {
      self.inferred.insert(name.clone());
    }
    if field.is_setter() {
      self.readonly.remove(&name);
    } else if field.is_readonly() && !self.setters.contains(&name) {
      self.readonly.insert(name.clone());
    }
    if !field.is_setter() || !self.privates.contains_key(&name) {
      self.privates.insert(name, field);
    }
  }

  /// Add a member with everything that its declaration says about it.
  pub fn declare(&mut self, name: Atom, field: Field<'a>) {
    // The first declaration of a member decides. A property of another declaration can only repeat its type.
    if matches!(field, Field::Signature(_, TsTypeElement::TsPropertySignature(_)))
      && self.names.get(&name).is_some_and(Field::is_declaration)
    {
      return;
    }
    if field.is_inferred() {
      self.inferred.insert(name.clone());
    }
    if field.is_setter() {
      self.readonly.remove(&name);
    } else if field.is_readonly() && !self.setters.contains(&name) {
      self.readonly.insert(name.clone());
    }
    if field.is_optional() {
      self.optionals.insert(name.clone());
    }
    if let Some(visibility) = field.visibility() {
      self.hidden.insert(name.clone(), visibility);
    }
    if field.is_on_prototype() {
      self.inherited.insert(name.clone());
    }
    if !field.is_setter() {
      self.setters.remove(&name);
    } else if !self.names.contains_key(&name) {
      self.setters.insert(name.clone());
    }
    if !self.names.contains_key(&name) {
      self.order.push(name.clone());
    }
    match self.names.get_mut(&name) {
      // The setter of an accessor does not hide the type of its getter.
      Some(_) if field.is_setter() => {}
      Some(known @ (Field::Assigned(..) | Field::Union(_))) if matches!(field, Field::Assigned(..)) => {
        let first = std::mem::replace(known, Field::Known(None));
        *known = first.or(field);
      }
      Some(Field::Overloads(fields)) if field.is_method() => fields.push(field),
      Some(known) if known.is_method() && field.is_method() => {
        let first = std::mem::replace(known, Field::Known(None));
        *known = Field::Overloads(vec![first, field]);
      }
      _ => drop(self.names.insert(name, field)),
    }
  }

  /// Whether an object can be without a member that it declares.
  pub fn is_optional(&self, name: &Atom) -> bool {
    let is_open_element = || {
      let index = name.parse::<usize>();
      index.is_ok_and(|index| index >= self.names.len() - self.optional)
    };
    self.optionals.contains(name) || (self.kind == Kind::Tuple && self.optional > 0 && is_open_element())
  }

  /// The last declaration of a name tells what kind of key it has.
  pub fn declare_key(&mut self, name: &Atom, kind: Option<KeyKind>) {
    match kind {
      Some(kind) => self.key_kinds.insert(name.clone(), kind),
      None => self.key_kinds.remove(name),
    };
  }

  /// The declaration of a member, unless all parts of its type are known.
  pub fn field(&self, name: &Atom) -> Option<&Field<'a>> {
    match self.names.get(name)? {
      Field::Known(_) => self.unread.get(name).or(self.names.get(name)),
      field => Some(field),
    }
  }

  /// Add the signatures of another declaration to the methods that both have.
  pub fn merge_methods(&mut self, other: &Self) {
    for (name, field) in &mut self.names {
      if let Some(added) = other
        .names
        .get(name)
        .filter(|added| added.is_method() && field.is_method())
      {
        let mut fields = field.overloads();
        fields.retain(|field| matches!(field, Field::Class(..)));
        fields.extend(added.overloads());
        *field = Field::Overloads(fields);
      }
    }
    self.sort_overloads();
  }

  /// The overloads of several declarations are in the order of the program.
  pub fn sort_overloads(&mut self) {
    for field in self.names.values_mut() {
      if let Field::Overloads(fields) = field {
        fields.sort_by_key(|field| match field {
          Field::Class(_, member) => member.span().lo,
          Field::Signature(_, member) => member.span().lo,
          _ => Default::default(),
        });
      }
    }
  }

  /// A name or a spread that is not known can replace each earlier member.
  pub fn invalidate(&mut self) {
    self.names.clear();
    self.is_open = true;
  }
}

impl KeyKind {
  /// The kind of the same key after a spread or in a rest element.
  fn copied(self) -> Self {
    match self {
      Self::Member { .. } => self,
      _ => Self::Unclear,
    }
  }
}

/// The kind of a computed key with this type.
fn key_kind(ty: &Type) -> Option<KeyKind> {
  match ty.plain() {
    Type::Literal(value, origin) if let Some(owner) = origin.owner() => Some(KeyKind::Member {
      is_number: value.is_number(),
      owner,
    }),
    Type::Literal(value, _) if value.is_number() => Some(KeyKind::Number),
    _ => None,
  }
}

/// What a result belongs to.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(super) enum CacheKey {
  Alias(Id),
  Annotation((usize, usize)),
  Assignable(Comparison, Relation),
  Assigned(Node),
  Base(usize, usize),
  Declared(Id),
  Enum(usize),
  Field(usize, Atom),
  Folded(Id),
  Function(usize),
  Instance(Instance),
  Pattern(usize),
  /// The member of a class with a name such as `#a`.
  Private(usize, Atom),
  /// `this` in the methods of an object literal.
  Receiver(usize),
}

/// Two types that the program compares.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Comparison {
  /// Two functions, how a callback changes their comparison, and whether the target is a part of an intersection.
  Functions(usize, usize, Option<Callback>, bool),
  Objects(usize, usize),
  /// Two types that depend on type parameters.
  Waiting(usize, usize, bool),
}

/// How TypeScript compares two types.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(super) enum Relation {
  /// Whether a variable of the second type accepts a value of the first one.
  #[default]
  Assignable,
  /// Whether the types can have the same value, so that a program can compare them.
  Comparable,
  /// Like `Assignable`, but nothing tells what a type parameter extends.
  Restrictive,
  /// Like `Subtype`. The order of two types that contain each other is also defined, e.g. of `object` and `{}`.
  StrictSubtype,
  /// Whether all values of the first type belong to the second one. This does not trust `any` and missing properties.
  Subtype,
}

impl Relation {
  pub fn is_subtype(self) -> bool {
    matches!(self, Self::StrictSubtype | Self::Subtype)
  }
}

/// What to put back when a result is forgotten.
pub(super) enum Unread<'a> {
  Base(usize, Base<'a>),
  Field(Field<'a>),
  None,
}

/// What a spread or a rest element copies from an object.
struct CopiedMembers<'a> {
  fields: Vec<(Atom, Field<'a>)>,
  indexes: Indexes<'a>,
  /// Whether it can have more members.
  is_open: bool,
  /// The names whose keys are no plain strings.
  key_kinds: BTreeMap<Atom, KeyKind>,
  optionals: BTreeSet<Atom>,
}

/// The names in a pattern, which its rest element leaves out.
#[derive(Default)]
struct ExcludedNames {
  /// Whether one of the names is not known.
  is_unknown: bool,
  names: HashSet<Atom>,
}

impl ExcludedNames {
  fn add(&mut self, names: &Names) {
    match names {
      Names::Known(name) => drop(self.names.insert(name.clone())),
      // TypeScript leaves out each of them.
      Names::OneOf(names) => self.names.extend(names.iter().cloned()),
      Names::None | Names::Unknown => self.is_unknown = true,
    }
  }
}

/// A declaration of an enum.
#[derive(Clone, Copy)]
struct Enumeration<'a> {
  block: usize,
  decl: &'a TsEnumDecl,
  is_ambient: bool,
}

/// A generic type and its arguments. The name of one of TypeScript itself has no context.
pub(super) type Instance = (Id, Vec<Option<Type>>);

/// Where the type of a generic alias comes from.
pub(crate) struct AliasOrigin {
  pub args: Vec<Option<Type>>,
  /// The origin of the type that the declaration of the alias names, e.g. of `Record<T, 1>` in `type A<T> = Record<T, 1>`.
  pub inner: Option<Rc<AliasOrigin>>,
  /// Whether the type has the properties of its only type parameter, e.g. `{ [K in keyof T]: T[K] }`.
  pub is_copy: bool,
  /// Whether it is a mapped type for `keyof` a type parameter. It keeps its first alias.
  pub is_homomorphic: bool,
  /// Whether the type has its type parameters only as types of members, so that the members tell everything.
  pub is_plain: bool,
  pub name: Id,
}

/// The block and the address of an argument, and the type of its place.
type ArgumentKey = (usize, usize, Option<Option<Type>>);

/// What makes a type of a comparison, which can contain itself with other type arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
enum ComparedDeclaration {
  /// The address of a function or of its result, or the one of a type `{ .. }`.
  Function(usize),
  Library(Atom),
  /// A generic declaration.
  Object(Id),
  /// Any other object.
  Scope(usize),
  /// The number of its elements, and whether it is readonly.
  Tuple(usize, bool),
}

/// One side of a comparison of two types.
struct ComparedType {
  declarations: Vec<ComparedDeclaration>,
  /// Whether this or an outer type is the third one with the same declaration. An older type does not count, because the
  /// arguments of a type are older than itself.
  is_repeated: bool,
  order: usize,
}

/// What several types have in common.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) enum CommonType {
  /// The one that contains all others.
  Supertype,
  /// The union of the ones that do not belong to another one.
  Union,
}

#[derive(Default)]
pub(crate) struct Inference<'a> {
  /// The fields without a type and a value, which get their types from the code that assigns them.
  /// The scopes of their classes tell where.
  pub assigned_fields: HashMap<(usize, Atom), usize>,
  /// Interfaces added to this file's view of the standard library.
  pub augmentations: HashMap<Atom, Vec<(usize, &'a TsInterfaceDecl)>>,
  /// Bindings of constructor defaults, by lexical scope. A deferred callback can still read them.
  pub(super) initializer_parameters: HashMap<usize, HashMap<Id, Option<Type>>>,
  /// The type of `this` in the functions, the fields and the constructor defaults with these scopes.
  pub initializer_receivers: HashMap<usize, Type>,
  /// Global functions, instantiated namespaces and var declarations are properties of the global object.
  pub global_properties: HashSet<Atom>,
  pub global_scope: Option<usize>,
  /// The scopes and the constraints of the type parameters of called functions.
  pub(super) call_constraints: HashMap<Id, (usize, Option<&'a TsType>)>,
  /// The type parameters of the calls whose type arguments are being inferred, with the type that the arguments so far tell.
  pub(super) open_params: Vec<OpenParameter>,
  /// The classes by their first type parameters.
  pub class_of_parameter: HashMap<Id, usize>,
  /// The scopes of the classes by their addresses.
  pub class_scopes: HashMap<usize, usize>,
  pub classes: HashMap<usize, (usize, &'a Class)>,
  pub bindings: HashMap<Id, Binding<'a>>,
  /// The type parameters of the classes.
  pub class_params: HashMap<usize, &'a TsTypeParamDecl>,
  /// The scopes and the parameters of the constructors of the classes with type parameters, unless they are overloaded.
  pub constructors: HashMap<usize, Option<(usize, Vec<Parameter<'a>>)>>,
  pub exported: HashMap<Key, Id>,
  /// The variables that other files or namespaces can use, by their indexes.
  pub exported_variables: HashSet<usize>,
  pub exported_types: HashMap<Key, Id>,
  pub instances: HashMap<usize, usize>,
  pub interfaces: HashMap<usize, Vec<(usize, &'a TsInterfaceDecl)>>,
  /// The end of the last statement that assigns each variable.
  pub last_assignments: HashMap<Id, swc_common::BytePos>,
  pub shapes: HashMap<usize, Shape<'a>>,
  /// The arguments of generic types by the scope of each use.
  pub type_arguments: HashMap<usize, HashMap<Id, Option<Type>>>,
  pub type_names: HashMap<Id, TypeName<'a>>,
  pub variables: Vec<Variable<'a>>,
  pub variable_names: Vec<Rc<[Id]>>,
  pub(super) alias_types: HashMap<Id, Option<Type>>,
  /// The index signatures of the objects that the current request has read.
  pub(super) known_indexes: HashMap<usize, Indexes<'a>>,
  /// How often the index signatures of an object were collected.
  #[cfg(test)]
  pub(super) collected_indexes: usize,
  pub(super) annotations: HashMap<(usize, usize), Option<Type>>,
  pub(super) applied: HashMap<Instance, Option<Type>>,
  /// Whether a type is assignable to another one.
  assignable: HashMap<(Comparison, Relation), Option<bool>>,
  /// The outermost unfinished comparison that the current result depends on.
  pub(super) assumed: usize,
  /// The same for the last result.
  pub(super) last_assumed: usize,
  /// The results that depend on an unfinished comparison.
  assumptions: HashMap<CacheKey, usize>,
  /// The scopes of functions and classes with type parameters.
  generic_blocks: HashSet<usize>,
  /// Whether the scope of the program also has the type parameters of all code in it.
  has_all_parameters: bool,
  /// The last types of each kind, and what they have in common.
  common_types: HashMap<CommonType, (Vec<Type>, Type)>,
  /// The unfinished comparisons, from the outer ones to the inner ones. Until the end, their types count as assignable.
  pub(super) comparisons: HashMap<(Comparison, Relation), usize>,
  /// The objects in these comparisons, in the same order.
  comparison_types: Vec<[ComparedType; 2]>,
  /// The functions whose results are being read, from the outer ones to the inner ones. Until the end, they have no type.
  unfinished_functions: Vec<usize>,
  /// How often something asked for the result of one of them.
  unfinished_results: usize,
  /// The comparisons that are only undecided until the end of such a function.
  undecided: Vec<(Comparison, Relation)>,
  assigned: HashMap<Node, Option<Type>>,
  /// The checked types of the conditional types around some scopes.
  pub(super) checked: HashMap<usize, Type>,
  /// The constraints of the type parameters, for the metadata of decorators.
  pub(super) constraints: HashMap<Id, &'a TsType>,
  /// The comparisons of types with type parameters.
  pub(super) open: super::open_types::OpenComparisons<'a>,
  /// The declarations of arrays and tuples that TypeScript never treats as the same type. See `is_same_list`.
  pub(super) own_lists: Option<HashSet<usize>>,
  /// How the current types are compared.
  pub(super) relation: Relation,
  /// The constructors of the types in the metadata of decorators.
  pub(super) runtime_types: HashMap<(usize, usize), super::metadata::RuntimeType>,
  /// The type parameters such as `const T`.
  pub(super) const_params: HashSet<Id>,
  /// How often the arguments of two types of the library were compared.
  #[cfg(test)]
  pub(super) compared_types: usize,
  depth: usize,
  /// The scope of the type `{}`.
  pub(super) empty_object: Option<usize>,
  enum_members: HashMap<usize, Vec<Type>>,
  enums: HashMap<usize, Vec<Enumeration<'a>>>,
  /// The enum whose initializers are being read.
  enumeration: Option<usize>,
  folded: HashMap<Id, Option<Literal>>,
  /// Whether the types so far can have the type of `this` in a class, which is another one for the objects of derived classes.
  pub(super) has_receivers: bool,
  /// Whether a type parameter has the members of its constraint. This is wrong for the result of a function, whose type
  /// arguments can have other members.
  pub(super) has_constraints: bool,
  /// The arrays with the elements that the code adds.
  final_arrays: HashMap<Type, Type>,
  pub(super) function_indices: HashMap<usize, usize>,
  /// The address of the statements that are being read.
  pub declaring: usize,
  /// The methods of objects by the index of the method and the type of the object, and the same for overloaded methods.
  pub(super) object_functions: HashMap<(usize, Type), usize>,
  pub(super) object_overloads: HashMap<(usize, Type), Type>,
  /// The declarations of the methods by the addresses of these.
  pub method_declarations: HashMap<usize, SignatureOrigin>,
  /// The generic aliases that made functions, arrays and tuples. Only the inference of type parameters asks for them.
  pub(super) other_origins: HashMap<Type, Rc<AliasOrigin>>,
  /// The declarations and the arguments of generic interfaces and classes by the scopes of the objects.
  pub generic_objects: HashMap<usize, Instance>,
  /// The members of a generic class as the program declares them, before any of them has a type.
  pub generic_members: HashMap<usize, Shape<'a>>,
  pub(super) functions: Vec<Signature<'a>>,
  /// The first values of the variables.
  initial: HashMap<Id, Option<Type>>,
  /// The types of parameters with default values at the start of their functions.
  pub(super) first_types: HashMap<Id, Option<Type>>,
  /// Whether the current declaration needs too much work.
  is_exhausted: bool,
  /// Whether a value is compared with a part of an intersection. TypeScript asks for a common property only with all parts
  /// together, however deep the current types are in this part.
  pub(super) is_target_part: bool,
  /// The classes that share their name with an interface, by the scope of the interface.
  pub merged_classes: HashMap<usize, usize>,
  /// The same for the interfaces by the scopes of their classes.
  pub interface_of_class: HashMap<usize, usize>,
  /// The pairs of types that are being compared with `is_identical`.
  pub(super) identical: Vec<(Type, Type)>,
  /// Whether something nests too deeply in the current declaration.
  is_too_deep: bool,
  /// The generic types with an argument that is not known. The same one can stand for different types.
  pub(super) unclear: HashSet<Type>,
  /// The scope around the declarations of the library.
  pub(super) library_block: Option<usize>,
  /// The types of the objects from the library.
  pub(super) library_objects: HashMap<usize, Rc<super::library_types::LibraryType>>,
  /// The objects with the members of arrays whose methods return another list, by the array and the list.
  pub(super) list_objects: HashMap<(usize, Type), usize>,
  /// The names of the types of the library by their scopes.
  pub(super) library_names: HashMap<usize, Atom>,
  /// The interfaces of the library by their names and arguments.
  pub(super) library_types: HashMap<(Atom, Vec<Option<Type>>), Rc<super::library_types::LibraryType>>,
  /// The types of `this` in the methods of object literals.
  pub(super) literal_receivers: HashMap<usize, Option<Type>>,
  nesting: usize,
  /// The generic aliases that made unions, by the addresses of their members. The unions stay here, so that no other one
  /// can have the same address.
  pub(super) union_origins: HashMap<usize, (Rc<[Type]>, Rc<AliasOrigin>)>,
  /// The types of the arguments of the calls that are being read, by their scopes, their addresses and the types that the
  /// signatures ask for.
  pub(super) argument_values: HashMap<ArgumentKey, Option<Type>>,
  /// How many arguments are being read, one in another one.
  pub(super) argument_depth: usize,
  /// The calls in the arguments of another call. TypeScript only reads them once, for the first signature that it tries.
  pub(super) nested_calls: HashMap<(usize, usize), Option<Type>>,
  /// The bodies of the functions whose results TypeScript needed to compare them with other ones, and what the first of these
  /// functions returns. Their places do not tell anything else about the results.
  pub(super) compared_functions: HashMap<usize, Option<Type>>,
  /// The results of functions that return a literal with parts, whose type also depends on that moment.
  pub(super) settled_results: HashMap<usize, Type>,
  /// The overloads that calls use, by the addresses of the called functions.
  pub(super) selected_functions: HashMap<usize, usize>,
  /// The addresses of the functions in the calls whose signatures are not known yet.
  pub(super) resolving: Vec<usize>,
  /// The function that stands for the callbacks in the arguments of a call while TypeScript skips them.
  pub(super) skipped_function: Option<usize>,
  /// The bodies of the functions in the arguments of a call whose first overload does not expect a function there.
  pub(super) asked_functions: HashSet<usize>,
  /// The bodies of the functions whose places ask for a result of a type that is not known.
  pub(super) unclear_functions: HashSet<usize>,
  /// The type parameters in types, for the ones after `infer` and the ones of calls.
  pub(super) parameters: super::candidates::ParameterNames,
  /// The variables of the parameters by the addresses of their functions.
  pub parameter_variables: HashMap<usize, Vec<usize>>,
  /// The variables that take a part of a value with several parts.
  pub(super) pattern_parts: HashMap<Id, Option<PatternPart>>,
  /// The types of the parts of a destructured value.
  parts: HashMap<usize, HashMap<usize, Option<Type>>>,
  signatures: HashMap<usize, Vec<usize>>,
  /// The scopes of the objects that the type `this` stands for, by its addresses.
  pub(super) this_types: HashMap<usize, usize>,
  pub(super) types: HashMap<Id, Option<Type>>,
  /// The types that depend on type parameters.
  pub(super) waiting: Vec<WaitingType<'a>>,
  pub(super) waiting_annotations: HashMap<(usize, usize), usize>,
  pub(super) waiting_values: HashMap<WaitingValue, usize>,
  /// Where the types go that the program does not write.
  pub written_types: Option<&'a super::written_types::WrittenTypes>,
  /// The directions in which the arguments of generic declarations are compared, by the names of the declarations.
  pub(super) variances: HashMap<Id, Variances>,
  /// The signatures of values with one of several types, by the functions that make them.
  pub(super) combined_functions: HashMap<Vec<usize>, Option<usize>>,
  /// The outermost unfinished loop that the last declaration depends on.
  origin: usize,
  /// The results that depend on an unfinished loop.
  provisional: HashMap<CacheKey, usize>,
  /// The results that depend on an unfinished loop or that a limit interrupted. They are read again later.
  unsettled: Vec<(CacheKey, Unread<'a>)>,
  work: usize,
}

impl<'a> Inference<'a> {
  pub(super) fn add_signature(&mut self, signature: Signature<'a>) -> usize {
    self.functions.push(signature);
    self.functions.len() - 1
  }

  /// A method belongs to another declaration of the same interface than the ones before it.
  pub(super) fn add_later_overload(&mut self, method: &'a TsMethodSignature) {
    if let Some(declaration) = self.method_declarations.get_mut(&address(method)) {
      declaration.list = usize::MAX;
    }
  }

  /// Add the members of an object type or an interface to a shape.
  pub fn add_members(
    &mut self,
    shape: &mut Shape<'a>,
    block: usize,
    name: Option<&Ident>,
    members: &'a [TsTypeElement],
  ) {
    let declaration = SignatureOrigin::new(members.as_ptr() as usize, name);
    shape.kind = Kind::Object;
    for member in members {
      let (key, computed) = match member {
        TsTypeElement::TsCallSignatureDecl(call) => {
          let signature = Signature {
            block,
            annotation: call.type_ann.as_ref().map(|annotation| &*annotation.type_ann),
            declaration: declaration.clone(),
            type_params: call.type_params.as_deref(),
            ..Default::default()
          };
          shape
            .calls
            .push(self.add_signature(signature.with_params(&call.params)));
          continue;
        }
        TsTypeElement::TsConstructSignatureDecl(construct) => {
          let signature = Signature {
            block,
            annotation: construct.type_ann.as_ref().map(|annotation| &*annotation.type_ann),
            declaration: declaration.clone(),
            type_params: construct.type_params.as_deref(),
            ..Default::default()
          };
          shape
            .constructs
            .push(self.add_signature(signature.with_params(&construct.params)));
          continue;
        }
        TsTypeElement::TsGetterSignature(getter) => (&getter.key, getter.computed),
        TsTypeElement::TsIndexSignature(signature) => {
          shape.indexes.add_signature(block, signature);
          continue;
        }
        TsTypeElement::TsMethodSignature(method) => {
          self.method_declarations.insert(address(method), declaration.clone());
          (&method.key, method.computed)
        }
        TsTypeElement::TsPropertySignature(prop) => (&prop.key, prop.computed),
        TsTypeElement::TsSetterSignature(setter) => (&setter.key, setter.computed),
      };
      let field = Field::Signature(block, member);
      let name = match &**key {
        Expr::Ident(id) if !computed => MemberName::Known(id.sym.clone()),
        key => computed_name(key),
      };
      match name {
        MemberName::Known(name) => {
          if matches!(&**key, Expr::Lit(Lit::Num(_))) {
            shape.key_kinds.insert(name.clone(), KeyKind::Number);
          }
          shape.declare(name, field);
        }
        MemberName::Entity(key) => shape.computed.push((block, key, field)),
        MemberName::Other => {}
      }
    }
  }

  /// The signature of a function, which is the same wherever it is read.
  pub(super) fn add_function(&mut self, block: usize, function: FunctionBody<'a>) -> usize {
    if let Some(index) = self.function_indices.get(&function.address()) {
      return *index;
    }
    let index = self.add_signature(Signature {
      block,
      annotation: function.return_type(),
      body: function.has_body().then_some(function),
      params: function.params().into_iter().map(Parameter::new).collect(),
      receiver: function.receiver(),
      type_params: function.type_params(),
      ..Default::default()
    });
    self.function_indices.insert(function.address(), index);
    index
  }

  /// Remember what the place of a function says about its result at the moment when TypeScript needs the result. Something else
  /// can have read the function before.
  pub(super) fn decide_result(&mut self, address: usize, result: Option<Type>) {
    self.compared_functions.insert(address, result);
    if let Some(function) = self.function_indices.get(&address)
      && !self.unfinished_functions.contains(function)
      && self.functions[*function].result.take().is_some()
    {
      self.common_types.clear();
    }
  }

  /// Remember the result of a function whose place decided about more than one literal.
  pub(super) fn settle_result(&mut self, address: usize, result: Type) {
    self.settled_results.insert(address, result);
    if let Some(function) = self.function_indices.get(&address)
      && !self.unfinished_functions.contains(function)
      && self.functions[*function].result.take().is_some()
    {
      self.common_types.clear();
    }
  }

  /// The place of a function says something about its result, but the type is not known. Without a later decision, the result
  /// can be a literal or not.
  pub(super) fn leave_result(&mut self, address: usize) {
    if !self.asked_functions.contains(&address) {
      self.unclear_functions.insert(address);
    }
  }

  /// The return type that a function declares.
  pub(super) fn annotation(&self, function: usize) -> Option<&'a TsType> {
    self.functions[function].annotation
  }

  /// `is_ambient` tells that the code around the enum only declares it.
  pub fn enumeration(&mut self, block: usize, scope: usize, decl: &'a TsEnumDecl, is_ambient: bool) {
    let is_ambient = is_ambient || decl.declare;
    let enumeration = Enumeration {
      block,
      decl,
      is_ambient,
    };
    self.enums.entry(scope).or_default().push(enumeration);
  }

  /// Whether a scope belongs to an enum.
  pub(super) fn is_enum(&self, scope: usize) -> bool {
    self.enums.contains_key(&scope)
  }

  /// Declare type parameters that stand for themselves in the code of a scope.
  pub fn add_type_params(&mut self, block: usize, params: impl IntoIterator<Item = (Id, Option<&'a TsType>)>) {
    for (id, constraint) in params {
      self.generic_blocks.insert(block);
      self.add_type_param(block, id, constraint);
    }
  }

  /// Declare the type parameters of all code in the scope of the program, for types without their own scope.
  pub fn add_all_type_params(&mut self, params: impl IntoIterator<Item = (Id, Option<&'a TsType>)>) {
    for (id, constraint) in params {
      self.has_all_parameters = true;
      self.add_type_param(0, id, constraint);
    }
  }

  fn add_type_param(&mut self, block: usize, id: Id, constraint: Option<&'a TsType>) {
    let name = TypeName::Parameter(block, constraint);
    self.type_names.entry(id).or_insert(name);
  }

  /// Remember what some types have in common. It has to be certain.
  pub(super) fn keep_type(&mut self, kind: CommonType, types: Vec<Type>, ty: &Type) {
    if self.assumptions.is_empty() && self.provisional.is_empty() && !self.has_limits() {
      self.common_types.insert(kind, (types, ty.clone()));
    }
  }

  /// The last types of a kind, and what they have in common.
  pub(super) fn known_type(&self, kind: CommonType) -> Option<&(Vec<Type>, Type)> {
    let is_certain = self.assumptions.is_empty() && self.provisional.is_empty();
    self.common_types.get(&kind).filter(|_| is_certain)
  }

  /// Forget the unsettled results since a position.
  pub(super) fn forget(&mut self, start: usize) {
    for (key, source) in self.unsettled.split_off(start) {
      self.assumptions.remove(&key);
      self.provisional.remove(&key);
      match (key, source) {
        (CacheKey::Alias(id), _) => drop(self.alias_types.remove(&id)),
        (CacheKey::Annotation(key), _) => drop(self.annotations.remove(&key)),
        (CacheKey::Assignable(comparison, relation), _) => drop(self.assignable.remove(&(comparison, relation))),
        (CacheKey::Assigned(node), _) => drop(self.assigned.remove(&node)),
        (CacheKey::Base(scope, index), Unread::Base(block, base)) => {
          if let Some(shape) = self.shapes.get_mut(&scope) {
            shape.bases[index] = (block, base);
          }
        }
        (CacheKey::Declared(id), _) => {
          self.types.remove(&id);
          self.initial.remove(&id);
        }
        (CacheKey::Enum(scope), _) => drop(self.enum_members.remove(&scope)),
        (CacheKey::Field(scope, name), Unread::Field(field)) => {
          if let Some(shape) = self.shapes.get_mut(&scope) {
            shape.names.insert(name, field);
          }
        }
        (CacheKey::Folded(id), _) => drop(self.folded.remove(&id)),
        (CacheKey::Function(function), _) => self.functions[function].result = None,
        (CacheKey::Instance(key), _) => drop(self.applied.remove(&key)),
        (CacheKey::Pattern(index), _) => drop(self.parts.remove(&index)),
        (CacheKey::Private(scope, name), Unread::Field(field)) => {
          if let Some(shape) = self.shapes.get_mut(&scope) {
            shape.privates.insert(name, field);
          }
        }
        (CacheKey::Receiver(literal), _) => drop(self.literal_receivers.remove(&literal)),
        (CacheKey::Base(..) | CacheKey::Field(..) | CacheKey::Private(..), _) => {}
      }
    }
  }

  /// The results since a position no longer depend on a finished loop, or only on the loops around it.
  pub(super) fn settle(&mut self, start: usize, origin: usize) {
    for (key, _) in &self.unsettled[start..] {
      if origin == FINAL {
        self.provisional.remove(key);
      } else if let Some(known) = self.provisional.get_mut(key) {
        *known = origin.min(*known);
      }
    }
    if origin == FINAL {
      self.confirm(start);
    }
  }

  /// Keep the results since a position that depend on nothing.
  fn confirm(&mut self, start: usize) {
    if !self.is_exhausted && !self.is_too_deep {
      let mut rest = self.unsettled.split_off(start);
      rest.retain(|(key, _)| self.assumptions.contains_key(key) || self.provisional.contains_key(key));
      self.unsettled.append(&mut rest);
    }
  }

  /// The results since a position no longer depend on a comparison, or only on the ones around it. They were wrong if the
  /// types are not assignable.
  fn finish_comparison(&mut self, start: usize, position: usize, assumed: usize, is_assignable: bool) {
    if !is_assignable {
      return self.forget(start);
    }
    for (key, _) in &self.unsettled[start..] {
      if self.assumptions.get(key).is_some_and(|known| *known >= position) {
        if assumed == FINAL {
          self.assumptions.remove(key);
        } else {
          self.assumptions.insert(key.clone(), assumed);
        }
      }
    }
    self.confirm(start);
  }

  /// Whether a limit has interrupted the current declaration.
  pub(super) fn has_limits(&self) -> bool {
    self.is_exhausted || self.is_too_deep
  }

  pub(super) fn set_too_deep(&mut self) {
    self.is_too_deep = true;
  }

  pub(super) fn unsettled_count(&self) -> usize {
    self.unsettled.len()
  }

  /// Count a generic type or a computed object.
  pub(super) fn spend(&mut self) -> Option<()> {
    if self.work == 0 {
      self.is_exhausted = true;
      return None;
    }
    self.work -= 1;
    Some(())
  }

  pub fn signature(&mut self, block: usize, scope: usize, name: &Ident, function: FunctionBody<'a>) {
    let function = self.add_function(block, function);
    self.functions[function].declaration = SignatureOrigin::new(self.declaring, Some(name));
    self.signatures.entry(scope).or_default().push(function);
    self.shapes.entry(scope).or_insert_with(Shape::object);
  }

  /// The declarations of a function, which are its overloads and its implementation.
  pub fn signatures(&self, scope: usize) -> &[usize] {
    self.signatures.get(&scope).map_or(&[], Vec::as_slice)
  }

  /// Whether an object is a function, a class or a type with a signature.
  pub(super) fn is_callable(&self, scope: usize) -> bool {
    let has_signature = |shape: &Shape| !shape.calls.is_empty() || !shape.constructs.is_empty();
    self.instances.contains_key(&scope)
      || !self.signatures(scope).is_empty()
      || self.shapes.get(&scope).is_some_and(has_signature)
  }

  /// Whether two enums have the same name and the same members, so that TypeScript treats them alike.
  pub(super) fn is_similar_enum(&self, first: usize, second: usize) -> bool {
    let name = |scope| {
      let enumeration = self.enums.get(&scope)?.first()?.decl;
      (!enumeration.is_const).then_some(&enumeration.id.sym)
    };
    let (Some(from), Some(to)) = (self.shapes.get(&first), self.shapes.get(&second)) else {
      return false;
    };
    let value = |field: Option<&Field>| match field {
      Some(Field::Known(Some(Type::Literal(value, _)))) => Some(value.clone()),
      _ => None,
    };
    name(first).is_some()
      && name(first) == name(second)
      && from.names.iter().all(|(name, field)| {
        let (Some(expected), Some(value)) = (value(to.names.get(name)), value(Some(field))) else {
          return false;
        };
        // A number that is not known can be the same.
        let is_computed = [&expected, &value]
          .iter()
          .any(|value| matches!(value, Literal::Computed(_)));
        expected == value || is_computed && expected.is_number() && value.is_number()
      })
  }

  /// The signatures that other code sees. The implementation of an overloaded function is not one of them.
  pub(super) fn visible_signatures(&self, functions: &[usize]) -> Vec<usize> {
    let is_overload = |function: &usize| self.functions[*function].body.is_none();
    let overloads: Vec<_> = functions.iter().copied().filter(is_overload).collect();
    if overloads.is_empty() {
      functions.to_vec()
    } else {
      overloads
    }
  }

  /// Store the fact that the last declaration might have another result later.
  pub(super) fn unsettle(&mut self, key: CacheKey, source: Unread<'a>) {
    if self.origin != FINAL {
      self.provisional.insert(key.clone(), self.origin);
    }
    if self.last_assumed != FINAL {
      self.assumptions.insert(key.clone(), self.last_assumed);
    }
    if self.is_exhausted || self.is_too_deep || self.origin != FINAL || self.last_assumed != FINAL {
      self.unsettled.push((key, source));
    }
  }
}

/// The members that a computed name declares.
pub(crate) enum Names {
  Known(Atom),
  None,
  /// One of them, depending on a condition that is not known.
  OneOf(Vec<Atom>),
  Unknown,
}

impl<'a> Symbols<'a> {
  /// Read a declaration once, with its own share of the work. It then has the same type for all of its uses.
  pub(super) fn declaration<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
    if self.inference.depth == MAX_DEPTH {
      self.inference.is_too_deep = true;
      self.inference.last_assumed = FINAL;
      self.inference.origin = FINAL;
      return None;
    }
    let start = self.inference.unsettled_count();
    let work = std::mem::replace(&mut self.inference.work, MAX_WORK);
    let is_exhausted = std::mem::replace(&mut self.inference.is_exhausted, false);
    self.inference.depth += 1;
    let (value, origin) = self.track(|symbols| symbols.with_whole_targets(read));
    self.inference.origin = origin;
    self.inference.depth -= 1;
    self.inference.work = work;
    if self.inference.is_exhausted && !self.inference.is_too_deep {
      self.inference.forget(start);
    }
    self.inference.is_exhausted = is_exhausted;
    value
  }

  /// Reads a type that has nothing to do with the current comparison.
  pub(super) fn with_whole_targets<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
    let parent = std::mem::replace(&mut self.inference.is_target_part, false);
    let relation = std::mem::take(&mut self.inference.relation);
    let compared = std::mem::take(&mut self.inference.comparison_types);
    let value = read(self);
    self.inference.comparison_types = compared;
    self.inference.is_target_part = parent;
    self.inference.relation = relation;
    value
  }

  /// The generic declaration of an object, which can contain itself with other type arguments.
  fn recursive_declaration(&self, scope: usize) -> Option<Id> {
    if let Some((name, _)) = self.inference.generic_objects.get(&scope) {
      return Some(name.clone());
    }
    let shape = self.inference.shapes.get(&scope);
    let origin = shape.and_then(|shape| shape.origin.as_ref());
    origin.map(|origin| origin.name.clone())
  }

  /// Whether the last of some objects, each inside of the one before it, has the same declaration as one of the others. An
  /// object with older type arguments does not count.
  pub(super) fn is_deeply_nested(&self, objects: impl DoubleEndedIterator<Item = usize> + Clone) -> bool {
    let name = objects
      .clone()
      .next_back()
      .and_then(|scope| self.compared_declaration(scope));
    let Some(name) = name else {
      return false;
    };
    let mut last = 0;
    let mut count = 0;
    for scope in objects.filter(|scope| self.compared_declaration(*scope).as_ref() == Some(&name)) {
      count += usize::from(scope >= last);
      last = scope;
    }
    count >= 2
  }

  /// Whether two objects have the same generic declaration, so that their type arguments tell everything about them.
  pub(super) fn has_same_declaration(&self, source: usize, target: usize) -> bool {
    match self.compared_declaration(source) {
      None | Some(ComparedDeclaration::Function(_) | ComparedDeclaration::Scope(_)) => false,
      declaration => declaration == self.compared_declaration(target),
    }
  }

  fn compared_declaration(&self, scope: usize) -> Option<ComparedDeclaration> {
    if let Some(name) = self.recursive_declaration(scope) {
      return Some(ComparedDeclaration::Object(name));
    }
    if let Some(name) = self.inference.library_names.get(&scope) {
      return Some(ComparedDeclaration::Library(name.clone()));
    }
    let shape = self.inference.shapes.get(&scope)?;
    match shape.kind {
      Kind::Array => {
        let name = if shape.is_readonly { "ReadonlyArray" } else { "Array" };
        Some(ComparedDeclaration::Library(name.into()))
      }
      Kind::Tuple => Some(ComparedDeclaration::Tuple(shape.names.len(), shape.is_readonly)),
      _ => Some(
        shape
          .written
          .map_or(ComparedDeclaration::Scope(scope), ComparedDeclaration::Function),
      ),
    }
  }

  /// Whether the library itself has an array type such as `number[]`.
  fn is_library_array(&self, scope: usize) -> bool {
    let shape = self
      .inference
      .shapes
      .get(&scope)
      .filter(|shape| shape.kind == Kind::Array);
    let Some((shape, Some(Some(element)))) = shape.map(|shape| (shape, &shape.element)) else {
      return false;
    };
    let is_common = matches!(element, Type::Any | Type::String | Type::Unknown);
    is_common
      || !shape.is_readonly && (matches!(element, Type::BigInt | Type::Number | Type::Symbol) || element.is_never())
  }

  /// The declaration of a type in a comparison. Each function type of the program is one of its own.
  fn compared_type(&self, comparison: Comparison, is_target: bool) -> ComparedType {
    let (declarations, order) = match comparison {
      // TypeScript compares a parameter that is a function together with the function around it.
      Comparison::Functions(_, _, Some(_), _) => (vec![], 0),
      Comparison::Functions(source, target, None, _) => {
        let index = if is_target { target } else { source };
        let signature = &self.inference.functions[index];
        let declaration = signature.identity().map(ComparedDeclaration::Function);
        (declaration.into_iter().collect(), index + 1)
      }
      Comparison::Waiting(..) => (vec![], 0),
      Comparison::Objects(source, target) => {
        // See `object_comparison`.
        let target = if target > usize::MAX / 2 {
          usize::MAX - target
        } else {
          target
        };
        let scope = if is_target { target } else { source };
        // TypeScript already has some types before it reads the program.
        let order = if self.is_library_array(scope) { 0 } else { scope };
        // Each part of an intersection counts.
        let parts = self.parts(scope).into_iter();
        (
          parts.filter_map(|part| self.compared_declaration(part)).collect(),
          order,
        )
      }
    };
    let outer = self
      .inference
      .comparison_types
      .iter()
      .map(|types| &types[usize::from(is_target)]);
    let has_repeated = |declaration: &ComparedDeclaration| {
      let (mut count, mut last) = (0, 0);
      for ty in outer.clone().filter(|ty| ty.declarations.contains(declaration)) {
        count += usize::from(ty.order >= last);
        last = ty.order;
      }
      count + usize::from(order >= last) >= 3
    };
    let is_repeated =
      outer.clone().next_back().is_some_and(|ty| ty.is_repeated) || declarations.iter().any(has_repeated);
    ComparedType {
      declarations,
      is_repeated,
      order,
    }
  }

  /// Compare two types once. They can share their parts, or contain themselves.
  pub(super) fn compared(
    &mut self,
    comparison: Comparison,
    compare: impl FnOnce(&mut Self) -> Option<bool>,
  ) -> Option<bool> {
    let key = CacheKey::Assignable(comparison, self.inference.relation);
    let comparison = (comparison, self.inference.relation);
    if let Some(position) = self.inference.comparisons.get(&comparison) {
      self.inference.assumed = self.inference.assumed.min(*position);
      return Some(true);
    }
    if let Some(known) = self.inference.assignable.get(&comparison).copied() {
      self.recall(&key);
      if let Some(marks) = self.inference.open.marked.get(&comparison) {
        self.inference.open.marks = self.inference.open.marks.or(*marks);
      }
      return known;
    }
    let types = [false, true].map(|is_target| self.compared_type(comparison.0, is_target));
    if types.iter().all(|ty| ty.is_repeated) {
      // Such types might never end, e.g. with a method that returns an object of the same class for a larger type argument.
      // TypeScript stops when it finds both declarations for the third time.
      self.inference.assumed = 0;
      return Some(true);
    }
    let position = self.inference.comparisons.len();
    self.inference.comparisons.insert(comparison, position);
    self.inference.comparison_types.push(types);
    let start = self.inference.unsettled_count();
    let outer = self.inference.assumed;
    let unfinished = self.inference.unfinished_results;
    let marks = std::mem::take(&mut self.inference.open.marks);
    let is_provisional = std::mem::take(&mut self.inference.open.is_provisional);
    let (result, origin) = self.track(compare);
    let is_final = !self.inference.open.is_provisional || result != Some(true);
    self.inference.open.is_provisional |= is_provisional;
    let own_marks = std::mem::replace(&mut self.inference.open.marks, marks);
    if own_marks != Default::default() {
      self.inference.open.marks = marks.or(own_marks);
      self.inference.open.marked.insert(comparison, own_marks);
    }
    self.inference.comparisons.remove(&comparison);
    self.inference.comparison_types.pop();
    if result.is_none() && self.inference.unfinished_results > unfinished {
      self.inference.undecided.push(comparison);
    }
    let mut assumed = self.inference.last_assumed;
    if assumed != FINAL {
      if assumed >= position {
        assumed = FINAL;
      }
      let is_assignable = result == Some(true);
      self
        .inference
        .finish_comparison(start, position, assumed, is_assignable);
      if result == Some(false) {
        // Fewer assumptions cannot change this.
        assumed = FINAL;
      }
    }
    self.inference.assumed = outer.min(assumed);
    self.inference.last_assumed = assumed;
    if is_final {
      self.inference.assignable.insert(comparison, result);
      self.unsettle(key, origin);
    }
    result
  }

  /// Use a stored result, which can depend on an unfinished loop or comparison.
  pub(super) fn recall(&mut self, key: &CacheKey) {
    if let Some(position) = self.inference.assumptions.get(key) {
      self.inference.assumed = self.inference.assumed.min(*position);
    }
    if !self.inference.provisional.is_empty()
      && let Some(origin) = self.inference.provisional.get(key)
    {
      self.flow_types.depend(*origin);
    }
  }

  /// Read a declaration or a computed name that no other one is waiting for.
  pub fn request<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
    self.inference.assumed = FINAL;
    self.inference.is_exhausted = false;
    self.inference.is_too_deep = false;
    self.inference.known_indexes.clear();
    self.inference.work = MAX_WORK;
    let value = read(self);
    self.inference.forget(0);
    if self.inference.is_too_deep {
      self.flow_types.forget();
    }
    value
  }

  /// Read the next declaration of the program. Its type stays unknown if it is too complex.
  pub fn read_declaration(&mut self, declaration: &Declaration<'a>) {
    match declaration {
      Declaration::Assignment(node) => {
        let node = *node;
        self.request(|symbols| symbols.written_type(node));
        self.inference.assigned.entry(node).or_default();
      }
      Declaration::Class(scope) => {
        let Some(shape) = self.inference.shapes.get(scope) else {
          return;
        };
        let is_field = |field: &Field| matches!(field, Field::Class(_, ClassMember::ClassProp(_)));
        let names = shape.names.iter().filter(|(_, field)| is_field(field));
        for name in names.map(|(name, _)| name.clone()).collect::<Vec<_>>() {
          self.request(|symbols| symbols.property(*scope, &name));
        }
      }
      Declaration::Enum(scope) => self.request(|symbols| symbols.read_enum(*scope)),
      Declaration::Key(..) => {}
      Declaration::Variable(index) => {
        let index = *index;
        self.request(|symbols| symbols.read_variable(index));
        for id in self.inference.variable_names[index].iter() {
          self.inference.types.entry(id.clone()).or_default();
        }
      }
    }
  }

  /// Read a part of an expression or a type, unless it is too deep.
  pub(super) fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
    if self.inference.nesting == MAX_NESTING {
      self.inference.is_too_deep = true;
      return None;
    }
    self.inference.nesting += 1;
    let value = read(self);
    self.inference.nesting -= 1;
    value
  }

  /// The declaration of a name. A name in a namespace can refer to an export
  /// of its other declarations, which SWC does not resolve.
  pub fn binding(&self, block: usize, id: &Ident) -> Option<Id> {
    let key = id.to_id();
    if self.inference.bindings.contains_key(&key) {
      return Some(key);
    }
    if !self.is_unresolved(id) {
      return None;
    }
    self.inference.exported.get(&self.lookup(block, &id.sym, true)).cloned()
  }

  /// The function that a call refers to by the names of declarations. TypeScript only looks at these for calls that end a path or assert something.
  pub(super) fn declared_function(&mut self, block: usize, callee: &'a Expr) -> Option<usize> {
    let mut names = vec![];
    let mut expr = callee.unwrap_parens();
    let root = loop {
      match expr {
        Expr::Ident(id) => break id,
        Expr::Member(MemberExpr {
          obj,
          prop: MemberProp::Ident(name),
          ..
        }) => {
          names.push(&name.sym);
          expr = obj.unwrap_parens();
        }
        _ => return None,
      }
    };
    let mut scope = match self.binding(block, root) {
      Some(id) => match self.inference.bindings.get(&id)? {
        Binding::Object(scope) => *scope,
        Binding::Variable(index) if names.is_empty() => {
          let variable = self.inference.variables[*index];
          let TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(function)) =
            pattern_annotation(variable.pat)?
          else {
            return None;
          };
          return Some(self.function_signature(variable.block, function));
        }
        _ => return None,
      },
      None if self.is_unresolved(root) => self.object(&self.lookup(block, &root.sym, true))?,
      None => return None,
    };
    while let Some(name) = names.pop() {
      if names.is_empty()
        && let Some(Field::Class(block, ClassMember::Method(method))) = self
          .inference
          .shapes
          .get(&scope)
          .and_then(|shape| shape.names.get(name))
      {
        let (block, function) = (*block, &method.function);
        return Some(self.inference.add_function(block, FunctionBody::Function(function)));
      }
      scope = self.object(&(scope, name.clone()))?;
    }
    match self.inference.signatures(scope) {
      [function] => Some(*function),
      _ => None,
    }
  }

  /// The signature of a function type.
  pub(super) fn function_signature(&mut self, block: usize, function: &'a TsFnType) -> usize {
    let signature = Signature {
      block,
      annotation: Some(&function.type_ann.type_ann),
      type_params: function.type_params.as_deref(),
      ..Default::default()
    };
    self.inference.add_signature(signature.with_params(&function.params))
  }

  /// The value of a constant without a type annotation.
  pub fn constant_value(&self, id: &Id) -> Option<Value<'a>> {
    let variable = self.variable_of(id)?;
    let is_constant = variable.kind == VariableKind::Const && pattern_annotation(variable.pat).is_none();
    is_constant.then_some(variable.value)
  }

  pub(super) fn variable_of(&self, id: &Id) -> Option<&Variable<'a>> {
    self.variable_index(id).map(|index| &self.inference.variables[index])
  }

  pub fn variable_index(&self, id: &Id) -> Option<usize> {
    match self.inference.bindings.get(id)? {
      Binding::Variable(index) => Some(*index),
      _ => None,
    }
  }

  /// The type of a declared name, without the effect of assignments.
  pub fn declared(&mut self, id: &Id) -> Option<Type> {
    if let Some(ty) = self.inference.types.get(id).cloned() {
      self.recall(&CacheKey::Declared(id.clone()));
      return ty;
    }
    match self.inference.bindings.get(id)? {
      Binding::Alias(block, name) => {
        let (block, name) = (*block, *name);
        self.inference.types.insert(id.clone(), None);
        let ty = self.declaration(|symbols| symbols.entity(block, name));
        self.inference.types.insert(id.clone(), ty.clone());
        self.inference.unsettle(CacheKey::Declared(id.clone()), Unread::None);
        ty
      }
      Binding::Object(scope) => Some(Type::Object(*scope)),
      Binding::Variable(index) => {
        self.read_variable(*index);
        self.inference.types.get(id).cloned().flatten()
      }
    }
  }

  /// The type of the first value of a variable.
  pub(super) fn initial(&mut self, id: &Id) -> Option<Type> {
    self.declared(id);
    self.inference.initial.get(id).cloned().flatten()
  }

  /// Infer the types of all names of a declaration.
  pub fn read_variable(&mut self, index: usize) {
    let variable = self.inference.variables[index];
    let ids = &self.inference.variable_names[index];
    if ids.first().is_none_or(|id| self.inference.types.contains_key(id)) {
      return;
    }
    // A cycle has no type.
    let ids = ids.clone();
    self.inference.types.extend(ids.iter().map(|id| (id.clone(), None)));
    self.declaration(|symbols| {
      symbols.infer_variable(variable);
      Some(())
    });
    for id in ids.iter() {
      self.inference.unsettle(CacheKey::Declared(id.clone()), Unread::None);
    }
  }

  fn infer_variable(&mut self, variable: Variable<'a>) {
    let block = variable.block;
    let value = match variable.value {
      Value::Element(expr, is_await) => Some(self.element_type(block, expr, is_await)),
      Value::Expr(expr) => {
        let expected = match pattern_annotation(variable.pat) {
          Some(annotation) => Some(self.type_of(block, annotation)),
          None if variable.pat.is_ident() => None,
          None => Some(self.pattern_type(block, variable.pat, false)),
        };
        let mut ty = self.initializer(block, expr, expected);
        if variable.kind == VariableKind::Const && variable.pat.is_ident() {
          ty = self.own_symbol(block, expr, ty);
        }
        Some(ty)
      }
      Value::Key => Some(Some(Type::String)),
      Value::None => None,
      Value::Parameter { is_contextual, place } => {
        if let Pat::Assign(assign) = variable.pat {
          if pattern_annotation(variable.pat).is_none()
            && let Some((function, index)) = place
            && let Some(ty) = self.contextual_default(function, index, block, &assign.right)
          {
            let is_contextual = !assign.left.is_ident();
            let ty = if is_contextual {
              ty.map(|ty| ty.without(Type::is_undefined))
            } else {
              ty
            };
            self.set_first_type(block, assign, ty.as_ref());
            let source = Source {
              annotated: Some(ty),
              is_contextual,
              value: None,
            };
            return self.bind_pattern(block, &assign.left, source, false);
          }
          if let Some(annotation) = pattern_annotation(&assign.left)
            && assign.left.is_ident()
          {
            let ty = self.annotated_type(block, annotation);
            self.set_first_type(block, assign, ty.as_ref());
          }
          let expected = (!assign.left.is_ident()).then(|| self.pattern_type(block, &assign.left, false));
          let value = self.initializer(block, &assign.right, expected);
          return self.bind_pattern(
            block,
            &assign.left,
            Source {
              annotated: None,
              is_contextual: false,
              value: Some(value),
            },
            false,
          );
        }
        let mut source = Source {
          annotated: Some((!is_contextual).then_some(Type::Any)),
          is_contextual: false,
          value: None,
        };
        if let Some((function, index)) = place
          && pattern_annotation(variable.pat).is_none()
        {
          source.is_contextual = true;
          source.annotated = Some(if variable.pat.is_rest() {
            self.contextual_rest(function, index)
          } else {
            self.contextual_parameter(function, index)
          });
        }
        if let Pat::Rest(rest) = variable.pat {
          if let Some(annotation) = &rest.type_ann {
            source.annotated = Some(self.type_of(block, &annotation.type_ann));
          }
          return self.bind_pattern(block, &rest.arg, source, false);
        }
        if let Pat::Ident(BindingIdent { id, type_ann }) = variable.pat
          && id.optional
          && let Some(annotation) = type_ann
        {
          let ty = Type::optional(self.type_of(block, &annotation.type_ann));
          return self.bind_name(
            id,
            Source {
              annotated: Some(ty),
              is_contextual: false,
              value: None,
            },
            false,
          );
        }
        return self.bind_pattern(block, variable.pat, source, false);
      }
    };
    let source = Source {
      annotated: None,
      is_contextual: false,
      value,
    };
    self.bind_pattern(block, variable.pat, source, variable.kind == VariableKind::Const);
  }

  /// Remember the type of a parameter at the start of its function, before any assignment.
  fn set_first_type(&mut self, block: usize, assign: &'a AssignPat, declared: Option<&Type>) {
    if let (Pat::Ident(id), Some(ty)) = (&*assign.left, declared) {
      let first = self.type_after_default(block, ty, &assign.right);
      self.inference.first_types.insert(id.to_id(), first);
    }
  }

  /// Give each name of a pattern the type of its part of the value.
  fn bind_pattern(&mut self, block: usize, pat: &'a Pat, source: Source, constant: bool) {
    let source = match pattern_annotation(pat) {
      Some(annotation) => Source {
        annotated: Some(self.annotated_type(block, annotation)),
        is_contextual: false,
        ..source
      },
      None => source,
    };
    let pattern = match pat {
      Pat::Array(array) => Some(address(array)),
      Pat::Object(object) => Some(address(object)),
      _ => None,
    };
    if let Some(pattern) = pattern {
      let ty = source.annotated.clone().or(source.value.clone()).flatten();
      self.inference.types.insert(pattern_id(pattern), ty);
    }
    match pat {
      Pat::Array(array) => {
        for (index, pat) in array.elems.iter().enumerate() {
          let Some(pat) = pat else { continue };
          let source = if let Pat::Rest(rest) = pat {
            let source = source.map(|ty| self.rest(ty, index));
            self.bind_pattern(block, &rest.arg, source, constant);
            continue;
          } else {
            source.map(|ty| self.element_at(ty, index))
          };
          self.bind_pattern(block, pat, source, constant);
        }
      }
      Pat::Assign(assign) => {
        let expected = self.pattern_type(block, &assign.left, false);
        let source = self.with_default(block, source, &assign.right, expected);
        self.bind_pattern(block, &assign.left, source, constant);
      }
      Pat::Ident(id) => self.bind_name(id, source, constant),
      Pat::Object(object) => {
        let mut names = ExcludedNames::default();
        for prop in &object.props {
          match prop {
            ObjectPatProp::Assign(assign) => {
              let name = &assign.key.sym;
              names.names.insert(name.clone());
              let mut source = source.map(|ty| self.named_member(ty, name));
              if let Some(default) = assign.value.as_deref() {
                source = self.with_default(block, source, default, Some(Type::Any));
              }
              self.bind_name(&assign.key, source, constant);
            }
            ObjectPatProp::KeyValue(pair) => {
              let key = self.object_key(block, &pair.key);
              names.add(&key);
              let source = match key {
                Names::Known(name) => source.map(|ty| self.named_member(ty, &name)),
                _ => source.map(|_| None),
              };
              self.bind_pattern(block, &pair.value, source, constant);
            }
            ObjectPatProp::Rest(rest) => {
              let source = source.map(|ty| self.object_rest(ty, &names));
              self.bind_pattern(block, &rest.arg, source, constant);
            }
          }
        }
      }
      Pat::Expr(_) | Pat::Invalid(_) | Pat::Rest(_) => {}
    }
  }

  fn bind_name(&mut self, id: &Ident, source: Source, constant: bool) {
    let declared = match (&source.annotated, &source.value) {
      (Some(annotated), _) => annotated.clone(),
      (None, Some(Some(ty))) if !constant && ty.is_nullish() => Some(Type::Auto),
      (None, Some(_)) if self.is_growing(id) => Some(Type::AutoArray),
      // Another name of a symbol does not have its type.
      (None, Some(Some(Type::Unique(symbol)))) if !self.is_own_symbol(id, symbol) => Some(Type::Symbol),
      (None, Some(ty)) if constant => ty.clone(),
      (None, Some(ty)) => ty.clone().map(Type::widen),
      (None, None) if constant => Some(Type::Other),
      (None, None) => Some(Type::Auto),
    };
    let declared = declared.map(|ty| self.normalized(ty));
    let value = source.value.unwrap_or_else(|| Some(Type::fixed(Literal::Undefined)));
    self.inference.initial.insert(id.to_id(), value);
    self.inference.types.insert(id.to_id(), declared);
  }

  /// Whether a variable starts with `[]`, so that the code after it tells what the array has.
  fn is_growing(&self, id: &Ident) -> bool {
    let Some(index) = self.variable_index(&id.to_id()) else {
      return false;
    };
    let variable = &self.inference.variables[index];
    variable.pat.is_ident()
      && matches!(variable.value, Value::Expr(init) if is_empty_array(init))
      && !self.inference.exported_variables.contains(&index)
  }

  /// The array that has the elements which the code has added. TypeScript reports an implicit `any` without one.
  pub(super) fn final_array(&mut self, element: &Type) -> Option<Type> {
    if let Some(known) = self.inference.final_arrays.get(element) {
      return Some(known.clone());
    }
    let types: Vec<_> = element.members().iter().cloned().map(Some).collect();
    let ty = if types.is_empty() {
      Type::Any
    } else {
      self.union_of_results(types)?
    };
    let array = self.shape(Shape::array(Some(ty)));
    self.inference.final_arrays.insert(element.clone(), array.clone());
    Some(array)
  }

  /// The type of a constant with a new symbol, e.g. `const s = Symbol()`. No other declaration has it.
  fn own_symbol(&mut self, block: usize, value: &'a Expr, ty: Option<Type>) -> Option<Type> {
    match self.new_symbol(block, value) {
      Some(symbol) => Some(Type::Unique(symbol)),
      None => ty,
    }
  }

  /// The symbol of a call `Symbol()` or `Symbol.for()`. As in TypeScript, only these names of the function count, and only
  /// parentheses can be around the call.
  fn new_symbol(&mut self, block: usize, value: &'a Expr) -> Option<UniqueSymbol> {
    let value = value.unwrap_parens();
    let mut callee = match value {
      Expr::Call(CallExpr {
        callee: Callee::Expr(callee),
        ..
      }) => &**callee,
      Expr::OptChain(chain) => &*chain.base.as_call()?.callee,
      _ => return None,
    };
    let member = match callee {
      Expr::Member(member) => Some(member),
      Expr::OptChain(chain) => chain.base.as_member(),
      _ => None,
    };
    if let Some(member) = member {
      if !matches!(&member.prop, MemberProp::Ident(name) if name.sym == "for") {
        return None;
      }
      callee = &member.obj;
    }
    let is_global = matches!(callee, Expr::Ident(id) if id.sym == "Symbol")
      && matches!(self.expression_type(block, callee), Some(Type::Global(name)) if name == "Symbol");
    is_global.then(|| UniqueSymbol::Declared(address(value)))
  }

  /// Whether the first value of a constant creates a symbol.
  fn is_own_symbol(&self, id: &Ident, symbol: &UniqueSymbol) -> bool {
    match self.variable_of(&id.to_id()).map(|variable| variable.value) {
      Some(Value::Expr(value)) => *symbol == UniqueSymbol::Declared(address(value.unwrap_parens())),
      _ => false,
    }
  }

  /// The type of a part of a pattern with a default value.
  fn with_default(&mut self, block: usize, source: Source, default: &'a Expr, expected: Option<Type>) -> Source {
    // The type that the pattern has there is the place of the value.
    let expected = source.annotated.clone().flatten().or(expected);
    let default = self.initializer(block, default, Some(expected));
    let undefined = Type::fixed(Literal::Undefined);
    let has_undefined = |ty: &Type| ty.members().iter().any(|ty| ty.is_same(&undefined));
    let is_kept = !source.is_contextual && default.as_ref().is_some_and(has_undefined);
    let annotated = source.annotated.map(|ty| {
      let is_removed = |ty: &Type| ty.is_undefined() && !is_kept;
      ty.map(|ty| ty.without(is_removed))
    });
    Source {
      annotated: match annotated {
        Some(Some(ty)) if source.is_contextual => {
          // A literal that the type also has stays one.
          Some(self.union_of_results([Some(ty), default.clone()]).map(Type::widen))
        }
        annotated => annotated,
      },
      is_contextual: source.is_contextual,
      value: Some(match source.value {
        Some(Some(ty)) => self.union_of_results([Some(ty.without(Type::is_undefined)), default]),
        Some(None) => None,
        None => default,
      }),
    }
  }

  /// The value that an assignment writes.
  pub(super) fn assigned_type(&mut self, node: Node, value: Assigned<'a>, expected: Option<Type>) -> Option<Type> {
    let block = self.flow.steps[node].block;
    self.value_of_step(node, |symbols| symbols.value_type(block, value, expected))
  }

  /// The type of a value that a step of the program writes. It is the same one each time that something follows the step.
  pub(super) fn value_of_step(&mut self, node: Node, read: impl FnOnce(&mut Self) -> Option<Type>) -> Option<Type> {
    let read = |symbols: &mut Self| symbols.declaration(read);
    let read = match self.selected_value(node, read) {
      Ok(ty) => return ty,
      Err(read) => read,
    };
    if let Some(ty) = self.inference.assigned.get(&node).cloned() {
      self.recall(&CacheKey::Assigned(node));
      return ty;
    }
    // The value can depend on this step in a loop, which then limits it.
    let ty = read(self);
    self.inference.assigned.insert(node, ty.clone());
    self.inference.unsettle(CacheKey::Assigned(node), Unread::None);
    ty
  }

  fn value_type(&mut self, block: usize, value: Assigned<'a>, expected: Option<Type>) -> Option<Type> {
    match value {
      Assigned::Compound | Assigned::Declared => None,
      Assigned::Deleted => Some(Type::fixed(Literal::Undefined)),
      Assigned::Element(expr, is_await) => self.element_type(block, expr, is_await),
      Assigned::Key => Some(Type::String),
      Assigned::Pattern(index, target) => {
        if !self.inference.parts.contains_key(&index) {
          let parts = self.declaration(|symbols| Some(symbols.read_pattern(index)));
          self.inference.parts.insert(index, parts.unwrap_or_default());
          self.inference.unsettle(CacheKey::Pattern(index), Unread::None);
        }
        self.recall(&CacheKey::Pattern(index));
        self.inference.parts[&index].get(&target).cloned().flatten()
      }
      Assigned::Value(expr) => self.initializer(block, expr, Some(expected)),
    }
  }

  /// The types of the targets of a destructuring assignment by their addresses.
  fn read_pattern(&mut self, index: usize) -> HashMap<usize, Option<Type>> {
    let pattern = &self.flow.patterns[index];
    let (block, targets, value) = (pattern.block, pattern.targets, pattern.value);
    let source = match value {
      Assigned::Value(expr) => {
        let expected = match targets {
          Targets::Assign(AssignTargetPat::Array(array)) => self.array_pattern_type(block, array, true),
          Targets::Assign(AssignTargetPat::Object(object)) => self.object_pattern_type(block, object, true),
          Targets::Assign(AssignTargetPat::Invalid(_)) => None,
          Targets::Pat(pat) => self.pattern_type(block, pat, true),
        };
        self.destructured_type(block, expr, expected)
      }
      value => self.value_type(block, value, None),
    };
    let mut parts = HashMap::new();
    let place = Place {
      block,
      is_assignment: true,
    };
    match targets {
      Targets::Assign(AssignTargetPat::Array(array)) => self.array_parts(place, &mut parts, array, source),
      Targets::Assign(AssignTargetPat::Object(object)) => self.object_parts(place, &mut parts, object, source),
      Targets::Assign(AssignTargetPat::Invalid(_)) => {}
      Targets::Pat(pat) => self.pattern_parts(place, &mut parts, pat, source),
    }
    parts
  }

  fn array_parts(&mut self, place: Place, parts: &mut Parts, array: &'a ArrayPat, ty: Option<Type>) {
    parts.insert(address(array), ty.clone());
    for (position, pat) in array.elems.iter().enumerate() {
      match pat {
        Some(Pat::Rest(rest)) => {
          let ty = ty.as_ref().and_then(|ty| self.rest(ty, position));
          self.pattern_parts(place, parts, &rest.arg, ty);
        }
        Some(pat) => {
          let ty = ty.as_ref().and_then(|ty| self.element_at(ty, position));
          self.pattern_parts(place, parts, pat, ty);
        }
        None => {}
      }
    }
  }

  fn object_parts(&mut self, place: Place, parts: &mut Parts, object: &'a ObjectPat, ty: Option<Type>) {
    parts.insert(address(object), ty.clone());
    let mut names = ExcludedNames::default();
    for prop in &object.props {
      match prop {
        ObjectPatProp::Assign(assign) => {
          names.names.insert(assign.key.sym.clone());
          let mut ty = ty.as_ref().and_then(|ty| self.named_member(ty, &assign.key.sym));
          if let Some(default) = assign.value.as_deref() {
            ty = self.or_default(place.block, ty, default, Some(Type::Any));
          }
          parts.insert(address(&assign.key.id), ty);
        }
        ObjectPatProp::KeyValue(pair) => {
          let key = self.object_key(place.block, &pair.key);
          names.add(&key);
          let ty = match key {
            Names::Known(name) => ty.as_ref().and_then(|ty| self.named_member(ty, &name)),
            _ => None,
          };
          self.pattern_parts(place, parts, &pair.value, ty);
        }
        ObjectPatProp::Rest(rest) => {
          let rest_type = ty.as_ref().and_then(|ty| self.object_rest(ty, &names));
          self.pattern_parts(place, parts, &rest.arg, rest_type);
        }
      }
    }
  }

  fn pattern_parts(&mut self, place: Place, parts: &mut Parts, pat: &'a Pat, ty: Option<Type>) {
    match pat {
      Pat::Array(array) => self.array_parts(place, parts, array, ty),
      Pat::Assign(assign) => {
        let expected = self.pattern_type(place.block, &assign.left, place.is_assignment);
        let ty = self.or_default(place.block, ty, &assign.right, expected);
        self.pattern_parts(place, parts, &assign.left, ty);
      }
      Pat::Expr(expr) => drop(parts.insert(address(&**expr), ty)),
      Pat::Ident(id) => drop(parts.insert(address(&id.id), ty)),
      Pat::Object(object) => self.object_parts(place, parts, object, ty),
      Pat::Rest(rest) => self.pattern_parts(place, parts, &rest.arg, ty),
      Pat::Invalid(_) => {}
    }
  }

  fn or_default(&mut self, block: usize, ty: Option<Type>, default: &'a Expr, expected: Option<Type>) -> Option<Type> {
    let default = self.initializer(block, default, Some(expected));
    self.union_of_results([Some(ty?.without(Type::is_undefined)), default])
  }

  pub(super) fn shape(&mut self, shape: Shape<'a>) -> Type {
    let scope = self.new_scope();
    self.inference.shapes.insert(scope, shape);
    Type::Object(scope)
  }

  /// The type of a member, which can come from a base class or an interface.
  pub(super) fn member(&mut self, ty: &Type, name: &Atom) -> Option<Type> {
    match ty.plain() {
      Type::Any | Type::Auto | Type::AutoArray | Type::Evolving(_) | Type::Wildcard => Some(Type::Any),
      // The characters of a string have an index signature of their own.
      Type::Branded(primitive, _) if is_numeric(name) && primitive.base() == Type::String => None,
      Type::Branded(primitive, scope) => match self.declared_property(*scope, name) {
        // Both types can have the member.
        Property::Known(ty) => match self.member(primitive, name) {
          None | Some(Type::Other) => Some(ty),
          Some(other) => self.intersection([Some(other), Some(ty)]),
        },
        Property::Missing => match self.member(primitive, name) {
          // Each object has the members of `Object`.
          None | Some(Type::Other) if super::library::is_object_member(name) => self.property(*scope, name),
          ty => ty,
        },
        Property::Unknown => None,
      },
      Type::Function(_) => self.function_member(name, SignatureKind::Call),
      Type::Global(global) => self.global_member(global, name),
      Type::Library(library) => {
        let scope = self.library_object(library)?;
        match self.find_property(scope, name) {
          Property::Known(ty) => Some(ty),
          _ => None,
        }
      }
      Type::Object(scope) => {
        let member = self.property(*scope, name)?;
        self.received(member, ty)
      }
      Type::This(scope) => Some(match self.property(*scope, name)? {
        Type::Function(function) => Type::Function(self.function_of_object(function, ty.plain())),
        member => member,
      }),
      Type::Parameter(id) => {
        let constraint = self.constraint_of(id)?;
        self.nested(|symbols| symbols.member_of_constraint(&constraint, name, ty.plain()))
      }
      Type::Conflict(_) | Type::Deferred(_) | Type::Limited(..) | Type::Spread(_) | Type::Unknown => None,
      ty @ Type::Waiting(_) => match self.waited_value(ty) {
        Some(WaitingValue::Intersection(parameter, ty)) => {
          let ty = self.constrained_values(&parameter, &ty)?;
          self.member(&ty, name)
        }
        Some(WaitingValue::Uninferred(ty)) => self.member(&ty, name),
        // Such a type has the members of all values that it can have.
        _ => {
          let ty = self.base_constraint(ty)?;
          self.nested(|symbols| symbols.member(&ty, name))
        }
      },
      Type::Union(types) => {
        if let Some(element) = self.element_after_tuples(ty.plain(), name) {
          return element;
        }
        let types: Vec<_> = types.iter().map(|ty| self.member(ty, name)).collect();
        Type::union(types)
      }
      ty if ty.is_nullish() => None,
      ty @ (Type::BigInt
      | Type::Literal(..)
      | Type::Method(..)
      | Type::Number
      | Type::String
      | Type::Symbol
      | Type::Template(_)
      | Type::Unique(_)) => {
        let scope = self.object_of(ty)?;
        match self.find_property(scope, name) {
          Property::Known(ty) => Some(ty),
          Property::Missing => Some(Type::Other),
          Property::Unknown => None,
        }
      }
      Type::Enum(_) | Type::Mapping(_) | Type::NonPrimitive | Type::Opaque(_) | Type::Other => Some(Type::Other),
    }
  }

  /// A type parameter has the members of the type that it extends, in which `this` stands for the type parameter.
  fn member_of_constraint(&mut self, constraint: &Type, name: &Atom, object: &Type) -> Option<Type> {
    let types: Vec<_> = constraint
      .members()
      .iter()
      .map(|ty| match ty {
        Type::Object(scope) => {
          let member = self.property(*scope, name)?;
          self.received(member, object)
        }
        ty => self.member(ty, name),
      })
      .collect();
    Type::union(types)
  }

  /// The type of `object.name`. An index signature does not hide a member of all objects there, unlike in `object["name"]`.
  pub(super) fn named_member(&mut self, ty: &Type, name: &Atom) -> Option<Type> {
    match ty.plain() {
      Type::Object(scope) if super::library::is_object_member(name) => match self.declared_property(*scope, name) {
        Property::Known(ty) => Some(ty),
        _ => None,
      },
      ty => self.member(ty, name),
    }
  }

  fn own_property(&mut self, scope: usize, name: &Atom) -> Option<Option<Type>> {
    self.read_enum(scope);
    self.read_computed(scope);
    if let Some(shape) = self.inference.shapes.get_mut(&scope) {
      if let Some(field) = shape.names.get_mut(name) {
        if let Field::Known(ty) = field {
          let ty = ty.clone();
          self.recall(&CacheKey::Field(scope, name.clone()));
          return Some(ty);
        }
        // A cycle has no type.
        let field = std::mem::replace(field, Field::Known(None));
        let ty = self.declaration(|symbols| symbols.field_of(scope, name, field.clone()));
        let is_open = ty.is_none() || self.has_open_type(&field);
        if let Some(shape) = self.inference.shapes.get_mut(&scope) {
          shape.names.insert(name.clone(), Field::Known(ty.clone()));
          if is_open && matches!(field, Field::Mapped(..) | Field::Signature(..)) {
            shape.unread.insert(name.clone(), field.clone());
          }
        }
        self
          .inference
          .unsettle(CacheKey::Field(scope, name.clone()), Unread::Field(field));
        return Some(ty);
      }
      let member = Self::built_in_member(shape, scope, name);
      if member.is_some() {
        return member;
      }
    }
    if name == "prototype"
      && let Some(instance) = self.inference.instances.get(&scope).copied()
    {
      return Some(match self.inference.class_params.get(&scope) {
        Some(params) => self.instance(scope, vec![Some(Type::Any); params.params.len()]),
        None => Some(Type::Object(instance)),
      });
    }
    let key = (scope, name.clone());
    if let Some(id) = self.inference.exported.get(&key).cloned() {
      return Some(self.declared(&id));
    }
    if let Some(scope) = self.object(&key) {
      return Some(Some(Type::Object(scope)));
    }
    self.is_declared(&key).then_some(None)
  }

  /// Whether some parts of the type of a property need the type arguments of a call.
  fn has_open_type(&mut self, field: &Field<'a>) -> bool {
    let Field::Signature(block, TsTypeElement::TsPropertySignature(prop)) = field else {
      return false;
    };
    let Some(annotation) = &prop.type_ann else { return false };
    let names = self.direct_parameters_in(*block, &annotation.type_ann);
    let mut parts = vec![];
    if !names.is_empty() {
      self.unknown_parts(*block, &annotation.type_ann, &names, &mut parts);
    }
    !parts.is_empty()
  }

  /// The scope of a base class or an interface.
  pub(super) fn base(&mut self, scope: usize, index: usize) -> Option<usize> {
    let shape = self.inference.shapes.get_mut(&scope)?;
    let (block, base) = shape.bases[index];
    // A cycle has no type.
    shape.bases[index].1 = Base::Unknown;
    let object = match base {
      Base::Object(object) => {
        shape.bases[index].1 = base;
        self.recall(&CacheKey::Base(scope, index));
        return Some(object);
      }
      Base::Unknown => return None,
      base => self.declaration(|symbols| {
        let ty = match base {
          Base::Class(base) => symbols.expression_type(block, base)?,
          Base::Instance(base, args) => symbols.base_instance(block, base, args)?,
          Base::Interface(base) => symbols.heritage(block, base)?,
          _ => return None,
        };
        match ty {
          ty @ (Type::Global(_) | Type::Library(_)) => symbols.library_base(&ty),
          Type::Object(object) => symbols.library_base(&ty).or(Some(object)),
          _ => None,
        }
      }),
    };
    self
      .inference
      .unsettle(CacheKey::Base(scope, index), Unread::Base(block, base));
    let shape = self.inference.shapes.get_mut(&scope)?;
    shape.bases[index].1 = object.map_or(Base::Unknown, Base::Object);
    object
  }

  pub(super) fn is_intersection(&self, scope: usize) -> bool {
    let shape = self.inference.shapes.get(&scope);
    shape.is_some_and(|shape| shape.kind == Kind::Intersection)
  }

  /// All objects that describe the parts of an intersection.
  pub(super) fn parts(&self, scope: usize) -> Vec<usize> {
    match self.inference.shapes.get(&scope) {
      Some(shape) if shape.kind == Kind::Intersection => {
        let bases = shape.bases.iter().filter_map(|(_, base)| match base {
          Base::Object(object) => Some(*object),
          _ => None,
        });
        bases.collect()
      }
      _ => vec![scope],
    }
  }

  /// The types of the parts of an intersection. An object of the library keeps its name there.
  pub(super) fn part_types(&self, scope: usize) -> Vec<Type> {
    let library = |scope: usize| self.inference.library_objects.get(&scope).cloned();
    let parts = self.parts(scope).into_iter();
    parts
      .map(|scope| library(scope).map_or(Type::Object(scope), Type::Library))
      .collect()
  }

  /// What is known about a member of an object.
  pub(super) fn find_property(&mut self, scope: usize, name: &Atom) -> Property {
    let mut scopes = vec![scope];
    let mut visited = HashSet::new();
    let mut is_closed = true;
    let mut is_callable = false;
    let mut has_index = false;
    while let Some(scope) = scopes.pop() {
      if visited.len() == MAX_TYPES {
        return Property::Unknown;
      }
      if !visited.insert(scope) {
        continue;
      }
      if let Some(ty) = self.own_property(scope, name) {
        // Such a method returns `this`, which is no longer the array itself.
        if returns_list(name) && visited.len() > 1 && matches!(ty, Some(Type::Method(..))) {
          let element = self.element(&Type::Object(scope));
          let library = self.library_interface("Array", &[element]).map(Type::Library);
          let base = library.and_then(|library| self.library_base(&library));
          return base.map_or(Property::Unknown, |base| self.find_property(base, name));
        }
        return ty.map_or(Property::Unknown, Property::Known);
      }
      if let Some(array) = self.augmented_list(scope) {
        scopes.push(array);
      }
      is_callable |= self.inference.is_callable(scope);
      let Some(shape) = self.inference.shapes.get(&scope) else {
        is_closed = false;
        continue;
      };
      if shape.is_open {
        return Property::Unknown;
      }
      has_index |= !shape.indexes.is_empty() || self.inference.is_enum(scope);
      if shape.kind == Kind::Intersection {
        return self.shared_property(scope, name);
      }
      is_closed &= shape.kind != Kind::Class || self.has_all_members(scope);
      for index in (0..shape.bases.len()).rev() {
        let Some(base) = self.base(scope, index) else {
          return Property::Unknown;
        };
        scopes.push(base);
      }
    }
    if has_index {
      match self.index_type(scope, &name_type(name)) {
        Property::Missing => {}
        property => return property,
      }
    }
    if is_callable {
      let kind = match self.signatures_of(&Type::Object(scope), SignatureKind::Call) {
        Some(signatures) if signatures.is_empty() => SignatureKind::Construct,
        _ => SignatureKind::Call,
      };
      if let Some(ty) = self.function_member(name, kind) {
        return Property::Known(ty);
      }
    }
    let inherited = self.inherited_object_property(name);
    if !matches!(inherited, Property::Missing) {
      inherited
    } else if !self.inference.library_objects.is_empty() && self.is_recent_member(visited, name) {
      Property::Unknown
    } else if is_closed {
      Property::Missing
    } else {
      Property::Unknown
    }
  }

  /// Whether a class or the type of its objects has no members that something else declares, such as a namespace with the
  /// same name.
  pub(super) fn has_all_members(&self, scope: usize) -> bool {
    let is_instance = self.inference.shapes.get(&scope).is_some_and(|shape| shape.is_instance);
    is_instance || self.inference.instances.contains_key(&scope)
  }

  /// The type of a property that an object declares by its name, not by an index signature or as an element of an array.
  pub(super) fn explicit_property(&mut self, scope: usize, name: &Atom) -> Property {
    if self.is_intersection(scope) {
      return match self.combined_property(scope, name, Self::own_explicit_property) {
        Property::Missing => self.combined_property(scope, name, Self::explicit_property),
        property => property,
      };
    }
    if name == "prototype" && self.inference.instances.contains_key(&scope) {
      return self.find_property(scope, name);
    }
    let is_index = is_numeric(name);
    let mut is_indexed = false;
    let mut is_declared = false;
    let scopes = self.lineage(scope);
    let is_recent = !self.inference.library_objects.is_empty() && self.is_recent_member(scopes.iter().copied(), name);
    for scope in scopes {
      let Some(shape) = self.inference.shapes.get(&scope) else {
        is_declared = true;
        continue;
      };
      if shape.names.contains_key(name) {
        return self.find_property(scope, name);
      }
      is_indexed |= !shape.indexes.is_empty() || self.inference.is_enum(scope) || (is_index && shape.is_list());
      is_declared |= Self::built_in_member(shape, scope, name).is_some();
    }
    if is_indexed {
      return if is_recent {
        Property::Unknown
      } else {
        Property::Missing
      };
    }
    match self.find_property(scope, name) {
      // This is a member of all objects.
      Property::Known(_) if !is_declared && super::library::is_object_member(name) => Property::Missing,
      property => property,
    }
  }

  /// The same without the members that all functions have.
  fn own_explicit_property(&mut self, scope: usize, name: &Atom) -> Property {
    let is_inherited = super::library::is_function_member(name) && !self.is_intersection(scope) && {
      let scopes = self.lineage(scope);
      let mut shapes = scopes.iter().map(|scope| self.inference.shapes.get(scope));
      shapes
        .all(|shape| shape.is_some_and(|shape| !shape.is_list() && !shape.is_open && !shape.names.contains_key(name)))
    };
    if is_inherited {
      Property::Missing
    } else {
      self.explicit_property(scope, name)
    }
  }

  /// A member of an intersection has all types that its parts give it. An index only counts if no part has its name.
  fn shared_property(&mut self, scope: usize, name: &Atom) -> Property {
    match self.explicit_property(scope, name) {
      Property::Missing => {}
      property => return property,
    }
    match self.index_type(scope, &name_type(name)) {
      Property::Missing => self.combined_property(scope, name, Self::find_property),
      property => property,
    }
  }

  fn combined_property(
    &mut self,
    scope: usize,
    name: &Atom,
    find: impl Fn(&mut Self, usize, &Atom) -> Property,
  ) -> Property {
    let mut types: Vec<Type> = vec![];
    for part in self.parts(scope) {
      match find(self, part, name) {
        // A call uses the first of several methods, but one of the arrays can be `readonly`.
        Property::Known(Type::Method(..)) if types.iter().any(|ty| matches!(ty, Type::Method(..))) => {
          if super::library::is_mutating(name) {
            return Property::Unknown;
          }
        }
        Property::Known(ty) => types.push(ty),
        Property::Missing => {}
        Property::Unknown => return Property::Unknown,
      }
    }
    if returns_list(name)
      && let Some(ty) = types.iter_mut().find(|ty| matches!(ty, Type::Method(..)))
      && let Type::Method(list, _) = *ty
    {
      // Such a method returns `this`, which has all parts.
      match self.method_of_list(list, name, &Type::Object(scope)) {
        Some(method) => *ty = method,
        None => return Property::Unknown,
      }
    }
    if types.len() < 2 {
      return types.pop().map_or(Property::Missing, Property::Known);
    }
    // All of them together tell whether they exclude each other.
    let ty = self.intersection(types.into_iter().map(Some));
    ty.map_or(Property::Unknown, Property::Known)
  }

  pub(super) fn property(&mut self, scope: usize, name: &Atom) -> Option<Type> {
    match self.find_property(scope, name) {
      Property::Known(ty) => Some(ty),
      Property::Missing => Some(Type::fixed(Literal::Undefined)),
      Property::Unknown => None,
    }
  }

  /// Find out which members the computed names of an object declare.
  pub(super) fn read_computed(&mut self, scope: usize) {
    let Some(shape) = self.inference.shapes.get_mut(&scope) else {
      return;
    };
    for (block, expr, field) in std::mem::take(&mut shape.computed) {
      let names = self.declaration(|symbols| {
        let ty = symbols.expression_type(block, expr);
        Some((symbols.names(block, expr), ty))
      });
      let Some(shape) = self.inference.shapes.get_mut(&scope) else {
        return;
      };
      match names {
        Some((Names::None, Some(Type::Unique(symbol)))) => shape.declare(symbol.name(), field),
        Some((Names::Known(name), ty)) => {
          if let Some(kind) = ty.as_ref().and_then(key_kind) {
            shape.key_kinds.insert(name.clone(), kind);
          }
          shape.declare(name, field);
        }
        Some((Names::None, _)) => {}
        _ => shape.is_open = true,
      }
    }
  }

  /// The type of a member of an object, which can also follow from the code that assigns it.
  pub(super) fn field_of(&mut self, scope: usize, name: &Atom, field: Field<'a>) -> Option<Type> {
    // With type arguments, the code is the one of the class itself.
    if let Field::Class(block, _) = field
      && let Some(class) = self.inference.shapes.get(&scope).and_then(|shape| shape.class)
      && class != scope
      && self.inference.assigned_fields.contains_key(&(class, name.clone()))
    {
      let shape = self.inference.shapes.get(&class)?;
      let ty = if shape.privates.contains_key(name) {
        self.private_property(class, name)
      } else {
        self.property(class, name)
      };
      return self.with_arguments(&ty?, block);
    }
    match self.inference.assigned_fields.get(&(scope, name.clone())) {
      Some(class) => {
        let ty = self.assigned_field(*class, name, *class == scope);
        if field.is_optional() { Type::optional(ty) } else { ty }
      }
      None => self.field(field),
    }
  }

  pub(super) fn field(&mut self, field: Field<'a>) -> Option<Type> {
    let optional = |ty: Option<Type>, optional: bool| if optional { Type::optional(ty) } else { ty };
    match field {
      Field::Assigned(block, expr) => self.expression_type(block, expr).map(Type::widen),
      Field::Binding(id) => self.declared(&id),
      Field::Class(block, member) => self.class_field(block, member),
      Field::Element(scope) => self.element(&Type::Object(scope)),
      Field::Getter(function) => self.return_type(function),
      Field::Intersection(fields) => {
        let types: Vec<_> = fields.into_iter().map(|field| self.field(field)).collect();
        self.intersection(types)
      }
      Field::Known(ty) => ty,
      Field::Mapped(block, ty, is_optional) => {
        let ty = self.type_of(block, ty?);
        match is_optional {
          // `void` already has the value.
          Some(true)
            if !ty
              .as_ref()
              .is_some_and(|ty| ty.members().iter().any(Type::is_undefined)) =>
          {
            Type::optional(ty)
          }
          Some(false) => ty.map(|ty| ty.without(Type::is_undefined)),
          _ => ty,
        }
      }
      Field::Overloads(fields) => {
        let is_optional = fields.iter().any(Field::is_optional);
        let mut functions = vec![];
        let mut previous = None;
        for field in fields {
          let has_body = field.has_body();
          let is_implementation = has_body == Some(true) && previous == Some(false);
          previous = has_body;
          if is_implementation {
            continue;
          }
          match self.field(field)?.without(Type::is_undefined) {
            Type::Function(function) => functions.push(function),
            _ => return None,
          }
        }
        let ty = self.shape(Shape {
          calls: functions,
          ..Shape::object()
        });
        optional(Some(ty), is_optional)
      }
      Field::Parameter(block, param) => {
        let id = parameter_name(param)?;
        let ty = match &id.type_ann {
          Some(annotation) => self.type_of(block, &annotation.type_ann),
          None if let Some(parent) = self.generic_block(block) => {
            let ty = self.field(Field::Parameter(parent, param))?;
            return self.with_arguments(&ty, block);
          }
          None => self
            .expression_type(block, &param.param.as_assign()?.right)
            .map(Type::widen),
        };
        optional(ty, id.optional)
      }
      Field::Property(scope, name, is_optional) => {
        let ty = self.property(scope, &name);
        match is_optional {
          Some(true) => Type::optional(ty),
          Some(false) if self.is_optional(scope, &name) => ty.map(|ty| ty.without(Type::is_undefined)),
          _ => ty,
        }
      }
      Field::Signature(block, member) => match member {
        TsTypeElement::TsGetterSignature(getter) => self.type_of(block, &getter.type_ann.as_ref()?.type_ann),
        TsTypeElement::TsMethodSignature(method) => {
          let signature = Signature {
            block,
            annotation: method.type_ann.as_ref().map(|annotation| &*annotation.type_ann),
            declaration: self
              .inference
              .method_declarations
              .get(&address(method))
              .cloned()
              .unwrap_or_default(),
            is_method: true,
            type_params: method.type_params.as_deref(),
            ..Default::default()
          };
          let function = self.inference.add_signature(signature.with_params(&method.params));
          optional(Some(Type::Function(function)), method.optional)
        }
        TsTypeElement::TsPropertySignature(prop) => {
          let ty = self.type_of(block, &prop.type_ann.as_ref()?.type_ann);
          optional(ty, prop.optional)
        }
        TsTypeElement::TsSetterSignature(setter) => self.type_of(block, Parameter::of_type(&setter.param).annotation?),
        _ => None,
      },
      Field::Union(fields) => {
        let types: Vec<_> = fields.into_iter().map(|field| self.field(field)).collect();
        Type::union(types)
      }
    }
  }

  /// Whether a type in this scope can have type parameters of the code around it, or type arguments.
  pub(super) fn is_generic_code(&self, block: usize) -> bool {
    self.inference.has_all_parameters || self.is_generic_function_code(block)
  }

  /// The same for the code of a function, which only has the type parameters around it.
  pub(super) fn is_generic_function_code(&self, block: usize) -> bool {
    let mut blocks = std::iter::successors(Some(block), |block| self.parent_block(*block));
    blocks
      .any(|block| self.inference.generic_blocks.contains(&block) || self.inference.type_arguments.contains_key(&block))
  }

  /// The scope of a generic class or function around a scope with type arguments for it.
  pub(super) fn generic_block(&self, mut block: usize) -> Option<usize> {
    let has_arguments = |block: usize| self.inference.type_arguments.contains_key(&block);
    if !has_arguments(block) {
      return None;
    }
    while has_arguments(block) {
      block = self.parent_block(block)?;
    }
    Some(block)
  }

  /// The type of a member of a class.
  fn class_field(&mut self, block: usize, member: &'a ClassMember) -> Option<Type> {
    let (annotation, value, readonly, is_static, is_optional) = match member {
      ClassMember::AutoAccessor(accessor) => (
        &accessor.type_ann,
        accessor.value.as_deref(),
        false,
        accessor.is_static,
        false,
      ),
      ClassMember::ClassProp(prop) => (
        &prop.type_ann,
        prop.value.as_deref(),
        prop.readonly,
        prop.is_static,
        prop.is_optional,
      ),
      ClassMember::Method(method) => {
        return self.class_method(block, &method.function, method.kind, method.is_optional);
      }
      ClassMember::PrivateMethod(method) => {
        return self.class_method(block, &method.function, method.kind, method.is_optional);
      }
      ClassMember::PrivateProp(prop) => (
        &prop.type_ann,
        prop.value.as_deref(),
        prop.readonly,
        prop.is_static,
        prop.is_optional,
      ),
      _ => return None,
    };
    let ty = if let Some(annotation) = annotation {
      let ty = self.annotated_type(block, &annotation.type_ann);
      if member.is_class_prop() && annotation.type_ann.is_ts_conditional_type() {
        // TypeScript applies the type of `this` to such a member, which reads the type again.
        ty.map(Type::unchecked)
      } else {
        ty
      }
    } else if let Some(parent) = self.generic_block(block) {
      let ty = self.class_field(parent, member)?;
      return self.with_arguments(&ty, block);
    } else {
      let value = value?;
      let ty = self.expression_type(block, value)?;
      Some(match &ty {
        _ if readonly
          && is_static
          && let Some(symbol) = self.new_symbol(block, value) =>
        {
          Type::Unique(symbol)
        }
        Type::Unique(_) => Type::Symbol,
        _ => {
          let ty = if readonly { ty } else { ty.widen() };
          self.normalized(ty)
        }
      })
    };
    if is_optional { Type::optional(ty) } else { ty }
  }

  fn class_method(
    &mut self,
    block: usize,
    function: &'a Function,
    kind: MethodKind,
    is_optional: bool,
  ) -> Option<Type> {
    let body = FunctionBody::Function(function);
    // The arguments of a generic class only count in its annotations.
    let index = if self.inference.type_arguments.contains_key(&block) {
      self.inference.add_signature(Signature {
        block,
        annotation: body.return_type(),
        body: body.has_body().then_some(body),
        params: body.params().into_iter().map(Parameter::new).collect(),
        receiver: body.receiver(),
        type_params: body.type_params(),
        ..Default::default()
      })
    } else {
      self.inference.add_function(block, body)
    };
    let declaration = self.inference.method_declarations.get(&body.address());
    self.inference.functions[index].declaration = declaration.cloned().unwrap_or_default();
    self.inference.functions[index].is_method = true;
    match kind {
      // The type `this` stands for the object that the program reads the member from.
      MethodKind::Getter => self.own_return_type(index),
      MethodKind::Method => {
        let ty = Some(Type::Function(index));
        if is_optional { Type::optional(ty) } else { ty }
      }
      MethodKind::Setter => self.setter_type(block, function.params.first().map(|param| &param.pat)),
    }
  }

  /// A property with only a setter has the type of its parameter.
  fn setter_type(&mut self, block: usize, param: Option<&'a Pat>) -> Option<Type> {
    self.type_of(block, pattern_annotation(param?)?)
  }

  /// The members that a spread or a rest element copies from an object. The prototype of a class has its methods and
  /// accessors, and only the class itself can use its private and protected members.
  fn copied_members(&mut self, scope: usize) -> Option<CopiedMembers<'a>> {
    let undefined = || Field::Known(Some(Type::fixed(Literal::Undefined)));
    self.read_computed(scope);
    let shape = self.inference.shapes.get(&scope)?;
    if shape.kind == Kind::Object && shape.bases.is_empty() {
      if shape.names.len() > MAX_TYPES {
        return None;
      }
      let fields = shape.names.iter().map(|(name, field)| {
        let is_setter = shape.setters.contains(name);
        let field = if is_setter { undefined() } else { field.clone() };
        (name.clone(), field)
      });
      return Some(CopiedMembers {
        fields: fields.collect(),
        indexes: shape.indexes.clone(),
        is_open: shape.is_open,
        key_kinds: shape
          .key_kinds
          .iter()
          .map(|(name, kind)| (name.clone(), kind.copied()))
          .collect(),
        optionals: shape.optionals.clone(),
      });
    }
    let is_class = |scope: &usize| self.inference.instances.contains_key(scope);
    if self.inference.library_objects.contains_key(&scope)
      || self.is_intersection(scope) && self.parts(scope).iter().any(is_class)
    {
      return None;
    }
    let keys = self.keys(scope)?;
    let mut members = CopiedMembers {
      fields: vec![],
      indexes: keys.indexes.clone(),
      is_open: false,
      key_kinds: BTreeMap::new(),
      optionals: BTreeSet::new(),
    };
    for name in &keys.names {
      let mut is_copied = true;
      let mut field = Field::Property(scope, name.clone(), None);
      for part in self.parts(scope) {
        // The nearest declaration of a name counts.
        for scope in self.lineage(part) {
          let Some(shape) = self.inference.shapes.get(&scope) else {
            continue;
          };
          if self.inference.library_objects.contains_key(&scope) {
            return None;
          }
          if shape.names.contains_key(name) {
            is_copied &= !shape.inherited.contains(name);
            if shape.setters.contains(name) {
              field = undefined();
            }
            if let Some(kind) = shape.key_kinds.get(name) {
              members.key_kinds.insert(name.clone(), kind.copied());
            }
            break;
          }
        }
      }
      if is_copied {
        if self.is_optional(scope, name) {
          members.optionals.insert(name.clone());
        }
        members.fields.push((name.clone(), field));
      }
    }
    Some(members)
  }

  /// Copy the remaining properties into a mutable object, widening fresh literals from the initializer. Each member of a
  /// union has a copy of its own.
  fn object_rest(&mut self, ty: &Type, excluded: &ExcludedNames) -> Option<Type> {
    if ty.is_any() {
      return Some(Type::Any);
    }
    let types = ty.without_nullish();
    let types = types.members().iter().map(|ty| self.member_rest(ty, excluded));
    let types: Vec<_> = types.collect();
    if types.is_empty() {
      return None;
    }
    Type::union(types)
  }

  fn member_rest(&mut self, ty: &Type, excluded: &ExcludedNames) -> Option<Type> {
    let (Type::Object(scope) | Type::This(scope)) = ty.plain() else {
      return None;
    };
    if excluded.is_unknown {
      return None;
    }
    let source = self.copied_members(*scope)?;
    let mut rest = Shape {
      has_receiver: matches!(ty.plain(), Type::This(_)),
      indexes: source.indexes,
      is_open: source.is_open,
      ..Shape::object()
    };
    for (name, field) in source.fields {
      if excluded.names.contains(&name) {
        continue;
      }
      if let Some(kind) = source.key_kinds.get(&name) {
        rest.key_kinds.insert(name.clone(), *kind);
      }
      if source.optionals.contains(&name) {
        rest.optionals.insert(name.clone());
      }
      let field = match field {
        Field::Known(ty) => Field::Known(ty.map(Type::widen)),
        field => field,
      };
      rest.names.insert(name, field);
    }
    Some(self.shape(rest))
  }

  /// The properties of an object that is copied into another one.
  pub(super) fn spread(&mut self, source: Option<Type>, shape: &mut Shape<'a>, is_constant: bool) {
    shape.has_receiver |= matches!(source, Some(Type::This(_)));
    let source = match source.as_ref().map(Type::plain) {
      Some(Type::Object(scope)) => self.copied_members(*scope),
      _ => None,
    };
    let Some(source) = source else {
      return shape.invalidate();
    };
    let CopiedMembers {
      fields,
      key_kinds,
      optionals,
      ..
    } = source;
    if source.is_open || !source.indexes.is_empty() {
      shape.invalidate();
    }
    for (name, field) in fields {
      shape.declare_key(&name, key_kinds.get(&name).copied());
      let ty = match field {
        Field::Known(ty) => ty,
        field => self.declaration(|symbols| symbols.field(field)),
      };
      // An optional property can leave the earlier one.
      let ty = match (&ty, shape.names.get(&name)) {
        (Some(ty), Some(Field::Known(known))) if ty.members().iter().any(Type::is_undefined) => {
          Type::union([Some(ty.without(Type::is_undefined)), known.clone()])
        }
        (_, None) if optionals.contains(&name) => {
          shape.optionals.insert(name.clone());
          ty
        }
        _ => ty,
      };
      if !optionals.contains(&name) {
        shape.optionals.remove(&name);
      }
      let ty = if is_constant { ty } else { ty.map(Type::widen) };
      shape.spread.insert(name.clone());
      shape.names.insert(name, Field::Known(ty));
    }
  }

  /// The element at a position of a value that a pattern takes apart.
  pub(super) fn element_at(&mut self, ty: &Type, index: usize) -> Option<Type> {
    if let Type::Union(types) = ty {
      if let Some(element) = self.element_after_tuples(ty, &index.to_string().into()) {
        return element;
      }
      let types: Vec<_> = types.iter().map(|ty| self.element_at(ty, index)).collect();
      return Type::union(types);
    }
    match ty {
      Type::Literal(Literal::String(_), _) | Type::String | Type::Template(_) => Some(Type::String),
      ty => self.member(ty, &index.to_string().into()),
    }
  }

  /// The type of each value that `for...of` reads.
  pub(super) fn element(&mut self, ty: &Type) -> Option<Type> {
    let scope = match ty.plain() {
      ty if ty.is_any() => return Some(Type::Any),
      Type::Library(_) => return self.iteration(ty, false)?.yielded,
      Type::Literal(Literal::String(_), _) | Type::String | Type::Template(_) => return Some(Type::String),
      Type::Object(scope) => *scope,
      Type::Union(types) => {
        let types: Vec<_> = types.iter().map(|ty| self.element(ty)).collect();
        return Type::union(types);
      }
      _ => return None,
    };
    let shape = self.inference.shapes.get(&scope)?;
    if !shape.is_list() && shape.element.is_none() {
      // An interface or a class can extend an array. An intersection can have several of them.
      return match self.lists_of(scope).as_slice() {
        [list] => self.element(&Type::Object(*list)),
        [] => self.iteration(ty, false)?.yielded,
        _ => None,
      };
    }
    if let Some(element) = &shape.element {
      return element.clone();
    }
    if shape.kind != Kind::Tuple || shape.is_open {
      return None;
    }
    let mut element = shape.tail.as_ref().map_or_else(|| Some(Type::never()), Tail::ty);
    let fields: Vec<_> = shape.names.values().cloned().collect();
    for field in fields {
      if element.is_none() {
        break;
      }
      let ty = self.declaration(|symbols| symbols.field(field));
      element = Type::union([element, ty]);
    }
    self.inference.shapes.get_mut(&scope)?.element = Some(element.clone());
    element
  }

  /// The single members of a type.
  pub(super) fn expand(&mut self, ty: &Type) -> Vec<Type> {
    let mut members = vec![];
    for ty in ty.members() {
      match ty {
        Type::Enum(scope) => {
          self.read_enum(*scope);
          match self.inference.enum_members.get(scope) {
            Some(values) if values.len() <= MAX_TYPES => members.extend(values.iter().cloned()),
            _ => members.push(ty.clone()),
          }
        }
        ty => members.push(ty.clone()),
      }
    }
    members
  }

  /// The names of the members of an enum in the order of their declarations.
  pub(crate) fn enum_member_names(&self, scope: usize) -> Vec<(Atom, Wtf8Atom)> {
    let enums = self.inference.enums.get(&scope).into_iter().flatten();
    let members = enums.flat_map(|enumeration| &enumeration.decl.members);
    members
      .map(|member| {
        let key = enum_member_name(member);
        let text = match &member.id {
          TsEnumMemberId::Str(s) => s.value.clone(),
          TsEnumMemberId::Ident(_) => key.clone().into(),
        };
        (key, text)
      })
      .collect()
  }

  /// Use the same values for constant substitution and type inference, including implicit increments.
  pub(crate) fn enum_literal(&mut self, scope: usize, name: &Atom) -> Option<Expr> {
    self.read_enum(scope);
    let Field::Known(Some(Type::Literal(value, _))) = self.inference.shapes.get(&scope)?.names.get(name)? else {
      return None;
    };
    match value {
      // TypeScript prints either signed zero as the numeric literal 0.
      Literal::Number(value) if value.0 == 0.0 => Some(0.0.into()),
      Literal::Number(value) if value.0.is_finite() => Some(value.0.into()),
      Literal::Surrogate(text) => Some(Str::from(text.clone()).into()),
      Literal::String(text) => Some(Str::from(text.clone()).into()),
      _ => None,
    }
  }

  pub(super) fn read_enum(&mut self, scope: usize) {
    if self.inference.enum_members.contains_key(&scope) {
      return;
    }
    let Some(enums) = self.inference.enums.get(&scope).cloned() else {
      return;
    };
    self.inference.enum_members.insert(scope, vec![]);
    self.inference.shapes.entry(scope).or_insert_with(Shape::object);
    let mut members = vec![];
    self.declaration(|symbols| {
      let parent = symbols.inference.enumeration.replace(scope);
      let mut values = HashSet::new();
      for enumeration in enums {
        let decl = enumeration.decl;
        let has_numbers = !enumeration.is_ambient || decl.is_const;
        let mut next = Some(0.0);
        for member in &decl.members {
          let value = match member.init.as_deref() {
            Some(init) => symbols.fold(enumeration.block, init),
            // Other code can give the members of a declared enum any numbers.
            None => next.filter(|_| has_numbers).map(Literal::number),
          };
          next = match value {
            Some(Literal::Number(value)) => Some(value.0 + 1.0),
            _ => None,
          };
          let name = enum_member_name(member);
          let value = value.unwrap_or_else(|| Literal::Computed(name.clone()));
          // Members with the same value have the same type.
          let is_new = values.insert(value.clone());
          let origin = Origin::Member {
            owner: scope,
            fresh: true,
          };
          let ty = Type::Literal(value, origin);
          if is_new {
            members.push(ty.clone().fix());
          }
          if let Some(shape) = symbols.inference.shapes.get_mut(&scope) {
            shape.names.insert(name, Field::Known(Some(ty)));
          }
        }
      }
      symbols.inference.enumeration = parent;
      Some(())
    });
    self.inference.enum_members.insert(scope, members);
    self.inference.unsettle(CacheKey::Enum(scope), Unread::None);
  }

  /// Whether TypeScript treats two enums alike, which also applies to different ones with the same name.
  pub(super) fn is_same_enum(&mut self, first: usize, second: usize) -> bool {
    if first == second {
      return true;
    }
    self.read_enum(first);
    self.read_enum(second);
    self.inference.is_similar_enum(first, second)
  }

  /// The value of a constant expression in an enum or a template.
  pub(super) fn fold(&mut self, block: usize, mut expr: &'a Expr) -> Option<Literal> {
    // A long concatenation nests on the left.
    let mut operands = vec![];
    while let Expr::Bin(BinExpr { op, left, right, .. }) = expr.unwrap_parens() {
      operands.push((*op, right));
      expr = left;
    }
    let mut value = match expr.unwrap_parens() {
      Expr::Ident(id) => self.fold_name(block, id)?,
      Expr::Lit(Lit::Num(value)) => Literal::number(value.value),
      Expr::Lit(Lit::Str(value)) => string_literal(value.value.clone()),
      Expr::Member(member) => self.fold_member(block, member)?,
      Expr::OptChain(chain) => self.fold_member(block, chain.base.as_member()?)?,
      Expr::Tpl(template) => {
        let mut parts = vec![];
        for (index, quasi) in template.quasis.iter().enumerate() {
          parts.push(quasi.cooked.clone()?);
          if let Some(expr) = template.exprs.get(index) {
            parts.push(literal_text(self.nested(|symbols| symbols.fold(block, expr))?)?);
          }
        }
        concatenate(parts)?
      }
      Expr::Unary(unary) => match (unary.op, self.nested(|symbols| symbols.fold(block, &unary.arg))?) {
        (UnaryOp::Minus, Literal::Number(value)) => Literal::number(-value.0),
        (UnaryOp::Plus, value @ Literal::Number(_)) => value,
        (UnaryOp::Tilde, Literal::Number(value)) => Literal::number(*!JsNumber::from(value.0)),
        _ => return None,
      },
      _ => return None,
    };
    for (op, operand) in operands.into_iter().rev() {
      value = binary(op, value, self.nested(|symbols| symbols.fold(block, operand))?)?;
    }
    Some(value)
  }

  fn fold_member(&mut self, block: usize, member: &'a MemberExpr) -> Option<Literal> {
    let Type::Object(scope) = self.expression_type(block, &member.obj)? else {
      return None;
    };
    let name = match &member.prop {
      MemberProp::Ident(name) => name.sym.clone(),
      MemberProp::Computed(key) => self.nested(|symbols| symbols.fold(block, &key.expr))?.name()?,
      _ => return None,
    };
    self.fold_property(scope, name)
  }

  fn fold_property(&mut self, scope: usize, name: Atom) -> Option<Literal> {
    if self.inference.is_enum(scope) {
      return match self.property(scope, &name)? {
        Type::Literal(value, Origin::Member { .. }) => Some(value),
        _ => None,
      };
    }
    let id = self.inference.exported.get(&(scope, name))?.clone();
    self.fold_binding(id)
  }

  fn fold_name(&mut self, block: usize, id: &Ident) -> Option<Literal> {
    if let Some(scope) = self.inference.enumeration
      && let Some(Field::Known(ty)) = self.inference.shapes.get(&scope)?.names.get(&id.sym)
    {
      return match ty {
        Some(Type::Literal(value, _)) => Some(value.clone()).filter(|value| value.name().is_some()),
        _ => None,
      };
    }
    let Some(id) = self.binding(block, id) else {
      return match id.sym.as_str() {
        "Infinity" => Some(Literal::number(f64::INFINITY)),
        "NaN" => Some(Literal::number(f64::NAN)),
        _ => None,
      }
      .filter(|_| self.is_unresolved(id));
    };
    self.fold_binding(id)
  }

  fn fold_binding(&mut self, id: Id) -> Option<Literal> {
    if let Some(value) = self.inference.folded.get(&id) {
      return value.clone();
    }
    self.inference.folded.insert(id.clone(), None);
    let enumeration = self.inference.enumeration.take();
    let value = self.declaration(|symbols| symbols.fold_initializer(&id));
    self.inference.enumeration = enumeration;
    self.inference.folded.insert(id.clone(), value.clone());
    self.inference.unsettle(CacheKey::Folded(id), Unread::None);
    value
  }

  fn fold_initializer(&mut self, id: &Id) -> Option<Literal> {
    if let Some(Binding::Alias(block, name)) = self.inference.bindings.get(id) {
      let (block, name) = (*block, *name);
      return match name {
        TsEntityName::Ident(id) => self.fold_name(block, id),
        TsEntityName::TsQualifiedName(path) => {
          let Type::Object(scope) = self.entity(block, &path.left)? else {
            return None;
          };
          self.fold_property(scope, path.right.sym.clone())
        }
      };
    }
    let Variable {
      block,
      pat: Pat::Ident(BindingIdent { type_ann: None, .. }),
      value: Value::Expr(init),
      kind: VariableKind::Const,
    } = *self.variable_of(id)?
    else {
      return None;
    };
    self.fold(block, init)
  }

  /// The members that a computed name declares.
  pub fn names(&mut self, block: usize, expr: &'a Expr) -> Names {
    let Some(ty) = self.expression_type(block, expr) else {
      return Names::Unknown;
    };
    let members = self.expand(&ty);
    let name = |ty: &Type| match ty {
      Type::Literal(value, _) => value.name(),
      _ => None,
    };
    match members.as_slice() {
      [Type::Parameter(_)] => Names::Unknown,
      [ty] if ty.is_recent() => Names::Unknown,
      [ty] => name(ty).map_or(Names::None, Names::Known),
      members => {
        let names: Vec<_> = members.iter().filter_map(name).collect();
        if names.is_empty() {
          Names::None
        } else {
          Names::OneOf(names)
        }
      }
    }
  }

  /// The type that a type parameter extends, also through other ones.
  pub(super) fn constraint_of(&mut self, id: &Id) -> Option<Type> {
    let mut id = id.clone();
    let mut visited = HashSet::new();
    while visited.insert(id.clone()) {
      let Some(TypeName::Parameter(block, Some(constraint))) = self.inference.type_names.get(&id) else {
        return None;
      };
      let (block, constraint) = (*block, *constraint);
      match self.type_of(block, constraint)? {
        Type::Parameter(next) => id = next,
        ty => return Some(ty),
      }
    }
    None
  }

  /// The type of an expression in the function that has it. A type parameter counts as the type that it extends.
  fn constrained_type(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    let has_constraints = std::mem::replace(&mut self.inference.has_constraints, true);
    let ty = self.expression_type(block, expr);
    let types = ty.map(|ty| {
      let types = ty.members().iter().map(|ty| match (ty, ty.as_parameter()) {
        (Type::Parameter(_), Some(id)) => self.constraint_of(id),
        (_, Some(id)) => {
          let constraint = self.constraint_of(id)?;
          self.non_nullish(&constraint)
        }
        (ty, None) if self.is_member_access(ty) => self.with_constraints(ty),
        (ty, None) => Some(ty.clone()),
      });
      types.collect::<Vec<_>>()
    });
    self.inference.has_constraints = has_constraints;
    Type::union(types?)
  }

  /// The type of an object, apart from null and undefined.
  pub(crate) fn type_of_object(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    let ty = self.request(|symbols| symbols.constrained_type(block, expr))?;
    Some(ty.without_nullish())
  }

  /// Whether a name comes from another file, which cannot have the types of this one.
  pub(crate) fn is_imported(&self, block: usize, id: &Ident) -> bool {
    self.binding(block, id).is_none() && !self.is_unresolved(id)
  }

  /// The names that a computed key can have, also the ones of symbols. TypeScript finds no constant enum with any other key.
  pub(crate) fn key_name(&mut self, block: usize, expr: &'a Expr) -> Names {
    let members = self.request(|symbols| {
      let ty = symbols.constrained_type(block, expr)?;
      Some(symbols.expand(&ty))
    });
    match members.as_deref() {
      None => Names::Unknown,
      Some(types) if types.iter().any(Type::is_recent) => Names::Unknown,
      Some(types) => {
        let names = types.iter().map(|ty| match ty {
          Type::Literal(value, _) => value.name(),
          Type::Unique(symbol) => Some(symbol.name()),
          _ => None,
        });
        match names.collect::<Option<Vec<_>>>() {
          Some(mut names) if names.len() == 1 => Names::Known(names.remove(0)),
          Some(names) if !names.is_empty() => Names::OneOf(names),
          _ => Names::None,
        }
      }
    }
  }

  /// The kind of the key of a property in an object literal, if it is no plain string.
  pub(super) fn kind_of_key(&mut self, block: usize, key: &'a PropName) -> Option<KeyKind> {
    match key {
      PropName::Computed(key) => match &*key.expr {
        Expr::Lit(value) => value.is_num().then_some(KeyKind::Number),
        expr => key_kind(&self.expression_type(block, expr)?),
      },
      key => key.is_num().then_some(KeyKind::Number),
    }
  }

  /// The name of a property in an object literal, whose key can be any expression.
  pub(super) fn object_key(&mut self, block: usize, key: &'a PropName) -> Names {
    match (member_name(key), key) {
      (MemberName::Known(name), _) => Names::Known(name),
      (_, PropName::Computed(computed)) => self.names(block, &computed.expr),
      _ => Names::None,
    }
  }

  /// Store a result that depends on the loops from `origin` on.
  pub(super) fn unsettle(&mut self, key: CacheKey, origin: usize) {
    self.inference.origin = origin;
    self.inference.unsettle(key, Unread::None);
  }

  /// The result of a function without type parameters. Its type is not known if it depends on the object of the call.
  pub(super) fn return_type(&mut self, function: usize) -> Option<Type> {
    let ty = self.own_return_type(function);
    let ty = ty.and_then(|ty| self.type_for_object(ty, function));
    self.without_receiver(ty)
  }

  /// The same, in which `this` can still stand for the object of the call.
  pub(super) fn own_return_type(&mut self, function: usize) -> Option<Type> {
    let signature = &mut self.inference.functions[function];
    if let Some(result) = signature.result.clone() {
      if result.is_none() && self.inference.unfinished_functions.contains(&function) {
        self.inference.unfinished_results += 1;
      }
      self.recall(&CacheKey::Function(function));
      return result;
    }
    // A recursive function has no type here.
    signature.result = Some(None);
    let (block, annotation, body) = (signature.block, signature.annotation, signature.body);
    let undecided = self.inference.undecided.len();
    self.inference.unfinished_functions.push(function);
    let result = self.declaration(|symbols| match (annotation, body) {
      (Some(annotation), _) => symbols.annotated_type(block, annotation),
      (None, Some(body)) if let Some(parent) = symbols.generic_block(block) => {
        // The code of a generic class is only read once.
        let function = symbols.inference.add_function(parent, body);
        let ty = symbols.own_return_type(function)?;
        symbols.with_arguments(&ty, block)
      }
      (None, Some(body)) => match symbols.inference.settled_results.get(&body.address()) {
        Some(ty) => Some(ty.clone()),
        None => symbols.returned_type(block, body),
      },
      (None, None) => Some(Type::Any),
    });
    self.inference.unfinished_functions.pop();
    for comparison in self.inference.undecided.split_off(undecided) {
      self.inference.assignable.remove(&comparison);
    }
    self.inference.functions[function].result = Some(result.clone());
    self.inference.unsettle(CacheKey::Function(function), Unread::None);
    result
  }

  /// Declare the variables in the body of a function and find out how it runs.
  pub(super) fn read_function(&mut self, block: usize, body: FunctionBody<'a>) {
    if !self.flow.functions.contains_key(&body.address()) {
      self.function_locals(block, body, None);
      super::builder::Builder::new(self, block).function(body);
    }
  }

  /// The types of the parameters without an annotation follow from the code that calls a function expression.
  pub(super) fn give_arguments(&mut self, function: usize, types: &[Option<Type>]) {
    let signature = &self.inference.functions[function];
    let (block, Some(body)) = (signature.block, signature.body) else {
      return;
    };
    self.read_function(block, body);
    for (pat, ty) in body.params().into_iter().zip(types) {
      if pattern_annotation(pat).is_some() || pat.is_rest() {
        continue;
      }
      for (id, ty) in self.parameter_bindings(block, pat, ty.clone()) {
        self.inference.types.entry(id).or_insert(ty);
      }
    }
  }

  /// Project an argument or a constructor default onto the names of its binding pattern.
  pub(super) fn parameter_bindings(&mut self, block: usize, pat: &'a Pat, ty: Option<Type>) -> Vec<(Id, Option<Type>)> {
    let mut parts = HashMap::new();
    let place = Place {
      block,
      is_assignment: false,
    };
    self.pattern_parts(place, &mut parts, pat, ty);
    let mut variables = PatternVariables(vec![]);
    pat.visit_with(&mut variables);
    variables
      .0
      .into_iter()
      .map(|(id, address)| (id, parts.remove(&address).flatten()))
      .collect()
  }

  /// The parameter that a function tests, and the type for which it returns a truthy value. The inner option is none if it tells nothing about the type.
  pub(super) fn tested_parameter(&mut self, function: usize, index: usize) -> Option<(usize, Option<Type>)> {
    let signature = self.inference.functions[function].clone();
    let Some(param) = signature.params.get(index) else {
      return Some((index, None));
    };
    match signature.annotation {
      Some(TsType::TsTypePredicate(TsTypePredicate {
        asserts: false,
        param_name: TsThisTypeOrIdent::Ident(tested),
        type_ann: Some(annotation),
        ..
      })) => {
        if Some(&tested.sym) != param.name.map(|id| &id.sym) {
          return Some((index, None));
        }
        if signature.type_params.is_some() {
          return None;
        }
        let ty = self.type_of(signature.block, &annotation.type_ann)?;
        Some((index, Some(ty)))
      }
      Some(_) => Some((index, None)),
      None => {
        // TypeScript infers that `v => v === "x"` is such a test, but not `v => v && v === "x"`, which can also return
        // an empty string. Only the first parameter counts that it says something about.
        let body = signature.body?;
        self.read_function(signature.block, body);
        let flow = self.flow.functions.get(&body.address())?;
        let is_expr = matches!(body, FunctionBody::Arrow(arrow) if arrow.body.is_expr());
        let ends = !is_expr && flow.end != UNREACHABLE;
        let returned = match flow.returns.as_slice() {
          [returned] if !flow.returns_nothing && !ends => *returned,
          _ => return Some((index, None)),
        };
        let boolean = Type::boolean();
        if !self.expression_type(signature.block, returned)?.is_same(&boolean) {
          return Some((index, None));
        }
        for (position, pat) in body.params().into_iter().enumerate().take(index + 1) {
          let Pat::Ident(id) = pat else { continue };
          let id = id.to_id();
          if self.declared(&id).is_some_and(|ty| ty.is_same(&boolean)) {
            continue;
          }
          let ty = self.refined_type(signature.block, &id, returned)?;
          if position == index || ty.is_some() {
            // The literals in the condition are no values of the result.
            return Some((index, ty.filter(|_| position == index).map(Type::fix)));
          }
        }
        Some((index, None))
      }
    }
  }

  /// An async function or a generator keeps its wrapper even when an inner type is unknown.
  fn returned_type(&mut self, block: usize, body: FunctionBody<'a>) -> Option<Type> {
    self.read_function(block, body);
    // The place of the function also tells what its result should be.
    let context = self.contextual_result(block, body);
    let result = self.returned_value(block, body, context, false);
    self.wrapped_result(block, body, result)
  }

  /// The result of a function that a call makes at once. The place of the call asks for the value that the function returns.
  pub(super) fn called_result(&mut self, block: usize, body: FunctionBody<'a>, expected: Option<Type>) -> Option<Type> {
    if let Some(ty) = self.inference.settled_results.get(&body.address()) {
      return Some(ty.clone());
    }
    self.read_function(block, body);
    let context = self.called_context(body, expected);
    let result = self.returned_value(block, body, context, true);
    self.wrapped_result(block, body, result)
  }

  fn wrapped_result(&mut self, block: usize, body: FunctionBody<'a>, mut result: Option<Type>) -> Option<Type> {
    if body.is_async() {
      result = result.and_then(|ty| self.awaited_result(&ty));
    }
    if body.is_generator() {
      self.generator_type(block, body, result)
    } else if body.is_async() {
      self.library_type(&"Promise".into(), &[result])
    } else {
      result
    }
  }

  /// The type that follows from the `return` statements of a function. `is_called` tells that the function itself has no place,
  /// so that the type of a single literal becomes wider.
  pub(super) fn returned_value(
    &mut self,
    block: usize,
    body: FunctionBody<'a>,
    context: ResultContext,
    is_called: bool,
  ) -> Option<Type> {
    let flow = self.flow.functions.get(&body.address())?;
    let (end, returns_nothing, returns) = (flow.end, flow.returns_nothing, flow.returns.clone());
    let is_arrow_expr = matches!(body, FunctionBody::Arrow(arrow) if arrow.body.is_expr());
    let returns_nothing = returns_nothing || (!is_arrow_expr && self.is_reachable(end));
    if returns.is_empty() {
      let is_expression = match body {
        FunctionBody::Arrow(_) => true,
        FunctionBody::Constructor(_) => false,
        FunctionBody::Function(_) => self.flow.function_expressions.contains(&body.address()),
      };
      return Some(if returns_nothing || !is_expression {
        Type::fixed(Literal::Void)
      } else {
        Type::never()
      });
    }
    let expected = match &context {
      ResultContext::None | ResultContext::Own => None,
      ResultContext::Type(ty) => Some(ty.clone()),
    };
    let has_const_place = matches!(&expected, Some(Some(ty)) if self.is_const_place(ty));
    let mut types = vec![];
    for value in returns {
      // A type parameter such as `const T` only keeps the literals in an array or an object that the function returns.
      let expected = if has_const_place && has_only_literals(value) {
        None
      } else {
        expected.clone()
      };
      types.push(self.initializer(block, value, expected));
    }
    if returns_nothing {
      types.push(Some(Type::fixed(Literal::Undefined)));
    }
    let ty = self.union_of_results(types)?;
    let ty = match context {
      ResultContext::None => self.returned_literal_type(ty, None),
      _ if is_called => self.returned_literal_type(ty, None),
      ResultContext::Own if ty.is_unit() => ty.fix(),
      ResultContext::Own => ty,
      // A single literal can become wider or not.
      ResultContext::Type(None) if ty.is_unit() && ty.clone().fix() != ty => return None,
      ResultContext::Type(expected) => self.returned_literal_type(ty, expected.as_ref()),
    };
    Some(self.normalized(ty))
  }
}

/// The types of the targets of a pattern by their addresses.
type Parts = HashMap<usize, Option<Type>>;

/// Where a pattern is.
#[derive(Clone, Copy)]
struct Place {
  block: usize,
  /// Whether its names have a type already.
  is_assignment: bool,
}

/// The variables of a pattern with the addresses of their names.
struct PatternVariables(Vec<(Id, usize)>);

impl Visit for PatternVariables {
  noop_visit_type!();

  fn visit_array_pat(&mut self, array: &ArrayPat) {
    self.0.push((pattern_id(address(array)), address(array)));
    array.visit_children_with(self);
  }

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.0.push((id.to_id(), address(&id.id)));
  }

  fn visit_object_pat(&mut self, object: &ObjectPat) {
    self.0.push((pattern_id(address(object)), address(object)));
    object.visit_children_with(self);
  }

  fn visit_expr(&mut self, _: &Expr) {}
}

/// What is known about a member of an object.
pub(super) enum Property {
  Known(Type),
  Missing,
  Unknown,
}

/// The declared type and the first value of a variable or a part of a pattern. The inner option is an unknown type.
struct Source {
  annotated: Option<Option<Type>>,
  /// Whether the place of a function tells the declared type. Then a default value adds its own type.
  is_contextual: bool,
  value: Option<Option<Type>>,
}

impl Source {
  fn map(&self, mut map: impl FnMut(&Type) -> Option<Type>) -> Self {
    let mut map = |ty: &Option<Option<Type>>| ty.as_ref().map(|ty| ty.as_ref().and_then(&mut map));
    Self {
      annotated: map(&self.annotated),
      is_contextual: self.is_contextual,
      value: map(&self.value),
    }
  }
}

pub(crate) fn pattern_annotation(pat: &Pat) -> Option<&TsType> {
  let annotation = match pat {
    Pat::Array(pat) => &pat.type_ann,
    Pat::Assign(pat) => return pattern_annotation(&pat.left),
    Pat::Ident(pat) => &pat.type_ann,
    Pat::Object(pat) => &pat.type_ann,
    Pat::Rest(pat) => &pat.type_ann,
    _ => return None,
  };
  annotation.as_ref().map(|annotation| &*annotation.type_ann)
}

fn binary(op: BinaryOp, left: Literal, right: Literal) -> Option<Literal> {
  let (Literal::Number(left), Literal::Number(right)) = (&left, &right) else {
    return if op == BinaryOp::Add {
      concatenate([literal_text(left)?, literal_text(right)?])
    } else {
      None
    };
  };
  let (left, right) = (JsNumber::from(left.0), JsNumber::from(right.0));
  let value = match op {
    BinaryOp::Add => left + right,
    BinaryOp::BitAnd => left & right,
    BinaryOp::BitOr => left | right,
    BinaryOp::BitXor => left ^ right,
    BinaryOp::Div => left / right,
    BinaryOp::Exp => left.pow(right),
    BinaryOp::LShift => left << right,
    BinaryOp::Mod => left % right,
    BinaryOp::Mul => left * right,
    BinaryOp::RShift => left >> right,
    BinaryOp::Sub => left - right,
    BinaryOp::ZeroFillRShift => left.unsigned_shr(right),
    _ => return None,
  };
  Some(Literal::number(*value))
}

fn literal_text(value: Literal) -> Option<Wtf8Atom> {
  match value {
    Literal::Surrogate(text) => Some(text),
    value => Some(value.text()?.into()),
  }
}

fn string_literal(value: Wtf8Atom) -> Literal {
  match value.as_str() {
    Some(text) => Literal::String(text.into()),
    None => Literal::Surrogate(value),
  }
}

fn concatenate(parts: impl IntoIterator<Item = Wtf8Atom>) -> Option<Literal> {
  let mut text = Wtf8Buf::new();
  for part in parts {
    text.push_wtf8(&part);
    if text.len() > MAX_KEY_LENGTH {
      return None;
    }
  }
  Some(string_literal(text.into()))
}

/// The names of a variable declaration in the order of the code.
pub(crate) fn variable_names(pat: &Pat) -> Vec<Id> {
  find_pat_ids(pat)
}
